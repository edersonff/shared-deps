mod cache;
mod init;
mod link;
mod manifest;
mod out;
mod status;
mod version;

use std::process::ExitCode;

use out::Json;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (json, force, rest) = split_flags(args);
    match parse(rest, force) {
        Cmd::Help => {
            print!("{}", usage());
            ExitCode::SUCCESS
        }
        Cmd::Version => {
            println!("shared-deps {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        Cmd::Init { force } => init::run(json, force),
        Cmd::Link { project } => link::run(&project, json),
        Cmd::Status => status::run(json),
        Cmd::Unlink { project } => link::run_unlink(&project, json),
        Cmd::UnknownWord(w) => {
            print!("\n  shared-deps has no command called {w}\n{}", usage());
            ExitCode::FAILURE
        }
        Cmd::Empty => {
            print!("{}", usage());
            ExitCode::FAILURE
        }
    }
}

enum Cmd {
    Help,
    Version,
    Init { force: bool },
    Link { project: String },
    Status,
    Unlink { project: String },
    UnknownWord(String),
    Empty,
}

fn parse(args: Vec<String>, force: bool) -> Cmd {
    if args.is_empty() {
        return Cmd::Empty;
    }
    let head = args[0].as_str();
    match head {
        "-h" | "--help" => Cmd::Help,
        "-V" | "--version" => Cmd::Version,
        "init" => Cmd::Init { force },
        "status" => Cmd::Status,
        "link" => match args.get(1) {
            Some(p) => Cmd::Link { project: p.clone() },
            None => Cmd::UnknownWord("link".to_string()),
        },
        "unlink" => match args.get(1) {
            Some(p) => Cmd::Unlink { project: p.clone() },
            None => Cmd::UnknownWord("unlink".to_string()),
        },
        other => Cmd::UnknownWord(other.to_string()),
    }
}

fn split_flags(args: Vec<String>) -> (Json, bool, Vec<String>) {
    let json = args.iter().any(|a| a == "--json");
    let force = args.iter().any(|a| a == "--force");
    let rest: Vec<String> = args
        .into_iter()
        .filter(|a| a != "--json" && a != "--force")
        .collect();
    (Json { enabled: json }, force, rest)
}

fn usage() -> String {
    let mut out = String::from(
        "\n  shared-deps keeps one copy of a dependency across sheol projects\n\n",
    );
    out.push_str("  init                  set up the shared cache at ~/.local/share/sheol-deps\n");
    out.push_str("  init --force          wipe the cache and start over (destroys all links)\n");
    out.push_str("  link <project>        share what is compatible, fork what conflicts\n");
    out.push_str("  status                show what is shared, what is forked, and the savings\n");
    out.push_str("  unlink <project>      remove a project from the shared cache\n\n");
    out.push_str("  --json                answer as json, for a program reading this\n");
    out.push_str("  --version             say which shared-deps this is\n\n");
    out.push_str("  set SHEOL_DEPS_HOME=<path> to use a different cache location\n\n");
    out
}

pub fn fail(json: Json, what: &str, detail: &str, fix: &str) -> ExitCode {
    json.print_err(what, detail, fix);
    ExitCode::FAILURE
}
