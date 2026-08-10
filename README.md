# shared-deps

One copy of a dependency across sheol projects, instead of one per folder. Reads
`sheol.json` `requires`, dedups when versions are compatible, forks only when a
project genuinely conflicts with what is already shared. No server, no config
file, no daemon — one binary, four commands.

## Input

A sheol project folder for `link` and `unlink`. Nothing for `init` and `status`.

## Output

`init`, `link`, and `unlink` print a one-line report. `status` prints a table:
one row per project, then a total row, then a single line with the savings.
`--json` returns the same answer as json for every command.

## Run it

    shared-deps init
    shared-deps link ~/projects/my-thing
    shared-deps status
    shared-deps unlink ~/projects/my-thing

Set `SHEOL_DEPS_HOME=<path>` to put the cache somewhere other than
`~/.local/share/sheol-deps`.

## What it does

For each entry in the project's `sheol.json` `requires`, `link` decides one of
three things:

- **share** — a shared entry already exists at a compatible version, so the
  project references it
- **register and share** — this is the first project to bring this dep in, so
  the resolved binary gets added to the shared cache, then the project references it
- **fork** — the version needed and the version shared cannot both be satisfied,
  so the project keeps its own copy and the report says so by name

The decision is recorded in `~/.local/share/sheol-deps/cache.json` and reflected
in `<project>/.sheol-deps/<name>.json` marker files. Each marker names the shared
path and version, so a downstream installer (a future `sheol install` hook, or
any script that respects the marker) knows where to point.

`python` and `python3` map to one canonical entry. `rust` and `rustc` map to one
canonical entry. Other names are kept verbatim.

## What it knows how to probe

System binaries only in this version:

    python python3 rust rustc cargo node npm ffmpeg ffprobe yt-dlp patchright go

Anything else in `requires` (a pip package like `browser_cookie3>=0.16`, an npm
package, a cargo crate) is recorded as a fork with the reason `"not a known
binary — fork by default"`. The decision is still tracked; the actual install is
not. This is the v1 scope and it is stated plainly.

## What v1 does not do

- It does not move files into your venv, node_modules, or target dir. v1 records
  the dedup decision and writes markers; the actual package-level dedup across
  per-project virtual environments is on the roadmap.
- It does not run pip, npm, or cargo. Installing is `sheol install`'s job.
- The "saved" number is computed from the size of the shared binaries on disk
  (python, ffmpeg, etc), measured with `std::fs::metadata` against the resolved
  path. It is the dedup math — `size × (project_count - 1)` per shared entry —
  not the sum of per-project references.
- It does not take a file lock. Two terminals running `link` at the same time on
  different projects race on the cache file, and the last writer wins. Run links
  serially.
- It does not dedup at the pip/npm/cargo package level. If you need that today,
  run pnpm, cargo workspaces, or a shared wheels cache. This module is the
  sheol-aware layer above them.

## What it needs

A sheol project (a folder with `sheol.json`) for `link` and `unlink`. A writable
folder for the cache. `which` on PATH for binary probing.

## What breaks

Measured on rust 1.95, linux:

- `link` on a folder with no sheol.json → exit 1, `"not a sheol project"`, fix
  tells you to run `sheol new .` first
- `link` on a path that does not exist → exit 1, `"cannot read project"`, fix
  names the bad path
- `link` when the cache was never initialized → exit 1, fix says
  `run shared-deps init first`
- `link` when the cache is corrupt → exit 1, says `"shared cache is corrupt"`,
  fix says `run "shared-deps init --force" to reset`
- `link` when the cache was written by a newer shared-deps → exit 1, names the
  version mismatch, fix says upgrade or `init --force`
- `link` with malformed sheol.json → exit 1, fix says run `sheol check .`
- `link` with a requires entry shared-deps cannot parse (e.g. `python>=abc`,
  `python>=1,<2`, `python==1.0-alpha`) → exit 1, fix names the specific issue:
  unparseable version, multi-op range, pre-release/build tag
- `link` with a version conflict (shared has python 3.14.6, project needs
  python>=3.15) → exit 0, the entry is reported as forked by name, with the
  shared version and the needed version in the message
- `link` against a shared entry whose binary path no longer exists → the stale
  entry is dropped from the cache, the project records a fork with reason
  `shared entry ... no longer exists`
- `link` when `which` is missing or the known binary is not installed → fork
  with reason naming the missing tool, distinct from `not a known binary`
- `init` on a folder shared-deps cannot write to → exit 1, fix suggests
  `SHEOL_DEPS_HOME=<writable path>`
- `init` on an already-initialized cache → exit 0, prints `"already at <path>"`
  and leaves the cache alone; `init --force` wipes it
- `init` on a corrupt cache → exit 1, refuses to wipe silently; fix names
  `init --force` as the destructive option
- `unlink` on a project that was never linked → exit 1, fix says pass a project
  you have linked
- `unlink` on a project whose marker folder is not removable → exit 1, cache
  update succeeds, fix names the folder to delete by hand
- `unlink` garbage-collects shared entries that no project references

## Defaults

Cache at `~/.local/share/sheol-deps`, or `$XDG_DATA_HOME/sheol-deps`, or
`$SHEOL_DEPS_HOME` if set. Atomic write via `cache.json.tmp` then rename (single
process; concurrent links are not guarded — see "What v1 does not do").

## Exit codes

`0` it worked, or there was nothing to do (already initialized, already linked).
`1` something is wrong and the message says what and what to do next.

## Why rust

Sheol is rust. The operations are filesystem, json, and version string parsing —
all of those are stable in std and serde. The binary is one file, no runtime
dependency, and it composes with the rest of the shelf.
