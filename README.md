# shared-deps

One copy of a dependency across sheol projects, instead of one per folder. Reads
`sheol.json` `requires`, dedups when versions are compatible, forks only when a
project genuinely conflicts with what is already shared. No server, no config
file, no daemon — one binary, four commands.

## Input

A sheol project folder for `link` and `unlink`. Nothing for `init` and `status`.

## Output

A one-line report per command. `--json` for the same answer as json.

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

- **share** — the system already has a compatible version (or another project
  already shared one), so the project references the shared entry
- **register and share** — this is the first project to bring this dep in, so the
  resolved binary gets added to the shared cache, then the project references it
- **fork** — the version needed and the version shared cannot both be satisfied,
  so the project keeps its own copy and the report says so by name

The decision is recorded in `~/.local/share/sheol-deps/cache.json` and reflected
in `<project>/.sheol-deps/<name>.json` marker files. Each marker names the shared
path and version, so a downstream installer (a future `sheol install` hook, or
any script that respects the marker) knows where to point.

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

If you need pip/npm/cargo package-level dedup today, run pnpm, cargo workspaces,
or a shared wheels cache. This module is for the sheol-aware layer above them.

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
- `link` with malformed sheol.json → exit 1, fix says run `sheol check .`
- `link` with a requires entry shared-deps cannot parse (e.g. `python>=abc`)
  → exit 1, fix lists the supported formats
- `link` with a version conflict (shared has python 3.14.6, project needs
  python>=3.15) → exit 0, the entry is reported as forked by name, with the
  shared version and the needed version in the message
- `init` on a folder shared-deps cannot write to → exit 1, fix suggests
  `SHEOL_DEPS_HOME=<writable path>`
- `init` on an already-initialized cache → exit 0, prints `"already at <path>"`
  and leaves the cache alone; `init --force` wipes it
- `unlink` on a project that was never linked → exit 1, fix says pass a project
  you have linked
- `unlink` on a project whose marker folder is not removable → exit 1, cache
  update succeeds, fix names the folder to delete by hand

## Defaults

Cache at `~/.local/share/sheol-deps`, or `$XDG_DATA_HOME/sheol-deps`, or
`$SHEOL_DEPS_HOME` if set. Atomic write via `cache.json.tmp` then rename.

## Exit codes

`0` it worked, or there was nothing to do (already initialized, already linked).
`1` something is wrong and the message says what and what to do next.

## Why rust

Sheol is rust. The operations are filesystem, json, and version string parsing —
all of those are stable in std and serde. The binary is one file, no runtime
dependency, and it composes with the rest of the shelf.
