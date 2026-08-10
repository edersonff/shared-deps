use std::process::ExitCode;

use crate::cache::{home_dir, Cache};
use crate::fail;
use crate::link::human_bytes;
use crate::out::Json;

pub fn run(json: Json) -> ExitCode {
    let dir = home_dir();
    let cache = match Cache::load(&dir) {
        Ok(c) => c,
        Err(_) => {
            return fail(
                json,
                "shared cache is not initialized",
                "no cache.json found",
                "run shared-deps init first",
            );
        }
    };
    if cache.projects.is_empty() {
        let summary = "no projects linked yet";
        json.print_ok(
            summary,
            &serde_json::json!({
                "cache": dir.display().to_string(),
                "projects": serde_json::Value::Array(vec![]),
                "shared_entries": 0,
                "bytes_saved": 0,
            }),
        );
        return ExitCode::SUCCESS;
    }
    let bytes_saved = cache.bytes_saved();
    let summary = format!(
        "{} project{}, {} shared entries, {} saved",
        cache.projects.len(),
        if cache.projects.len() == 1 { "" } else { "s" },
        cache.shared.len(),
        human_bytes(bytes_saved)
    );
    let mut rows: Vec<serde_json::Value> = Vec::new();
    if !json.enabled {
        println!();
        println!(
            "  {:<40}  {:<8}  {:<8}",
            "project", "shared", "forked"
        );
        println!("  {}", "-".repeat(60));
    }
    let mut entries: Vec<_> = cache.projects.iter().collect();
    entries.sort_by(|a, b| a.0.cmp(b.0));
    for (path, project) in entries {
        let display = display_path(path);
        rows.push(serde_json::json!({
            "project": path,
            "shared": project.shared.len(),
            "forked": project.forked.len(),
        }));
        if !json.enabled {
            println!(
                "  {:<40}  {:<8}  {:<8}",
                display,
                project.shared.len(),
                project.forked.len()
            );
        }
    }
    if !json.enabled {
        println!("  {}", "-".repeat(60));
        println!(
            "  {:<40}  {:<8}  {:<8}",
            "total",
            cache.shared.len(),
            cache.projects.values().map(|p| p.forked.len()).sum::<usize>(),
        );
        println!("  {} saved across all projects", human_bytes(bytes_saved));
        println!();
    }
    let payload = serde_json::json!({
        "cache": dir.display().to_string(),
        "projects": rows,
        "shared_entries": cache.shared.len(),
        "bytes_saved": bytes_saved,
    });
    if json.enabled {
        let mut obj = serde_json::Map::new();
        obj.insert("state".to_string(), serde_json::Value::String("ok".to_string()));
        obj.insert("summary".to_string(), serde_json::Value::String(summary));
        if let serde_json::Value::Object(m) = payload {
            for (k, v) in m {
                obj.insert(k, v);
            }
        }
        println!("{}", serde_json::Value::Object(obj));
    }
    ExitCode::SUCCESS
}

fn display_path(path: &str) -> String {
    if let Ok(home) = std::env::var("HOME") {
        if let Some(rest) = path.strip_prefix(&home) {
            return format!("~{rest}");
        }
    }
    let parts: Vec<&str> = path.split('/').filter(|p| !p.is_empty()).collect();
    if parts.len() <= 2 {
        path.to_string()
    } else {
        format!("{}/{}", parts[parts.len() - 2], parts[parts.len() - 1])
    }
}
