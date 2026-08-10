# shared-deps

Shares one copy of a dependency across sheol projects on the same machine. Forks only when version constraints conflict.

## Input

`init` takes nothing. `link <project>`, `unlink <project>` take a sheol project path. `status` takes nothing.

## Output

One line per action: shared, forked, or freed. `--json` returns the same information as a machine-readable object.

## Run it

```
shared-deps init
shared-deps link ~/Documentos/project-a
shared-deps link ~/Documentos/project-b
shared-deps status
shared-deps unlink ~/Documentos/project-a
```

## What it does

Reads `sheol.json` `requires` for each project. For each entry, parses the tool (pip, npm, cargo, system) and the version constraint. Checks a shared cache at `~/.local/share/sheol-deps/`. If the version is compatible with what is already cached, the project gets a link. If the constraint conflicts with the cached version, the project gets a fork (its own copy). `status` reports what is shared, what is forked, and the disk saved.

## Exit codes

- `0` — done
- `1` — unknown command, or missing argument
- `2` — cache not initialized, or project has no sheol.json

## What breaks

- A `requires` entry that is not `name`, `name>=x.y`, `name<=x.y`, `name==x.y`, `name^x.y`, `name~=x.y`, `name<x.y`, `name>x.y`, `name!=x.y` — skipped, reported in `status` as "unparsed".
- A project with no `sheol.json` at the path given — `link` refuses, exit 2.
- The cache dir is not writable — every command reports and exits 2.
- Two projects require the same package at incompatible versions — both get their own copy, no silent corruption.
- `unlink` on a project that is not linked — no-op, exit 0.

## Set SHEOL_DEPS_HOME

Point `shared-deps` at a different cache location by exporting `SHEOL_DEPS_HOME=/some/path` before running any command.
