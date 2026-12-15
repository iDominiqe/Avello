//! Per-profile library. Order and changes commit together. Missing and empty lists differ.
use crate::{AppState, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::State;

fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path)?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch(
        "PRAGMA secure_delete=ON;
      CREATE TABLE IF NOT EXISTS lists(kind TEXT PRIMARY KEY, ids TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS items(kind TEXT NOT NULL, id TEXT NOT NULL, data TEXT NOT NULL,
        PRIMARY KEY(kind,id)) WITHOUT ROWID;",
    )?;
    Ok(db)
}

pub(crate) fn read(path: &Path, kind: &str) -> Result<Option<Vec<Value>>> {
    let mut db = open(path)?;
    let tx = db.transaction()?;
    let ids: Option<String> = tx
        .query_row("SELECT ids FROM lists WHERE kind=?1", [kind], |row| {
            row.get(0)
        })
        .optional()?;
    let Some(ids) = ids else { return Ok(None) };
    let keys: Vec<String> = serde_json::from_str(&ids)?;
    let mut lookup = tx.prepare("SELECT data FROM items WHERE kind=?1 AND id=?2")?;
    let mut rows = Vec::with_capacity(keys.len());
    for key in keys {
        let data: String = lookup.query_row(params![kind, key], |row| row.get(0))?;
        rows.push(serde_json::from_str(&data)?);
    }
    Ok(Some(rows))
}

pub(crate) fn write(path: &Path, kind: &str, ids: &[String], changed: &[Value]) -> Result<()> {
    let mut db = open(path)?;
    let tx = db.transaction()?;
    let order = serde_json::to_string(ids)?;
    // Roll back the entire batch if the UI sent an inconsistent delta.
    {
        let mut save = tx.prepare(
            "INSERT INTO items(kind,id,data) VALUES(?1,?2,?3)
            ON CONFLICT(kind,id) DO UPDATE SET data=excluded.data WHERE data<>excluded.data",
        )?;
        for item in changed {
            let id = item["id"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("Missing library ID"))?;
            save.execute(params![kind, id, item.to_string()])?;
        }
    }
    tx.execute(
        "DELETE FROM items WHERE kind=?1 AND id NOT IN (SELECT value FROM json_each(?2))",
        params![kind, order],
    )?;
    let n: i64 = tx.query_row("SELECT count(*) FROM items WHERE kind=?1", [kind], |row| {
        row.get(0)
    })?;
    anyhow::ensure!(
        n as usize == ids.len(),
        "Library contains missing or duplicate IDs"
    );
    tx.execute("INSERT INTO lists(kind,ids) VALUES(?1,?2) ON CONFLICT(kind) DO UPDATE SET ids=excluded.ids", params![kind,order])?;
    tx.commit()?;
    Ok(())
}

fn path_for(state: &AppState<tauri::Wry>, profile_id: &str, kind: &str) -> Result<PathBuf> {
    let profile = state.active_profile()?;
    anyhow::ensure!(
        profile.id == profile_id && !profile.incognito,
        "Profile changed"
    );
    anyhow::ensure!(matches!(kind, "bookmarks" | "history"), "Unknown library");
    Ok(profile.path.join("avello.sqlite"))
}

#[tauri::command]
pub(crate) async fn read_library(
    state: State<'_, AppState<tauri::Wry>>,
    profile_id: String,
    kind: String,
) -> std::result::Result<Option<Vec<Value>>, String> {
    let path = path_for(&state, &profile_id, &kind).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || read(&path, &kind))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub(crate) async fn write_library(
    state: State<'_, AppState<tauri::Wry>>,
    profile_id: String,
    kind: String,
    ids: Vec<String>,
    changed: Vec<Value>,
) -> std::result::Result<(), String> {
    let path = path_for(&state, &profile_id, &kind).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || write(&path, &kind, &ids, &changed))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn library_orders_deltas_and_rolls_back_failed_updates() {
        let dir = tempfile::tempdir().unwrap();
        let a = dir.path().join("a.sqlite");
        let b = dir.path().join("b.sqlite");
        assert!(read(&a, "history").unwrap().is_none());
        write(
            &a,
            "history",
            &["1".into()],
            &[json!({"id":"1","title":"old"})],
        )
        .unwrap();
        write(
            &a,
            "history",
            &["2".into(), "1".into()],
            &[json!({"id":"2"})],
        )
        .unwrap();
        assert!(write(&a, "history", &["3".into()], &[]).is_err());
        let list = read(&a, "history").unwrap().unwrap();
        assert_eq!(list[1]["title"], "old");
        assert!(read(&b, "history").unwrap().is_none());
        assert!(read(&a, "bookmarks").unwrap().is_none());
        write(&a, "history", &[], &[]).unwrap();
        assert_eq!(read(&a, "history").unwrap(), Some(vec![]));
    }
}
