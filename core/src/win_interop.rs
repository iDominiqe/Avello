//! Isolated Windows DPAPI and `winsqlite3.dll` FFI helpers.
//!
//! Keeps all `unsafe` OS calls confined to `mod imp` so the rest of
//! `browser-core` remains `#![deny(unsafe_code)]`.

use std::path::Path;

use crate::Result as CrateResult;

/// Typed SQLite column value returned from read-only browser database queries.
#[derive(Debug, Clone)]
pub enum SqlVal {
    /// SQL `NULL`.
    Null,
    /// 64-bit integer.
    Int(i64),
    /// UTF-8 text.
    Text(String),
    /// Raw binary blob.
    Blob(Vec<u8>),
}

impl SqlVal {
    /// Extract string value when `Text` or UTF-8 lossy when `Blob`.
    pub fn as_str(&self) -> Option<String> {
        match self {
            SqlVal::Text(s) => Some(s.clone()),
            SqlVal::Blob(b) => Some(String::from_utf8_lossy(b).to_string()),
            _ => None,
        }
    }

    /// Extract raw bytes if `Blob` or `Text`.
    pub fn as_bytes(&self) -> Option<&[u8]> {
        match self {
            SqlVal::Blob(b) => Some(b.as_slice()),
            SqlVal::Text(s) => Some(s.as_bytes()),
            _ => None,
        }
    }

    /// Extract 64-bit integer value.
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            SqlVal::Int(n) => Some(*n),
            _ => None,
        }
    }
}

/// Encrypt bytes with Windows DPAPI for the current OS user (`CRYPTPROTECT_UI_FORBIDDEN`).
pub fn dpapi_protect(plain: &[u8]) -> CrateResult<Vec<u8>> {
    #[cfg(target_os = "windows")]
    {
        imp::dpapi_protect(plain)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(plain.to_vec())
    }
}

/// Decrypt Windows DPAPI-protected bytes for the current OS user.
pub fn dpapi_unprotect(cipher: &[u8]) -> CrateResult<Vec<u8>> {
    #[cfg(target_os = "windows")]
    {
        imp::dpapi_unprotect(cipher)
    }
    #[cfg(not(target_os = "windows"))]
    {
        Ok(cipher.to_vec())
    }
}

/// Copy a SQLite database (plus `-wal` / `-shm` if present) to an isolated temp folder
/// and execute a SELECT query via Windows' built-in `winsqlite3.dll`.
pub fn query_sqlite_copy(db_path: &Path, sql: &str) -> CrateResult<Vec<Vec<SqlVal>>> {
    #[cfg(target_os = "windows")]
    {
        imp::query_sqlite_copy(db_path, sql)
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (db_path, sql);
        Err(anyhow::anyhow!("SQLite import is currently supported on Windows"))
    }
}

#[cfg(target_os = "windows")]
mod imp {
    #![allow(unsafe_code)]

    use std::ffi::{c_char, c_int, c_void, CString};
    use std::path::{Path, PathBuf};
    use std::ptr::{null, null_mut};

    use anyhow::{anyhow, Context};

    use super::SqlVal;
    use crate::Result as CrateResult;

    #[repr(C)]
    struct DataBlob {
        cb_data: u32,
        pb_data: *mut u8,
    }

    const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;

    #[link(name = "crypt32")]
    unsafe extern "system" {
        fn CryptProtectData(
            pDataIn: *const DataBlob,
            szDataDescr: *const u16,
            pOptionalEntropy: *const DataBlob,
            pvReserved: *mut c_void,
            pPromptStruct: *mut c_void,
            dwFlags: u32,
            pDataOut: *mut DataBlob,
        ) -> i32;

        fn CryptUnprotectData(
            pDataIn: *const DataBlob,
            ppszDataDescr: *mut *mut u16,
            pOptionalEntropy: *const DataBlob,
            pvReserved: *mut c_void,
            pPromptStruct: *mut c_void,
            dwFlags: u32,
            pDataOut: *mut DataBlob,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LocalFree(hMem: *mut c_void) -> *mut c_void;
        fn LoadLibraryW(lpLibFileName: *const u16) -> *mut c_void;
        fn GetProcAddress(hModule: *mut c_void, lpProcName: *const u8) -> *mut c_void;
        fn FreeLibrary(hLibModule: *mut c_void) -> i32;
    }

    pub fn dpapi_protect(plain: &[u8]) -> CrateResult<Vec<u8>> {
        let mut in_buf = plain.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: if in_buf.is_empty() {
                null_mut()
            } else {
                in_buf.as_mut_ptr()
            },
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                null(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!("DPAPI CryptProtectData failed"));
        }
        let result =
            unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) }
                .to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Ok(result)
    }

    pub fn dpapi_unprotect(cipher: &[u8]) -> CrateResult<Vec<u8>> {
        if cipher.is_empty() {
            return Ok(Vec::new());
        }
        let mut in_buf = cipher.to_vec();
        let in_blob = DataBlob {
            cb_data: in_buf.len() as u32,
            pb_data: in_buf.as_mut_ptr(),
        };
        let mut out_blob = DataBlob {
            cb_data: 0,
            pb_data: null_mut(),
        };
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                null_mut(),
                null(),
                null_mut(),
                null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 || out_blob.pb_data.is_null() {
            return Err(anyhow!("DPAPI CryptUnprotectData failed"));
        }
        let result =
            unsafe { std::slice::from_raw_parts(out_blob.pb_data, out_blob.cb_data as usize) }
                .to_vec();
        unsafe {
            LocalFree(out_blob.pb_data as *mut c_void);
        }
        Ok(result)
    }

    type FnOpenV2 =
        unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
    type FnPrepareV2 = unsafe extern "C" fn(
        *mut c_void,
        *const c_char,
        c_int,
        *mut *mut c_void,
        *mut *const c_char,
    ) -> c_int;
    type FnStep = unsafe extern "C" fn(*mut c_void) -> c_int;
    type FnColCount = unsafe extern "C" fn(*mut c_void) -> c_int;
    type FnColType = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
    type FnColInt64 = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
    type FnColBytes = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
    type FnColBlob = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_void;
    type FnColText = unsafe extern "C" fn(*mut c_void, c_int) -> *const u8;
    type FnFinalize = unsafe extern "C" fn(*mut c_void) -> c_int;
    type FnClose = unsafe extern "C" fn(*mut c_void) -> c_int;

    const SQLITE_OK: c_int = 0;
    const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
    const SQLITE_ROW: c_int = 100;
    const SQLITE_INTEGER: c_int = 1;
    const SQLITE_TEXT: c_int = 3;
    const SQLITE_BLOB: c_int = 4;

    struct WinSqlite {
        module: *mut c_void,
        open_v2: FnOpenV2,
        prepare_v2: FnPrepareV2,
        step: FnStep,
        col_count: FnColCount,
        col_type: FnColType,
        col_int64: FnColInt64,
        col_bytes: FnColBytes,
        col_blob: FnColBlob,
        col_text: FnColText,
        finalize: FnFinalize,
        close: FnClose,
    }

    impl Drop for WinSqlite {
        fn drop(&mut self) {
            if !self.module.is_null() {
                unsafe {
                    FreeLibrary(self.module);
                }
            }
        }
    }

    unsafe fn load_sym<T>(module: *mut c_void, name: &[u8]) -> CrateResult<T> {
        let ptr = GetProcAddress(module, name.as_ptr());
        if ptr.is_null() {
            return Err(anyhow!(
                "Missing symbol in winsqlite3.dll: {}",
                String::from_utf8_lossy(name).trim_end_matches('\0')
            ));
        }
        Ok(std::mem::transmute_copy(&ptr))
    }

    impl WinSqlite {
        fn load() -> CrateResult<Self> {
            let candidates = [
                r"C:\Windows\System32\winsqlite3.dll",
                "winsqlite3.dll",
            ];
            let mut module = null_mut();
            for cand in candidates {
                let wide: Vec<u16> = cand.encode_utf16().chain(std::iter::once(0)).collect();
                module = unsafe { LoadLibraryW(wide.as_ptr()) };
                if !module.is_null() {
                    break;
                }
            }
            if module.is_null() {
                return Err(anyhow!("Could not load winsqlite3.dll"));
            }
            unsafe {
                Ok(Self {
                    module,
                    open_v2: load_sym(module, b"sqlite3_open_v2\0")?,
                    prepare_v2: load_sym(module, b"sqlite3_prepare_v2\0")?,
                    step: load_sym(module, b"sqlite3_step\0")?,
                    col_count: load_sym(module, b"sqlite3_column_count\0")?,
                    col_type: load_sym(module, b"sqlite3_column_type\0")?,
                    col_int64: load_sym(module, b"sqlite3_column_int64\0")?,
                    col_bytes: load_sym(module, b"sqlite3_column_bytes\0")?,
                    col_blob: load_sym(module, b"sqlite3_column_blob\0")?,
                    col_text: load_sym(module, b"sqlite3_column_text\0")?,
                    finalize: load_sym(module, b"sqlite3_finalize\0")?,
                    close: load_sym(module, b"sqlite3_close_v2\0")?,
                })
            }
        }
    }

    pub fn query_sqlite_copy(db_path: &Path, sql: &str) -> CrateResult<Vec<Vec<SqlVal>>> {
        if !db_path.is_file() {
            return Err(anyhow!("SQLite database not found: {}", db_path.display()));
        }

        let temp_dir = std::env::temp_dir().join(format!("avello-sql-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&temp_dir)?;
        let temp_db = temp_dir.join("db.sqlite");

        let copy_res = (|| -> CrateResult<()> {
            std::fs::copy(db_path, &temp_db)
                .with_context(|| format!("Failed to copy {}", db_path.display()))?;
            let wal_src = PathBuf::from(format!("{}-wal", db_path.display()));
            if wal_src.is_file() {
                let _ = std::fs::copy(&wal_src, temp_dir.join("db.sqlite-wal"));
            }
            let shm_src = PathBuf::from(format!("{}-shm", db_path.display()));
            if shm_src.is_file() {
                let _ = std::fs::copy(&shm_src, temp_dir.join("db.sqlite-shm"));
            }
            Ok(())
        })();

        if let Err(e) = copy_res {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return Err(e);
        }

        let res = run_query_on_file(&temp_db, sql);
        let _ = std::fs::remove_dir_all(&temp_dir);
        res
    }

    fn run_query_on_file(temp_db: &Path, sql: &str) -> CrateResult<Vec<Vec<SqlVal>>> {
        let sqlite = WinSqlite::load()?;
        let db_cstr = CString::new(temp_db.to_string_lossy().as_bytes())?;
        let sql_cstr = CString::new(sql.as_bytes())?;

        let mut db: *mut c_void = null_mut();
        let rc = unsafe { (sqlite.open_v2)(db_cstr.as_ptr(), &mut db, SQLITE_OPEN_READWRITE, null()) };
        if rc != SQLITE_OK || db.is_null() {
            if !db.is_null() {
                unsafe { (sqlite.close)(db) };
            }
            return Err(anyhow!("winsqlite3 open failed with code {}", rc));
        }

        let mut stmt: *mut c_void = null_mut();
        let rc_prep = unsafe {
            (sqlite.prepare_v2)(db, sql_cstr.as_ptr(), -1, &mut stmt, null_mut())
        };
        if rc_prep != SQLITE_OK || stmt.is_null() {
            unsafe { (sqlite.close)(db) };
            return Err(anyhow!("winsqlite3 prepare failed with code {}", rc_prep));
        }

        let mut rows = Vec::new();
        unsafe {
            let cols = (sqlite.col_count)(stmt);
            while (sqlite.step)(stmt) == SQLITE_ROW {
                let mut row = Vec::with_capacity(cols.max(0) as usize);
                for c in 0..cols {
                    let cty = (sqlite.col_type)(stmt, c);
                    let val = match cty {
                        SQLITE_INTEGER => SqlVal::Int((sqlite.col_int64)(stmt, c)),
                        SQLITE_TEXT => {
                            let len = (sqlite.col_bytes)(stmt, c).max(0) as usize;
                            let ptr = (sqlite.col_text)(stmt, c);
                            if ptr.is_null() || len == 0 {
                                SqlVal::Text(String::new())
                            } else {
                                let slice = std::slice::from_raw_parts(ptr, len);
                                SqlVal::Text(String::from_utf8_lossy(slice).to_string())
                            }
                        }
                        SQLITE_BLOB => {
                            let len = (sqlite.col_bytes)(stmt, c).max(0) as usize;
                            let ptr = (sqlite.col_blob)(stmt, c) as *const u8;
                            if ptr.is_null() || len == 0 {
                                SqlVal::Blob(Vec::new())
                            } else {
                                SqlVal::Blob(std::slice::from_raw_parts(ptr, len).to_vec())
                            }
                        }
                        _ => SqlVal::Null,
                    };
                    row.push(val);
                }
                rows.push(row);
            }
            (sqlite.finalize)(stmt);
            (sqlite.close)(db);
        }

        Ok(rows)
    }
}
