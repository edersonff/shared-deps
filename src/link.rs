use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::cache::{home_dir, Cache, ForkRecord, ProjectEntry, SharedEntry};
use crate::fail;
use crate::manifest::{read_requires, ManifestError};
use crate::out::Json;
use crate::version::{Constraint, Version};

const BINARIES: &[(&str, &str, &[&str])] = &[
    ("python", "python3", &["--version"]),
    ("python3", "python3", &["--version"]),
    ("rust", "rustc", &["--version"]),
    ("rustc", "rustc", &["--version"]),
    ("cargo", "cargo", &["--version"]),
    ("node", "node", &["--version"]),
    ("npm", "npm", &["--version"]),
    ("ffmpeg", "ffmpeg", &["-version"]),
    ("ffprobe", "ffprobe", &["-version"]),
    ("yt-dlp", "yt-dlp", &["--version"]),
    ("patchright", "patchright", &["--version"]),
    ("go", "go", &["version"]),
];

fn canonical_name(name: &str) -> String {
    match name {
        "python3" => "python".to_string(),
        "rustc" => "rust".to_string(),
        _ => name.to_string(),
    }
}

pub fn run(project: &str, json: Json) -> ExitCode {
    let dir = home_dir();
    let mut cache = match Cache::load(&dir) {
        Ok(c) => c,
        Err(e) => {
            return fail_load(json, &e);
        }
    };
    let project_path = match resolve_project(project) {
        Ok(p) => p,
        Err(e) => {
            return fail(
                json,
                &format!("cannot read project at {project}"),
                &e,
                "pass a folder that exists and contains sheol.json",
            );
        }
    };
    let requires = match read_requires(&project_path) {
        Ok(r) => r,
        Err(ManifestError::NotASheolProject { path }) => {
            return fail(
                json,
                &format!("{project} is not a sheol project"),
                &format!("no sheol.json in {path}"),
                "run \"sheol new .\" first",
            );
        }
        Err(ManifestError::Read { path, reason }) => {
            return fail(json, &format!("cannot read {path}"), &reason, "check file permissions");
        }
        Err(ManifestError::Parse { path, reason }) => {
            return fail(
                json,
                &format!("sheol.json at {path} is malformed"),
                &reason,
                "run \"sheol check .\" to see what is wrong",
            );
        }
    };

    let mut constraints = Vec::new();
    let mut bad: Vec<(String, String)> = Vec::new();
    for raw in &requires {
        match Constraint::parse(raw) {
            Ok(c) => constraints.push(c),
            Err(e) => bad.push((raw.clone(), e.reason)),
        }
    }
    if !bad.is_empty() {
        let summary = bad
            .iter()
            .map(|(r, reason)| format!("{r} ({reason})"))
            .collect::<Vec<_>>()
            .join("; ");
        return fail(
            json,
            "cannot parse some requires entries",
            &summary,
            "supported formats: name, name>=1.2, name==1.2, name<2.0, name!=1.0, name^1.2, name~=1.2",
        );
    }

    let mut shared_keys: Vec<String> = Vec::new();
    let mut forks: Vec<ForkRecord> = Vec::new();

    let was_linked = cache.projects.contains_key(&project_path.display().to_string());

    for c in &constraints {
        match decide(c, &cache) {
            Decision::ShareWith(key) => {
                if !shared_keys.contains(&key) {
                    shared_keys.push(key);
                }
            }
            Decision::Register { key, entry } => {
                cache.shared.insert(key.clone(), entry);
                if !shared_keys.contains(&key) {
                    shared_keys.push(key);
                }
            }
            Decision::StaleShared { key, reason } => {
                cache.shared.remove(&key);
                forks.push(ForkRecord {
                    name: c.name.clone(),
                    shared_version: "stale".to_string(),
                    needed: needed_text(&c.raw),
                    reason,
                });
            }
            Decision::Fork(record) => forks.push(record),
        }
    }

    let key = project_path.display().to_string();
    cache.projects.insert(
        key.clone(),
        ProjectEntry {
            shared: shared_keys.clone(),
            forked: forks.clone(),
        },
    );

    if was_linked {
        garbage_collect_orphans(&mut cache);
    }

    if let Err(e) = cache.save(&dir) {
        return fail(
            json,
            "cannot write shared cache",
            &format!("{e:?}"),
            "check the cache dir is writable, or set SHEOL_DEPS_HOME=<writable path>",
        );
    }
    if let Err(e) = write_markers(&project_path, &shared_keys, &forks, &cache.shared) {
        return fail(json, "cannot write project markers", &e, "check project folder is writable");
    }

    let bytes_saved = cache.bytes_saved();
    let fork_names: Vec<&str> = forks.iter().map(|f| f.name.as_str()).collect();
    let summary = if forks.is_empty() {
        format!(
            "{} shared, 0 forked{}",
            shared_keys.len(),
            if bytes_saved > 0 {
                format!(", {} saved", human_bytes(bytes_saved))
            } else {
                String::new()
            }
        )
    } else {
        format!(
            "{} shared, {} forked ({}){}",
            shared_keys.len(),
            forks.len(),
            fork_names.join(", "),
            if bytes_saved > 0 {
                format!(", {} saved", human_bytes(bytes_saved))
            } else {
                String::new()
            }
        )
    };
    let payload = serde_json::json!({
        "cache": dir.display().to_string(),
        "project": key,
        "shared_count": shared_keys.len(),
        "forked_count": forks.len(),
        "bytes_saved": bytes_saved,
        "forks": forks.iter().map(|f| serde_json::json!({
            "name": f.name,
            "shared_version": f.shared_version,
            "needed": f.needed,
            "reason": f.reason,
        })).collect::<Vec<_>>(),
    });
    json.print_ok(&summary, &payload);
    ExitCode::SUCCESS
}

pub fn run_unlink(project: &str, json: Json) -> ExitCode {
    let dir = home_dir();
    let mut cache = match Cache::load(&dir) {
        Ok(c) => c,
        Err(e) => return fail_load(json, &e),
    };
    let project_path = match resolve_project(project) {
        Ok(p) => p,
        Err(e) => {
            return fail(json, &format!("cannot read project at {project}"), &e, "pass a folder that exists");
        }
    };
    let key = project_path.display().to_string();
    let removed = cache.projects.remove(&key);
    if removed.is_none() {
        return fail(
            json,
            &format!("{project} is not linked"),
            "no project entry in cache",
            "pass a project you have linked with \"shared-deps link\"",
        );
    }
    garbage_collect_orphans(&mut cache);
    if let Err(e) = cache.save(&dir) {
        return fail(json, "cannot write shared cache", &format!("{e:?}"), "check the cache dir is writable");
    }
    let markers = project_path.join(".sheol-deps");
    if markers.exists() {
        if let Err(e) = std::fs::remove_dir_all(&markers) {
            return fail(
                json,
                "unlink recorded but cannot remove project markers",
                &e.to_string(),
                &format!("delete {} by hand", markers.display()),
            );
        }
    }
    let summary = format!("unlinked {project}");
    json.print_ok(
        &summary,
        &serde_json::json!({"project": key, "removed_entries": removed.unwrap().shared.len()}),
    );
    ExitCode::SUCCESS
}

pub fn fail_load(json: Json, e: &crate::cache::LoadError) -> ExitCode {
    use crate::cache::LoadError;
    match e {
        LoadError::NotInitialized { dir } => fail(
            json,
            "shared cache is not initialized",
            &format!("no cache at {dir}"),
            "run shared-deps init first",
        ),
        LoadError::Read { path, reason } => fail(
            json,
            &format!("cache file at {path} cannot be read"),
            reason,
            "fix the file permissions, or run \"shared-deps init --force\" to reset",
        ),
        LoadError::Parse { reason } => fail(
            json,
            "shared cache is corrupt",
            reason,
            "run \"shared-deps init --force\" to reset, or fix cache.json by hand",
        ),
        LoadError::VersionMismatch { found, expected } => fail(
            json,
            "shared cache was written by a newer shared-deps",
            &format!("cache version {found}, this binary understands version {expected}"),
            "upgrade shared-deps, or run \"shared-deps init --force\" to start over",
        ),
    }
}

enum Decision {
    ShareWith(String),
    Register { key: String, entry: SharedEntry },
    Fork(ForkRecord),
    StaleShared { key: String, reason: String },
}

fn decide(c: &Constraint, cache: &Cache) -> Decision {
    let canon = canonical_name(&c.name);
    let c_canon = Constraint {
        name: canon.clone(),
        op: c.op,
        version: c.version.clone(),
        raw: c.raw.clone(),
    };
    if let Some(key) = find_compatible_shared(&c_canon, cache) {
        let entry = cache.shared.get(&key).cloned().unwrap();
        if !std::path::Path::new(&entry.path).exists() {
            let reason = format!("shared entry {} points at {} which no longer exists — forking", key, entry.path);
            return Decision::StaleShared { key, reason };
        }
        if !c_canon.satisfies(&Version {
            parts: Version::parse(&entry.version).map(|v| v.parts).unwrap_or_default(),
        }) {
            return Decision::Fork(ForkRecord {
                name: c.name.clone(),
                shared_version: entry.version.clone(),
                needed: needed_text(&c.raw),
                reason: format!("shared has {} {}, project needs {}", c.name, entry.version, c.raw),
            });
        }
        return Decision::ShareWith(key);
    }
    if let Some(probe) = probe_binary(&c.name) {
        if let Some(version) = &probe.version {
            let v = Version {
                parts: Version::parse(version).map(|v| v.parts).unwrap_or_default(),
            };
            if !c_canon.satisfies(&v) {
                return Decision::Fork(ForkRecord {
                    name: c.name.clone(),
                    shared_version: version.clone(),
                    needed: needed_text(&c.raw),
                    reason: format!(
                        "system has {} {}, project needs {} — install a compatible version first",
                        c.name, version, c.raw
                    ),
                });
            }
            let key = format!("{}@{}", canon, version);
            return Decision::Register {
                key,
                entry: SharedEntry {
                    path: probe.binary.to_string_lossy().to_string(),
                    version: version.clone(),
                    size_bytes: probe.size_bytes,
                },
            };
        }
        return Decision::Fork(ForkRecord {
            name: c.name.clone(),
            shared_version: "unknown".to_string(),
            needed: needed_text(&c.raw),
            reason: format!(
                "{} is installed but version probe returned nothing — fork by default",
                c.name
            ),
        });
    }
    if BINARIES.iter().any(|(n, _, _)| *n == c.name) {
        return Decision::Fork(ForkRecord {
            name: c.name.clone(),
            shared_version: "missing".to_string(),
            needed: needed_text(&c.raw),
            reason: format!(
                "{} is a known binary but is not installed or could not be probed (is \"which\" on PATH?) — fork by default",
                c.name
            ),
        });
    }
    Decision::Fork(ForkRecord {
        name: c.name.clone(),
        shared_version: "none".to_string(),
        needed: needed_text(&c.raw),
        reason: format!(
            "no shared entry and {} is not a known binary — fork by default",
            c.name
        ),
    })
}

struct Probe {
    binary: PathBuf,
    version: Option<String>,
    size_bytes: u64,
}

fn probe_binary(name: &str) -> Option<Probe> {
    let entry = BINARIES.iter().find(|(n, _, _)| *n == name)?;
    let (binary, version) = run_version_probe(entry.1, entry.2)?;
    let size_bytes = std::fs::metadata(&binary).map(|m| m.len()).unwrap_or(0);
    Some(Probe {
        binary,
        version,
        size_bytes,
    })
}

fn run_version_probe(cmd: &str, args: &[&str]) -> Option<(PathBuf, Option<String>)> {
    let output = std::process::Command::new(cmd).args(args).output().ok()?;
    let bytes = if output.stdout.is_empty() { &output.stderr[..] } else { &output.stdout[..] };
    let text = String::from_utf8_lossy(bytes).to_string();
    let path = which_path(cmd)?;
    Some((path, first_version(&text)))
}

fn which_path(cmd: &str) -> Option<PathBuf> {
    let output = std::process::Command::new("which").arg(cmd).output().ok()?;
    if !output.status.success() {
        return None;
    }
    let s = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if s.is_empty() { None } else { Some(PathBuf::from(s)) }
}

fn first_version(text: &str) -> Option<String> {
    let mut current = String::new();
    let mut dots = 0u8;
    let mut active = false;
    for ch in text.chars() {
        if ch.is_ascii_digit() {
            active = true;
            current.push(ch);
        } else if active && ch == '.' {
            current.push(ch);
            dots += 1;
        } else if active && dots >= 1 {
            return Some(current);
        } else {
            current.clear();
            dots = 0;
            active = false;
        }
    }
    if active && dots >= 1 { Some(current) } else { None }
}

fn find_compatible_shared(c: &Constraint, cache: &Cache) -> Option<String> {
    let canon = canonical_name(&c.name);
    for (key, entry) in &cache.shared {
        let key_name = key.split('@').next().unwrap_or(key);
        if key_name != canon {
            continue;
        }
        let other = Constraint {
            name: canon.clone(),
            op: Some(crate::version::Op::Eq),
            version: Some(Version::parse(&entry.version).map(|v| v.parts).unwrap_or_default()),
            raw: format!("{}=={}", canon, entry.version),
        };
        if c.intersects(&other) {
            return Some(key.clone());
        }
    }
    None
}

fn garbage_collect_orphans(cache: &mut Cache) {
    let referenced: std::collections::BTreeSet<String> = cache
        .projects
        .values()
        .flat_map(|p| p.shared.iter().cloned())
        .collect();
    let orphans: Vec<String> = cache
        .shared
        .keys()
        .filter(|k| !referenced.contains(*k))
        .cloned()
        .collect();
    for o in orphans {
        cache.shared.remove(&o);
    }
}

fn needed_text(raw: &str) -> String {
    raw.split(['>', '<', '=', '~', '^'])
        .last()
        .unwrap_or("")
        .trim()
        .to_string()
}

fn resolve_project(p: &str) -> Result<PathBuf, String> {
    let expanded = expand_tilde(p);
    let absolute = if expanded.is_absolute() {
        expanded
    } else {
        std::env::current_dir().map_err(|e| e.to_string())?.join(expanded)
    };
    if !absolute.exists() {
        return Err(format!("path does not exist: {}", absolute.display()));
    }
    if !absolute.is_dir() {
        return Err(format!("not a folder: {}", absolute.display()));
    }
    absolute.canonicalize().map_err(|e| e.to_string())
}

fn expand_tilde(p: &str) -> PathBuf {
    if let Some(rest) = p.strip_prefix("~/") {
        if let Ok(home) = std::env::var("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(p)
}

fn write_markers(
    project: &Path,
    shared: &[String],
    forks: &[ForkRecord],
    shared_map: &std::collections::BTreeMap<String, SharedEntry>,
) -> Result<(), String> {
    let dir = project.join(".sheol-deps");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    for name in shared {
        if let Some(entry) = shared_map.get(name) {
            let marker = serde_json::json!({
                "name": name,
                "shared_path": entry.path,
                "version": entry.version,
            });
            let file = dir.join(format!("{name}.json"));
            std::fs::write(&file, serde_json::to_string_pretty(&marker).unwrap_or_default())
                .map_err(|e| e.to_string())?;
        }
    }
    let forks_file = dir.join("_forks.json");
    if forks.is_empty() {
        let _ = std::fs::remove_file(forks_file);
    } else {
        let arr: Vec<_> = forks
            .iter()
            .map(|f| {
                serde_json::json!({
                    "name": f.name,
                    "shared_version": f.shared_version,
                    "needed": f.needed,
                    "reason": f.reason,
                })
            })
            .collect();
        std::fs::write(
            &forks_file,
            serde_json::to_string_pretty(&serde_json::Value::Array(arr)).unwrap_or_default(),
        )
        .map_err(|e| e.to_string())?;
    }
    Ok(())
}

pub fn human_bytes(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = KB * 1024;
    const GB: u64 = MB * 1024;
    if n >= GB {
        format!("{:.1} GB", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.0} MB", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.0} KB", n as f64 / KB as f64)
    } else {
        format!("{n} B")
    }
}
