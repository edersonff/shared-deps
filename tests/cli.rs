use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn bin() -> PathBuf {
    let mut p = std::env::current_exe().unwrap();
    for _ in 0..4 {
        p.pop();
    }
    p.join("target").join("debug").join("shared-deps")
}

fn write_sheol_json(dir: &std::path::Path, requires: &[&str]) {
    let mut json = String::from(
        r#"{
  "schema": 1,
  "name": "test-project",
  "description": "test",
  "input": "x",
  "output": "y",
  "kind": "module",
  "tags": ["test"],
  "license": "MIT",
  "requires": ["#,
    );
    json.push_str(
        &requires
            .iter()
            .map(|r| format!("\"{r}\""))
            .collect::<Vec<_>>()
            .join(", "),
    );
    json.push_str(
        r#"],
  "cost": { "model": "free" }
}
"#,
    );
    fs::write(dir.join("sheol.json"), json).unwrap();
}

struct Sandbox {
    home: PathBuf,
    projects: PathBuf,
}

impl Sandbox {
    fn new() -> Sandbox {
        let tmp = tempfile::tempdir().unwrap();
        let home = tmp.path().join("home");
        let projects = tmp.path().join("projects");
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&projects).unwrap();
        let sandbox = Sandbox { home, projects };
        sandbox.preserve();
        sandbox
    }

    fn preserve(&self) {
        let leaked = self.home.parent().unwrap().to_path_buf();
        LEAKED.with(|c| *c.borrow_mut() = Some(leaked));
    }

    fn cmd(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(bin());
        cmd.env("SHEOL_DEPS_HOME", &self.home);
        cmd.env_remove("XDG_DATA_HOME");
        cmd.args(args);
        cmd
    }

    fn project(&self, name: &str, requires: &[&str]) -> PathBuf {
        let dir = self.projects.join(name);
        fs::create_dir_all(&dir).unwrap();
        write_sheol_json(&dir, requires);
        dir
    }
}

thread_local! {
    static LEAKED: std::cell::RefCell<Option<PathBuf>> = std::cell::RefCell::new(None);
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        LEAKED.with(|c| {
            if let Some(p) = c.borrow().as_ref() {
                let _ = fs::remove_dir_all(p);
            }
        });
    }
}

#[test]
fn init_creates_cache_file() {
    let s = Sandbox::new();
    let out = s.cmd(&["init"]).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    assert!(s.home.join("cache.json").exists());
    let body = fs::read_to_string(s.home.join("cache.json")).unwrap();
    assert!(body.contains("\"version\""));
    assert!(body.contains("\"projects\""));
    assert!(body.contains("\"shared\""));
}

#[test]
fn init_with_unwritable_dir_fails_with_fix() {
    let s = Sandbox::new();
    let unwritable = s.home.join("locked");
    fs::create_dir_all(&unwritable).unwrap();
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(&unwritable, fs::Permissions::from_mode(0o444)).unwrap();
    let out = s.cmd(&["init"]).env("SHEOL_DEPS_HOME", &unwritable).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("SHEOL_DEPS_HOME") || stderr.contains("permission"));
    fs::set_permissions(&unwritable, fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn status_without_init_says_run_init_first() {
    let s = Sandbox::new();
    let out = s.cmd(&["status"]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("init first"));
}

#[test]
fn status_empty_cache_says_no_projects() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let out = s.cmd(&["status"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("no projects linked"));
}

#[test]
fn link_without_sheol_json_says_not_a_sheol_project() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let empty = s.projects.join("empty");
    fs::create_dir_all(&empty).unwrap();
    let out = s.cmd(&["link", empty.to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("not a sheol project"));
    assert!(stderr.contains("sheol new"));
}

#[test]
fn link_without_init_says_run_init_first() {
    let s = Sandbox::new();
    let proj = s.project("p1", &[]);
    let out = s.cmd(&["link", proj.to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("init first"));
}

#[test]
fn link_with_malformed_sheol_json_says_check() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let proj = s.projects.join("broken");
    fs::create_dir_all(&proj).unwrap();
    fs::write(proj.join("sheol.json"), "{ not valid json").unwrap();
    let out = s.cmd(&["link", proj.to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("malformed"));
    assert!(stderr.contains("sheol check"));
}

#[test]
fn link_with_unparseable_requires_says_format() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let proj = s.project("weird", &["python>=notaversion"]);
    let out = s.cmd(&["link", proj.to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("cannot parse"));
}

#[test]
fn link_with_path_that_does_not_exist() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let out = s.cmd(&["link", "/tmp/shared-deps-does-not-exist-xyz"]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("does not exist") || stderr.contains("cannot read"));
}

#[test]
fn link_with_unknown_binary_forks() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let proj = s.project("p1", &["some-imaginary-tool>=1.0"]);
    let out = s.cmd(&["link", proj.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("forked"), "got: {stdout}");
}

#[test]
fn link_known_binary_registers_shared() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let proj = s.project("p1", &["python>=3.0"]);
    let out = s.cmd(&["link", proj.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("shared"));
}

#[test]
fn link_two_projects_with_compatible_requires_share_entry() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let p1 = s.project("p1", &["python>=3.0"]);
    let p2 = s.project("p2", &["python>=3.0"]);
    s.cmd(&["link", p1.to_str().unwrap()]).output().unwrap();
    let out = s.cmd(&["link", p2.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success());
    let status = s.cmd(&["status"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(stdout.contains("p1"));
    assert!(stdout.contains("p2"));
    let cache = fs::read_to_string(s.home.join("cache.json")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&cache).unwrap();
    let shared_keys: Vec<&str> = parsed["shared"]
        .as_object()
        .unwrap()
        .keys()
        .map(|k| k.as_str())
        .collect();
    assert!(
        shared_keys.iter().any(|k| k.starts_with("python@")),
        "shared keys: {shared_keys:?}"
    );
}

#[test]
fn link_with_conflicting_version_forks() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let p1 = s.project("p1", &["python>=3.0"]);
    s.cmd(&["link", p1.to_str().unwrap()]).output().unwrap();
    let cache_before = fs::read_to_string(s.home.join("cache.json")).unwrap();
    let parsed: serde_json::Value = serde_json::from_str(&cache_before).unwrap();
    let python_key = parsed["shared"]
        .as_object()
        .unwrap()
        .keys()
        .find(|k| k.starts_with("python@"))
        .unwrap()
        .clone();
    let installed_version = python_key.trim_start_matches("python@").to_string();
    let major: u64 = installed_version.split('.').next().unwrap().parse().unwrap();
    let conflicting_minor = format!("python=={}.{}.999", major, 999);
    let p2 = s.project("p2", &[&conflicting_minor]);
    let out = s.cmd(&["link", p2.to_str().unwrap()]).output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(
        stdout.contains("forked"),
        "expected forked, got: {stdout}"
    );
}

#[test]
fn unlink_removes_project_from_cache() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let p1 = s.project("p1", &["python>=3.0"]);
    s.cmd(&["link", p1.to_str().unwrap()]).output().unwrap();
    let out = s.cmd(&["unlink", p1.to_str().unwrap()]).output().unwrap();
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let status = s.cmd(&["status"]).output().unwrap();
    let stdout = String::from_utf8_lossy(&status.stdout).to_string();
    assert!(stdout.contains("no projects") || !stdout.contains("p1"));
    assert!(!p1.join(".sheol-deps").exists());
}

#[test]
fn unlink_unknown_project_says_not_linked() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let p1 = s.project("p1", &[]);
    let out = s.cmd(&["unlink", p1.to_str().unwrap()]).output().unwrap();
    assert!(!out.status.success());
    let stderr = String::from_utf8_lossy(&out.stderr).to_string();
    assert!(stderr.contains("not linked"));
}

#[test]
fn json_output_for_status() {
    let s = Sandbox::new();
    s.cmd(&["init"]).output().unwrap();
    let out = s.cmd(&["status", "--json"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let parsed: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(parsed["state"], "ok");
    assert_eq!(parsed["projects"].as_array().unwrap().len(), 0);
}

#[test]
fn json_output_for_init() {
    let s = Sandbox::new();
    let out = s.cmd(&["init", "--json"]).output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    let parsed: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert_eq!(parsed["state"], "ok");
    assert!(parsed["cache"].as_str().unwrap().len() > 0);
}

#[test]
fn help_works() {
    let out = s_of_nowt();
    fn s_of_nowt() -> std::process::Output {
        Command::new(bin()).arg("--help").output().unwrap()
    }
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("init"));
    assert!(stdout.contains("link"));
    assert!(stdout.contains("status"));
    assert!(stdout.contains("unlink"));
}

#[test]
fn unknown_command_says_no_command_called() {
    let out = Command::new(bin()).arg("frobnicate").output().unwrap();
    assert!(!out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("no command called"));
}

#[test]
fn version_prints_pkg_version() {
    let out = Command::new(bin()).arg("--version").output().unwrap();
    assert!(out.status.success());
    let stdout = String::from_utf8_lossy(&out.stdout).to_string();
    assert!(stdout.contains("shared-deps"));
}
