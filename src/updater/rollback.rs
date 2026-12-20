use super::*;

pub(super) const FILES: [&str; 2] = ["AvelloNative.exe", "WebView2Loader.dll"];
const BACKUP: &str = ".avello-previous";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Package {
    pub dir: PathBuf,
    pub hashes: [String; 2],
}

impl Package {
    pub fn inspect(dir: PathBuf) -> Result<Self, String> {
        let hash = |name: &str| -> Result<String, String> {
            let path = dir.join(name);
            let err = || format!("Не удалось проверить {name}");
            let meta = path.symlink_metadata().map_err(|_| err())?;
            if !meta.is_file() || !(1..=MAX_ARCHIVE_BYTES as u64).contains(&meta.len()) {
                return Err(err());
            }
            Ok(sha256_hex(&fs::read(path).map_err(|_| err())?))
        };
        let hashes = [hash(FILES[0])?, hash(FILES[1])?];
        Ok(Self { dir, hashes })
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Previous {
    pub previous: String,
    installed: String,
    hashes: [String; 2],
}

impl Previous {
    fn load(dir: &Path, version: &str) -> Option<Self> {
        let manifest = dir.join("manifest.json");
        if manifest.metadata().ok()?.len() > 2048 {
            return None;
        }
        let row: Self = serde_json::from_slice(&fs::read(manifest).ok()?).ok()?;
        if row.installed != version
            || parse_version(&row.previous)? >= parse_version(version)?
            || !row
                .previous
                .bytes()
                .all(|b| b.is_ascii_digit() || b == b'.')
            || !row
                .hashes
                .iter()
                .all(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
            || !FILES.iter().all(|name| dir.join(name).is_file())
        {
            return None;
        }
        Some(row)
    }

    fn dir() -> Option<PathBuf> {
        Some(std::env::current_exe().ok()?.parent()?.join(BACKUP))
    }

    pub fn installed() -> Option<Self> {
        Self::load(&Self::dir()?, CURRENT_VERSION)
    }

    fn checked_package(&self, dir: PathBuf) -> Result<Package, String> {
        let pkg = Package::inspect(dir)?;
        if !pkg
            .hashes
            .iter()
            .zip(&self.hashes)
            .all(|(actual, expected)| actual.eq_ignore_ascii_case(expected))
        {
            return Err("Копия предыдущей версии повреждена".into());
        }
        Ok(pkg)
    }

    pub fn verify(&self) -> Result<Package, String> {
        self.checked_package(Self::dir().ok_or("Нет резервной копии")?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previous_version_must_match_install_and_both_digests() {
        let dir = std::env::temp_dir().join(format!("Avello-Rollback-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        for file in FILES {
            fs::write(dir.join(file), file).unwrap();
        }
        let pkg = Package::inspect(dir.clone()).unwrap();
        let info = serde_json::json!({"installed":"2.0.0","previous":"1.9.0","hashes":pkg.hashes});
        fs::write(dir.join("manifest.json"), info.to_string()).unwrap();
        assert!(Previous::load(&dir, "1.8.0").is_none());
        let prev = Previous::load(&dir, "2.0.0").unwrap();
        assert!(prev.checked_package(dir.clone()).is_ok());
        fs::write(dir.join(FILES[1]), b"changed").unwrap();
        assert!(prev.checked_package(dir.clone()).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}
