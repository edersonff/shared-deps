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
            Err(_) => {}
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
