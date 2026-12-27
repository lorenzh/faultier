//! Serialize updates with a separate stable lock. Replace the JSON file atomically.
use anyhow::{Context, Result};
use serde::{Serialize, de::DeserializeOwned};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

pub struct Store {
    dir: PathBuf,
    _lock: File,
}

impl Store {
    pub fn open(dir: &Path) -> Result<Self> {
        fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let lock = File::options()
            .create(true)
            .append(true)
            .read(true)
            .open(dir.join("run.lock"))?;
        lock.lock().context("cannot lock run")?;
        Ok(Self {
            dir: dir.to_owned(),
            _lock: lock,
        })
    }

    pub fn load<T: DeserializeOwned>(&self) -> Result<Option<T>> {
        let path = self.dir.join("run.json");
        if !path.try_exists()? {
            return Ok(None);
        }
        let state = serde_json::from_reader(File::open(&path)?)
            .with_context(|| format!("invalid state in {}", path.display()))?;
        Ok(Some(state))
    }

    pub fn save<T: Serialize>(&self, value: &T) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(&self.dir)?;
        serde_json::to_writer_pretty(&mut tmp, value)?;
        tmp.as_file().sync_all()?;
        tmp.persist(self.dir.join("run.json"))?;
        #[cfg(unix)]
        File::open(&self.dir)?.sync_all()?;
        Ok(())
    }
}
