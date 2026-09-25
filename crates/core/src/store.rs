//! On-disk vault: `vault.bin` (AES-256-GCM) + `key.dpapi` (the data key, wrapped by DPAPI).
//! Every mutation is load -> modify -> save under a lock file, so the CLI and the GUI can
//! write concurrently without losing each other's changes.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::thread::sleep;
use std::time::{Duration, SystemTime};

use zeroize::Zeroizing;

use crate::model::VaultData;
use crate::{Error, crypto, dpapi};

const VAULT_MAGIC: &[u8] = b"WALLENV1";
const BACKUP_MAGIC: &[u8] = b"WALLENVBAK1";

pub struct Store {
    dir: PathBuf,
}

impl Store {
    /// `%APPDATA%\wallenv`, or `WALLENV_HOME` when set (used by tests).
    pub fn default_dir() -> PathBuf {
        if let Some(dir) = std::env::var_os("WALLENV_HOME") {
            return PathBuf::from(dir);
        }
        dirs::config_dir().unwrap_or_else(|| PathBuf::from(".")).join("wallenv")
    }

    pub fn open_default() -> Self {
        Self::at(Self::default_dir())
    }

    pub fn at(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn vault_path(&self) -> PathBuf {
        self.dir.join("vault.bin")
    }

    fn key_path(&self) -> PathBuf {
        self.dir.join("key.dpapi")
    }

    pub fn exists(&self) -> bool {
        self.vault_path().exists()
    }

    /// Loads the data key, creating one on first use.
    fn data_key(&self) -> Result<Zeroizing<Vec<u8>>, Error> {
        match fs::read(self.key_path()) {
            Ok(wrapped) => dpapi::unprotect(&wrapped),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if self.exists() {
                    return Err(Error::MissingKey);
                }
                fs::create_dir_all(&self.dir)?;
                let key = crypto::new_key();
                write_atomic(&self.key_path(), &dpapi::protect(key.as_ref())?)?;
                Ok(Zeroizing::new(key.to_vec()))
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn load(&self) -> Result<VaultData, Error> {
        let sealed = match fs::read(self.vault_path()) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Ok(VaultData { version: 1, ..Default::default() });
            }
            Err(e) => return Err(e.into()),
        };
        let body = sealed.strip_prefix(VAULT_MAGIC).ok_or(Error::Corrupt)?;
        let key = self.data_key()?;
        let json = crypto::open(&key, body, VAULT_MAGIC)?;
        Ok(serde_json::from_slice(&json)?)
    }

    fn save(&self, data: &VaultData) -> Result<(), Error> {
        let key = self.data_key()?;
        let json = Zeroizing::new(serde_json::to_vec(data)?);
        let mut out = VAULT_MAGIC.to_vec();
        out.extend(crypto::seal(&key, &json, VAULT_MAGIC)?);
        let path = self.vault_path();
        if path.exists() {
            let _ = fs::copy(&path, self.dir.join("vault.bin.bak"));
        }
        write_atomic(&path, &out)
    }

    /// Runs `f` on the freshest data and saves the result, holding the lock throughout.
    pub fn update<T>(&self, f: impl FnOnce(&mut VaultData) -> Result<T, Error>) -> Result<T, Error> {
        fs::create_dir_all(&self.dir)?;
        let _lock = Lock::acquire(self.dir.join("vault.lock"))?;
        let mut data = self.load()?;
        let out = f(&mut data)?;
        data.version = 1;
        self.save(&data)?;
        Ok(out)
    }

    /// Writes a portable backup encrypted with a password-derived key.
    pub fn export_backup(&self, path: &Path, password: &str) -> Result<(), Error> {
        let data = self.load()?;
        let json = Zeroizing::new(serde_json::to_vec(&data)?);
        let salt = crypto::random_bytes::<{ crypto::SALT_LEN }>();
        let key = crypto::derive_key(password, &salt)?;
        let mut out = BACKUP_MAGIC.to_vec();
        out.extend_from_slice(&salt);
        out.extend(crypto::seal(key.as_ref(), &json, BACKUP_MAGIC)?);
        write_atomic(path, &out)
    }

    /// Reads a backup file. The caller decides whether to replace or merge.
    pub fn read_backup(path: &Path, password: &str) -> Result<VaultData, Error> {
        let bytes = fs::read(path)?;
        let body = bytes.strip_prefix(BACKUP_MAGIC).ok_or(Error::Corrupt)?;
        if body.len() < crypto::SALT_LEN {
            return Err(Error::Corrupt);
        }
        let (salt, sealed) = body.split_at(crypto::SALT_LEN);
        let key = crypto::derive_key(password, salt)?;
        let json = crypto::open(key.as_ref(), sealed, BACKUP_MAGIC).map_err(|e| match e {
            Error::Decrypt => Error::WrongPassword,
            other => other,
        })?;
        Ok(serde_json::from_slice(&json)?)
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), Error> {
    let tmp = path.with_extension("tmp");
    {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    fs::rename(&tmp, path)?;
    Ok(())
}

/// Cross-process lock based on exclusive file creation. A lock older than 30 s is
/// considered left behind by a crashed process and is taken over.
struct Lock(PathBuf);

impl Lock {
    fn acquire(path: PathBuf) -> Result<Self, Error> {
        for _ in 0..300 {
            match fs::OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Lock(path)),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    let stale = fs::metadata(&path)
                        .and_then(|m| m.modified())
                        .ok()
                        .and_then(|t| SystemTime::now().duration_since(t).ok())
                        .is_some_and(|age| age > Duration::from_secs(30));
                    if stale {
                        let _ = fs::remove_file(&path);
                    } else {
                        sleep(Duration::from_millis(20));
                    }
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(Error::Locked)
    }
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::VarSource;

    #[test]
    fn empty_then_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        assert!(store.load().unwrap().globals.is_empty());
        store.update(|d| Ok(d.set_global("API_KEY", "sk-123456".into()))).unwrap();
        store
            .update(|d| Ok(d.set_project_var("web", "KEY", VarSource::Ref { global: "API_KEY".into() })))
            .unwrap();
        let data = store.load().unwrap();
        assert_eq!(data.global("API_KEY").unwrap().value, "sk-123456");
        assert_eq!(data.project("WEB").unwrap().vars.len(), 1);
    }

    #[test]
    fn file_is_ciphertext() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        store.update(|d| Ok(d.set_global("K", "very-secret-value".into()))).unwrap();
        let raw = fs::read(dir.path().join("vault.bin")).unwrap();
        assert!(!String::from_utf8_lossy(&raw).contains("very-secret-value"));
        assert!(!dir.path().join("vault.lock").exists());
    }

    #[test]
    fn tampered_vault_is_rejected() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        store.update(|d| Ok(d.set_global("K", "v".into()))).unwrap();
        let path = dir.path().join("vault.bin");
        let mut raw = fs::read(&path).unwrap();
        let n = raw.len() - 3;
        raw[n] ^= 0xff;
        fs::write(&path, raw).unwrap();
        assert!(matches!(store.load(), Err(Error::Decrypt)));
    }

    #[test]
    fn missing_key_with_existing_vault_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        store.update(|d| Ok(d.set_global("K", "v".into()))).unwrap();
        fs::remove_file(dir.path().join("key.dpapi")).unwrap();
        assert!(matches!(store.load(), Err(Error::MissingKey)));
    }

    #[test]
    fn backup_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let store = Store::at(dir.path());
        store.update(|d| Ok(d.set_global("K", "value-1".into()))).unwrap();
        let bak = dir.path().join("x.wallenvbak");
        store.export_backup(&bak, "correct horse").unwrap();
        assert_eq!(Store::read_backup(&bak, "correct horse").unwrap().global("K").unwrap().value, "value-1");
        assert!(matches!(Store::read_backup(&bak, "nope"), Err(Error::WrongPassword)));
    }
}
