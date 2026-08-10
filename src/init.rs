use std::process::ExitCode;

use crate::cache::{home_dir, Cache, LoadError};
use crate::fail;
use crate::out::Json;

pub fn run(json: Json, force: bool) -> ExitCode {
    let dir = home_dir();
    if !force {
        match Cache::load(&dir) {
            Ok(_) => {
                let summary = format!("shared cache already at {}", dir.display());
                json.print_ok(
                    &summary,
                    &serde_json::json!({"cache": dir.display().to_string(), "force_required": true}),
                );
                return ExitCode::SUCCESS;
            }
            Err(LoadError::NotInitialized { .. }) => {}
            Err(LoadError::Read { path, reason }) => {
                return fail(
                    json,
                    &format!("cache file at {path} cannot be read"),
                    &reason,
                    "fix the file permissions, or run \"shared-deps init --force\" to reset (this destroys the existing cache)",
                );
            }
            Err(LoadError::Parse { reason }) => {
                return fail(
                    json,
                    "shared cache is corrupt",
                    &reason,
                    "run \"shared-deps init --force\" to reset, or fix cache.json by hand",
                );
            }
            Err(LoadError::VersionMismatch { found, expected }) => {
                return fail(
                    json,
                    "shared cache was written by a newer shared-deps",
                    &format!("cache version {found}, this binary understands version {expected}"),
                    "upgrade shared-deps, or run \"shared-deps init --force\" to start over (destroys existing cache)",
                );
            }
        }
    }
    let cache = Cache::new();
    if let Err(e) = cache.save(&dir) {
        return fail(
            json,
            &format!("cannot initialize shared cache at {}", dir.display()),
            &format!("{e:?}"),
            "set SHEOL_DEPS_HOME=<writable path> or fix permissions on the default location",
        );
    }
    let summary = if force {
        format!("shared cache reset at {}", dir.display())
    } else {
        format!("shared cache at {}", dir.display())
    };
    json.print_ok(&summary, &serde_json::json!({"cache": dir.display().to_string()}));
    ExitCode::SUCCESS
}
