use super::*;
use serde_json::Value;
use std::{io, path::Path, time::Duration};

const PRIMARY: &str = "profile.json";
const COPY: &str = "profile.backup.json";
const MARKS: &str = "bookmarks.json";
const MARKS_COPY: &str = "bookmarks.backup.json";
const RUNNING: &str = "session.running";
const BACKUP_INTERVAL: Duration = Duration::from_secs(60);
const STARTUP: Duration = Duration::from_secs(30);

pub struct Recovery {
    dir: PathBuf,
    guest: bool,
    pub notice: Option<&'static str>,
    early_crash: bool,
    starting: Option<Instant>,
    last_backup: Option<Instant>,
    readonly_profile: bool,
    readonly_marks: bool,
    purge_history: bool,
}

fn read(dir: &Path, name: &str) -> io::Result<Option<Vec<u8>>> {
    match fs::read(dir.join(name)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

fn has_profile_section(bytes: &[u8]) -> bool {
    use serde::de::{self, Deserialize, Deserializer, MapAccess, SeqAccess, Visitor};
    use std::fmt;

    struct IsObject(bool);
    impl<'de> Deserialize<'de> for IsObject {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = IsObject;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("json value")
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<IsObject, A::Error> {
                    while map
                        .next_entry::<de::IgnoredAny, de::IgnoredAny>()?
                        .is_some()
                    {}
                    Ok(IsObject(true))
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<IsObject, A::Error> {
                    while seq.next_element::<de::IgnoredAny>()?.is_some() {}
                    Ok(IsObject(false))
                }
                fn visit_bool<E: de::Error>(self, _: bool) -> Result<IsObject, E> { Ok(IsObject(false)) }
                fn visit_i64<E: de::Error>(self, _: i64) -> Result<IsObject, E> { Ok(IsObject(false)) }
                fn visit_u64<E: de::Error>(self, _: u64) -> Result<IsObject, E> { Ok(IsObject(false)) }
                fn visit_f64<E: de::Error>(self, _: f64) -> Result<IsObject, E> { Ok(IsObject(false)) }
                fn visit_str<E: de::Error>(self, _: &str) -> Result<IsObject, E> { Ok(IsObject(false)) }
                fn visit_unit<E: de::Error>(self) -> Result<IsObject, E> { Ok(IsObject(false)) }
            }
            deserializer.deserialize_any(V)
        }
    }

    struct IsArray(bool);
    impl<'de> Deserialize<'de> for IsArray {
        fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
            struct V;
            impl<'de> Visitor<'de> for V {
                type Value = IsArray;
                fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
                    f.write_str("json value")
                }
                fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<IsArray, A::Error> {
                    while seq.next_element::<de::IgnoredAny>()?.is_some() {}
                    Ok(IsArray(true))
                }
                fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<IsArray, A::Error> {
                    while map
                        .next_entry::<de::IgnoredAny, de::IgnoredAny>()?
                        .is_some()
                    {}
                    Ok(IsArray(false))
                }
                fn visit_bool<E: de::Error>(self, _: bool) -> Result<IsArray, E> { Ok(IsArray(false)) }
                fn visit_i64<E: de::Error>(self, _: i64) -> Result<IsArray, E> { Ok(IsArray(false)) }
                fn visit_u64<E: de::Error>(self, _: u64) -> Result<IsArray, E> { Ok(IsArray(false)) }
                fn visit_f64<E: de::Error>(self, _: f64) -> Result<IsArray, E> { Ok(IsArray(false)) }
                fn visit_str<E: de::Error>(self, _: &str) -> Result<IsArray, E> { Ok(IsArray(false)) }
                fn visit_unit<E: de::Error>(self) -> Result<IsArray, E> { Ok(IsArray(false)) }
            }
            deserializer.deserialize_any(V)
        }
    }

    #[derive(serde::Deserialize)]
    struct Probe {
        #[serde(default)]
        prefs: Option<IsObject>,
        #[serde(default)]
        tabs: Option<IsArray>,
    }

    serde_json::from_slice::<Probe>(bytes)
        .is_ok_and(|p| p.prefs.is_some_and(|v| v.0) || p.tabs.is_some_and(|v| v.0))
}

fn decode(bytes: &[u8]) -> Option<Profile> {
    // serde(default) would otherwise silently accept an empty object as a
    // complete profile, even when a usable backup exists.
    if !has_profile_section(bytes) {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

// Last resort for a syntactically valid file with one or more bad fields.
// Validate each setting independently, keeping legacy aliases and defaults.
fn salvage(bytes: &[u8]) -> Option<Profile> {
    let mut value: Value = serde_json::from_slice(bytes).ok()?;
    let root = value.as_object_mut()?;
    if let Some(prefs) = root.get_mut("prefs").and_then(Value::as_object_mut) {
        prefs.retain(|key, v| {
            serde_json::from_value::<Prefs>(serde_json::json!({(key.clone()): v})).is_ok()
        });
        if prefs.contains_key("preview") {
            prefs.remove("dock");
        }
    } else {
        root.remove("prefs");
    }
    for key in ["tabs", "history", "closed"] {
        if let Some(items) = root.get_mut(key).and_then(Value::as_array_mut) {
            items.retain(|entry| match key {
                "tabs" => serde_json::from_value::<Saved>(entry.clone()).is_ok(),
                "closed" => serde_json::from_value::<(Saved, usize)>(entry.clone()).is_ok(),
                _ => serde_json::from_value::<(String, String)>(entry.clone()).is_ok(),
            });
        } else {
            root.remove(key);
        }
    }
    if !root.get("active").is_some_and(Value::is_u64) {
        root.remove("active");
    }
    serde_json::from_value(value).ok()
}

impl Recovery {
    pub fn open(dir: PathBuf, guest: bool) -> (Self, Profile, Links) {
        let mut state = Self {
            dir,
            guest,
            notice: None,
            early_crash: false,
            starting: None,
            last_backup: None,
            readonly_profile: false,
            readonly_marks: false,
            purge_history: false,
        };
        if guest {
            return (state, Profile::default(), vec![]);
        }
        let mut profile = state.load_profile();
        profile.normalize();
        let marks = state.load_marks();
        if let Ok(Some(marker)) = read(&state.dir, RUNNING) {
            state.early_crash = marker == b"starting";
            if profile.prefs.restore && profile.tabs.iter().any(|t| safe_url(&t.url)) {
                state
                    .notice
                    .get_or_insert("После сбоя восстановлен последний сохранённый сеанс");
            }
        }
        if write_fast(&state.dir, RUNNING, b"starting").is_ok() {
            state.starting = Some(Instant::now());
        } else {
            state.notice = Some("Не удалось записать состояние сеанса");
        }
        (state, profile, marks)
    }

    fn load_profile(&mut self) -> Profile {
        let primary = read(&self.dir, PRIMARY);
        self.readonly_profile = primary.is_err();
        let bytes = primary.ok().flatten();
        if let Some(p) = bytes.as_deref().and_then(decode) {
            return p;
        }
        let backup = read(&self.dir, COPY);
        self.readonly_profile |= backup.is_err();
        if self.readonly_profile {
            self.notice = Some("Профиль недоступен для записи. Проверьте доступ к папке");
        }
        let backup = backup.ok().flatten();
        if let Some(p) = backup.as_deref().and_then(decode) {
            self.notice
                .get_or_insert("Профиль восстановлен из резервной копии");
            return p;
        }
        if let Some(raw) = bytes.as_deref().or(backup.as_deref()) {
            // Preserve the original before replacing a file we cannot parse.
            if write_atomic(&self.dir, "profile.invalid.json", raw).is_err() {
                self.readonly_profile = true;
            }
            if let Some(p) = salvage(raw) {
                self.notice
                    .get_or_insert("Повреждённые параметры профиля сброшены");
                return p;
            }
            self.notice
                .get_or_insert("Повреждён профиль. Загружены стандартные настройки");
        }
        Profile::default()
    }

    fn load_marks(&mut self) -> Links {
        let mut found = false;
        for name in [MARKS, MARKS_COPY] {
            let raw = match read(&self.dir, name) {
                Ok(Some(b)) => b,
                Ok(None) => continue,
                Err(_) => {
                    self.readonly_marks = true;
                    self.notice.get_or_insert("Файл закладок недоступен");
                    continue;
                }
            };
            found = true;
            if let Ok(mut links) = serde_json::from_slice::<Links>(&raw) {
                links.retain(|(_, url)| allowed(url));
                if name == MARKS_COPY {
                    self.notice
                        .get_or_insert("Закладки восстановлены из резервной копии");
                    if !self.readonly_marks && write_atomic(&self.dir, MARKS, &raw).is_err() {
                        self.notice = Some("Не удалось восстановить файл закладок");
                    }
                } else if fs::read(self.dir.join(MARKS_COPY)).ok().as_ref() != Some(&raw)
                    && write_atomic(&self.dir, MARKS_COPY, &raw).is_err()
                {
                    self.notice
                        .get_or_insert("Не удалось создать копию закладок");
                }
                return links;
            }
        }
        if found {
            self.notice.get_or_insert("Повреждён файл закладок");
            self.readonly_marks |= fs::copy(
                self.dir.join(MARKS),
                self.dir.join("bookmarks.invalid.json"),
            )
            .is_err();
        }
        vec![]
    }

    pub fn restore(&self, profile: &mut Profile) -> (Vec<Tab>, usize) {
        let (mut tabs, active) = profile.restore();
        if self.early_crash && allowed(&tabs[active].url) {
            // Avoid running the same page again during a startup crash loop.
            let saved = tabs[active].id;
            let index = tabs
                .iter()
                .position(|t| pages::route(&t.url) == 3)
                .unwrap_or_else(|| {
                    let id = tabs.iter().map(|t| t.id).max().unwrap_or(0) + 1;
                    tabs.push(
                        Saved {
                            url: pages::PAGES[3].0.into(),
                            ..Default::default()
                        }
                        .tab(id),
                    );
                    tabs.len() - 1
                });
            tabs[index].source_id = Some(saved);
            return (tabs, index);
        }
        (tabs, active)
    }

    pub fn tick(&mut self) {
        if self.starting.is_some_and(|t| t.elapsed() >= STARTUP) {
            self.starting = None;
            let _ = write_fast(&self.dir, RUNNING, b"running");
        }
    }

    pub fn clean_exit(&self) {
        if !self.guest {
            let _ = fs::remove_file(self.dir.join(RUNNING));
        }
    }

    pub fn force_backup(&mut self) {
        self.last_backup = None;
    }

    pub fn clear_history(&mut self) {
        self.purge_history = true;
        self.force_backup();
    }

    pub(super) fn save(&mut self, data: &Profile) -> Result<(), &'static str> {
        if self.guest {
            return Ok(());
        }
        if self.readonly_profile {
            return Err("Профиль открыт только для чтения");
        }
        let bytes = serde_json::to_vec(data).map_err(|_| "Ошибка подготовки профиля")?;
        write_atomic(&self.dir, PRIMARY, &bytes).map_err(|_| "Ошибка сохранения профиля")?;
        if self
            .last_backup
            .is_none_or(|t| t.elapsed() >= BACKUP_INTERVAL)
        {
            if self.purge_history {
                for file in [COPY, "profile.invalid.json", "profile.invalid.tmp"] {
                    if let Err(e) = fs::remove_file(self.dir.join(file)) {
                        if e.kind() != io::ErrorKind::NotFound {
                            return Err("Не удалось очистить копию истории");
                        }
                    }
                }
            }
            write_atomic(&self.dir, COPY, &bytes)
                .map_err(|_| "Не удалось обновить резервную копию профиля")?;
            self.last_backup = Some(Instant::now());
            self.purge_history = false;
        }
        Ok(())
    }

    pub fn save_marks(&self, marks: &Links) -> io::Result<()> {
        if self.guest {
            return Ok(());
        }
        if self.readonly_marks {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        let bytes = serde_json::to_vec(marks)?;
        write_atomic(&self.dir, MARKS, &bytes)?;
        // bookmarks.json is authoritative. A stale or missing copy is repaired
        // from it during the next profile load, so a copy failure must not make
        // callers roll back an edit that was already durably saved.
        let _ = write_atomic(&self.dir, MARKS_COPY, &bytes);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Temp(PathBuf);
    impl Temp {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("Avello-Recovery-{}-{name}", std::process::id()));
            fs::create_dir(&dir).unwrap();
            Self(dir)
        }
        fn open(&self) -> (Recovery, Profile, Links) {
            Recovery::open(self.0.clone(), false)
        }
    }
    impl Drop for Temp {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn sample() -> Profile {
        let mut p = Profile::default();
        p.prefs.engine = 2;
        p.tabs.push(Saved {
            url: "https://example.org/".into(),
            zoom: 14,
            ..Default::default()
        });
        p.history
            .push(("Visit".into(), "https://example.org/history".into()));
        p.closed.push_back((
            Saved {
                url: "https://example.org/closed".into(),
                zoom: 13,
                pinned: true,
                ..Default::default()
            },
            4,
        ));
        p
    }

    #[test]
    fn damaged_primary_and_bookmarks_fall_back_to_independent_copies() {
        let temp = Temp::new("corrupt");
        let (mut store, _, _) = temp.open();
        let marks = vec![("Bookmark".into(), "https://example.org/".into())];
        store.save(&sample()).unwrap();
        store.save_marks(&marks).unwrap();
        store.clean_exit();
        for name in [PRIMARY, MARKS] {
            fs::write(temp.0.join(name), b"{truncated").unwrap();
        }
        let (mut restored, mut p, result) = temp.open();
        assert!(restored.notice.is_some());
        assert_eq!(result, marks);
        assert_eq!(p.prefs.engine, 2);
        assert_eq!(p.tabs[0].zoom, 14);
        assert_eq!(p.history.len(), 1);
        let (closed, index) = p.closed.pop_back().unwrap();
        assert!(closed.pinned);
        assert_eq!((index, closed.zoom), (4, 13));
        restored.save(&p).unwrap();
        restored.clean_exit();
        let (normal, p, _) = temp.open();
        assert!(normal.notice.is_none());
        assert!(p.closed.is_empty());
    }

    #[test]
    fn bookmark_copy_failure_keeps_primary_commit_and_repairs_copy_on_load() {
        let temp = Temp::new("bookmark-copy-failure");
        let (store, _, _) = temp.open();
        let old = vec![("Old".into(), "https://old.example/".into())];
        let new = vec![("New".into(), "https://new.example/".into())];
        store.save_marks(&old).unwrap();

        fs::create_dir(temp.0.join("bookmarks.backup.tmp")).unwrap();
        store.save_marks(&new).unwrap();
        assert_eq!(
            serde_json::from_slice::<Links>(&fs::read(temp.0.join(MARKS)).unwrap()).unwrap(),
            new
        );

        fs::remove_dir(temp.0.join("bookmarks.backup.tmp")).unwrap();
        drop(store);
        let (_restored, _profile, marks) = temp.open();
        assert_eq!(marks, new);
        assert_eq!(
            fs::read(temp.0.join(MARKS_COPY)).unwrap(),
            fs::read(temp.0.join(MARKS)).unwrap()
        );
    }

    #[test]
    fn invalid_field_salvages_other_settings_and_safe_tabs_without_backup() {
        let temp = Temp::new("bad-field");
        fs::write(
            temp.0.join(PRIMARY),
            br#"{
          "prefs":{"engine":1,"zoom":"invalid","history":false,"download_threads":17},
          "tabs":[{"url":"https://example.org"},false,{"url":"file:///secret"}],
          "active":"invalid","history":[["a","javascript:code"],false]
        }"#,
        )
        .unwrap();
        let (store, mut p, _) = temp.open();
        assert!(store.notice.is_some());
        assert_eq!(p.prefs.engine, 1);
        assert_eq!(p.prefs.zoom, 10);
        assert_eq!(p.prefs.download_threads, 6);
        assert!(!p.prefs.history);
        assert!(p.history.is_empty());
        let (tabs, active) = store.restore(&mut p);
        assert_eq!(tabs.len(), 2);
        assert_eq!(active, 0);
        assert!(tabs[1].url.is_empty());
    }

    #[test]
    fn early_crash_shows_native_list_later_crash_restores_active_page() {
        let temp = Temp::new("crash");
        let (mut first, _, _) = temp.open();
        first.save(&sample()).unwrap();
        drop(first);
        let (mut second, mut p, _) = temp.open();
        let (tabs, i) = second.restore(&mut p);
        assert_eq!(pages::route(&tabs[i].url), 3);
        assert_eq!(tabs[i].source_id, Some(tabs[0].id));
        assert!(tabs.iter().all(|t| t.web.is_none()));
        second.starting = Some(Instant::now() - STARTUP);
        second.tick();
        drop(second);
        let (third, mut p, _) = temp.open();
        assert!(third.notice.is_some());
        let (tabs, i) = third.restore(&mut p);
        assert_eq!(tabs[i].url, "https://example.org/");
        third.clean_exit();
        assert!(!temp.0.join(RUNNING).exists());
    }

    #[test]
    fn clearing_history_purges_closed_and_backup_even_before_next_interval() {
        let temp = Temp::new("purge");
        let (mut store, _, _) = temp.open();
        let mut data = sample();
        store.save(&data).unwrap();
        fs::copy(temp.0.join(PRIMARY), temp.0.join("profile.invalid.json")).unwrap();
        data.closed.clear();
        data.history.clear();
        store.clear_history();
        store.save(&data).unwrap();
        assert!(!temp.0.join("profile.invalid.json").exists());
        for file in [PRIMARY, COPY] {
            let p = decode(&fs::read(temp.0.join(file)).unwrap()).unwrap();
            assert!(p.history.is_empty() && p.closed.is_empty());
        }
        let mut data = sample();
        data.prefs.history = false;
        data.normalize();
        assert!(data.closed.is_empty());
    }

    #[test]
    fn closed_list_is_bounded_and_rejects_credentials_and_local_paths() {
        let mut p = sample();
        for i in 0..30 {
            p.closed.push_back((
                Saved {
                    url: format!("https://example.org/{i}"),
                    ..Default::default()
                },
                i,
            ));
        }
        for url in [
            "javascript:bad",
            "file:///secret",
            "https://name:secret@example.org",
        ] {
            p.closed.push_back((
                Saved {
                    url: url.into(),
                    ..Default::default()
                },
                0,
            ));
        }
        p.normalize();
        assert_eq!(p.closed.len(), CLOSED_LIMIT);
        assert_eq!(p.closed.front().unwrap().1, 5);
        assert_eq!(p.closed.back().unwrap().1, 29);
        p.prefs.restore = false;
        p.normalize();
        assert!(p.closed.is_empty());
    }

    #[test]
    fn guest_has_no_recovery_files() {
        let temp = Temp::new("guest");
        let (mut store, _, _) = Recovery::open(temp.0.clone(), true);
        store.save(&sample()).unwrap();
        store.save_marks(&vec![]).unwrap();
        store.clean_exit();
        assert_eq!(fs::read_dir(&temp.0).unwrap().count(), 0);
    }

    #[test]
    fn decode_requires_prefs_or_tabs_without_ast() {
        assert!(decode(b"{}").is_none());
        assert!(decode(br#"{"prefs":123,"tabs":"bad"}"#).is_none());
        assert!(decode(br#"{"prefs":{}}"#).is_some());
        assert!(decode(br#"{"tabs":[]}"#).is_some());
    }
}
