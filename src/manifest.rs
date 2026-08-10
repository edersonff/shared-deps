use std::path::Path;

use serde::Deserialize;

#[derive(Debug, Deserialize)]
pub struct Manifest {
    #[serde(default)]
    pub requires: Vec<String>,
}

pub fn read_requires(folder: &Path) -> Result<Vec<String>, ManifestError> {
    let file = folder.join("sheol.json");
    if !file.exists() {
        return Err(ManifestError::NotASheolProject {
            path: folder.display().to_string(),
        });
    }
    let text = std::fs::read_to_string(&file).map_err(|e| ManifestError::Read {
        path: file.display().to_string(),
        reason: e.to_string(),
    })?;
    let manifest: Manifest = serde_json::from_str(&text).map_err(|e| ManifestError::Parse {
        path: file.display().to_string(),
        reason: e.to_string(),
    })?;
    Ok(manifest.requires)
}

#[derive(Debug)]
pub enum ManifestError {
    NotASheolProject { path: String },
    Read { path: String, reason: String },
    Parse { path: String, reason: String },
}
