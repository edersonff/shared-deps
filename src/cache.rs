use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

const CACHE_VERSION: u64 = 1;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct Cache {
    pub version: u64,
    pub projects: BTreeMap<String, ProjectEntry>,
    pub shared: BTreeMap<String, SharedEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ProjectEntry {
    pub shared: Vec<String>,
    pub forked: Vec<ForkRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ForkRecord {
    pub name: String,
    pub shared_version: String,
    pub needed: String,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SharedEntry {
    pub path: String,
    pub version: String,
    pub size_bytes: u64,
}

impl Cache {
    pub fn new() -> Cache {
        Cache {
            version: CACHE_VERSION,
            projects: BTreeMap::new(),
            shared: BTreeMap::new(),
        }
    }

    pub fn load(dir: &Path) -> Result<Cache, LoadError> {
        let file = dir.join("cache.json");
        if !dir.exists() {
            return Err(LoadError::NotInitialized {
                dir: dir.display().to_string(),
            });
        }
        let text = std::fs::read_to_string(&file).map_err(|e| LoadError::Read {
            path: file.display().to_string(),
            reason: e.to_string(),
        })?;
        let cache: Cache = serde_json::from_str(&text).map_err(|e| LoadError::Parse {
            reason: e.to_string(),
        })?;
        if cache.version != CACHE_VERSION {
            return Err(LoadError::VersionMismatch {
                found: cache.version,
                expected: CACHE_VERSION,
            });
        }
        Ok(cache)
    }

    pub fn save(&self, dir: &Path) -> Result<(), SaveError> {
        let file = dir.join("cache.json");
        std::fs::create_dir_all(dir).map_err(|e| SaveError::Write {
            path: dir.display().to_string(),
            reason: e.to_string(),
        })?;
        let json = serde_json::to_string_pretty(self).map_err(|e| SaveError::Serialize {
            reason: e.to_string(),
        })?;
        let tmp = dir.join("cache.json.tmp");
        std::fs::write(&tmp, json).map_err(|e| SaveError::Write {
            path: tmp.display().to_string(),
            reason: e.to_string(),
        })?;
        std::fs::rename(&tmp, &file).map_err(|e| SaveError::Rename {
            from: tmp.display().to_string(),
            to: file.display().to_string(),
            reason: e.to_string(),
        })?;
        Ok(())
    }

    pub fn bytes_saved(&self) -> u64 {
        let mut counts: std::collections::BTreeMap<String, u64> = std::collections::BTreeMap::new();
        for project in self.projects.values() {
            for name in &project.shared {
                *counts.entry(name.clone()).or_insert(0) += 1;
            }
        }
        let mut total: u64 = 0;
        for (name, count) in &counts {
            if let Some(entry) = self.shared.get(name) {
                if *count > 1 {
                    total += entry.size_bytes * (*count - 1);
                }
            }
        }
        total
    }
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum LoadError {
    NotInitialized { dir: String },
    Read { path: String, reason: String },
    Parse { reason: String },
    VersionMismatch { found: u64, expected: u64 },
}

#[derive(Debug)]
#[allow(dead_code)]
pub enum SaveError {
    Write { path: String, reason: String },
    Serialize { reason: String },
    Rename { from: String, to: String, reason: String },
}

pub fn home_dir() -> PathBuf {
    if let Ok(custom) = std::env::var("SHEOL_DEPS_HOME") {
        return PathBuf::from(custom);
    }
    if let Ok(xdg) = std::env::var("XDG_DATA_HOME") {
        return PathBuf::from(xdg).join("sheol-deps");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local").join("share").join("sheol-deps");
    }
    PathBuf::from(".sheol-deps")
}
