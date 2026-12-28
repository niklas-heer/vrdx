# Changelog

What changed in each vrdx release, written for people who use it. Versions follow
[Semantic Versioning](https://semver.org). Every version links to its downloads on GitHub.

## 0.5.0 - 2026-12-28

The dashboard has a new map and reading view, large collections are faster, and `vrdx init`
no longer overwrites text or files you wrote yourself.

### Added

- `vrdx completions bash|zsh|fish` prints a completion script for your shell.
- `vrdx chain` lists every record a decision replaced, oldest first. Before, the current decision showed no history.
- `vrdx validate` warns about records that still contain text from the template. The collection stays valid.
- `vrdx context` and `vrdx suggest` find simple English word forms, so "caching" and "cached" find "cache". Exact matches score higher.
- JSON output has more fields: `applies` in full records, `path` in `new`, `predecessors` in `chain` and `warnings` in `validate`.
- The dashboard names your project in its heading and page title, so you can tell two dashboards apart.
- You can print an open record from the dashboard. You get the whole text without buttons or navigation.

### Changed

- `score` in the JSON output of `vrdx context` and `vrdx suggest` can now be a decimal number, such as `0.75`. Before, it was always an integer. Check this if your script reads it.
- Invalid input for a new record always exits with code 2 and `invalid_input`, and the hint says what to correct. Before, an invalid date or a repeated tag exited with code 1, and an unknown status was reported as `usage`.
- `vrdx new` offers only the statuses it accepts. A new record cannot start as superseded.
- `vrdx new` prints the path including the collection folder, so you can open it directly.
- Large collections are faster. With 5,000 records, `suggest` takes less than half the time, `fmt --check` a little over half, and a `context` with many results about a seventh.
- The dashboard map shows each connected group separately, with replacements above what they replaced. Lines no longer run behind unrelated decisions, and phones get a single column.
- The dashboard stays quick with thousands of records. It shows about 150 decisions first, then more when you ask.
- Every selection and opened record in the dashboard has its own address, so Back and Forward work step by step.
- `vrdx init` keeps the collection folder you chose earlier when you run it again without `--dir`.
- `vrdx init` refuses a collection folder that it needs for its own files, and a path that is not a folder.
- `vrdx fmt` no longer replaces read-only files. It names the file and changes nothing.

### Fixed

- `vrdx new --edit` keeps the comments you write in the metadata.
- A draft from a failed editor never counts as a decision, even if your temporary folder is inside the collection.
- `vrdx new --from-json` accepts only a JSON object, and a status must be a string in JSON and Markdown.
- `vrdx validate` names the right file when a replaced record has the wrong status, and names every file in a replacement loop.
- `vrdx context` no longer matches short words against the random part of an ID. Before, a question about a "DB" could rank an unrelated record first.
- `vrdx context` ignores question words such as "do" and "does". Before, "do" also matched "Adopt".
- `vrdx prompt` uses your `--dir` in the commands it prints.
- `vrdx dashboard` tells you when another program uses its port, and suggests another one.
- The dashboard always answers. Before, a page could hang while it loaded, or while another tab read slowly.
- The dashboard displays tables, nested lists, task lists and links between records correctly. Raw HTML stays visible as text.
- A changed file no longer moves your scroll position or keyboard focus in the dashboard.
- The dashboard says so when its server has stopped, when a record is missing and when a file could not be read.
- `vrdx init` changes only its own block in `AGENTS.md`. Before, marker text in a code example or a sentence could make it overwrite your own text. If it is not sure, it stops and changes nothing.
- `vrdx init` never replaces a skill file it did not write, never writes outside the project, and leaves existing files complete if a write fails.
- `vrdx init` checks that it can write to every folder before it changes anything. Before, a read-only file or folder could leave the setup half done.
- On macOS, `vrdx fmt` keeps the access control list and extended attributes of your files.
- The command that `vrdx init` writes for agents works for a folder that starts with a dash.
- The bundled agent skill explains how to replace a decision and how to import superseded ADRs, so the collection is valid afterwards.

## 0.4.4 - 2026-12-27

Prebuilt Linux binaries now start on older systems.

### Fixed

- Linux binaries need glibc 2.28 instead of 2.39. They now run on Debian 10, Ubuntu 20.04, RHEL 8 and anything newer. ([#33](https://github.com/niklas-heer/vrdx/pull/33))

## 0.4.3 - 2026-12-16

A security update for one dependency.

### Security

- Update `serde_json`, which reads and writes the JSON interface, to a patched release. ([#32](https://github.com/niklas-heer/vrdx/pull/32))

## 0.4.2 - 2026-12-06

A security update for one dependency.

### Security

- Update `rustix`, which handles file operations, to a patched release. ([#30](https://github.com/niklas-heer/vrdx/pull/30))

## 0.4.1 - 2026-12-05

Shared checkouts and editor lock files no longer cause trouble.

### Added

- Install vrdx with Nix: `nix profile add github:niklas-heer/vrdx`. ([#24](https://github.com/niklas-heer/vrdx/pull/24))
- Install vrdx on Arch Linux and Omarchy from a signed package repository. ([#27](https://github.com/niklas-heer/vrdx/pull/27))

### Fixed

- New records use your normal file permissions. Before, only the person who created a record could read it.
- Files that start with a dot, such as Emacs lock files, are ignored. Before, one of them made the whole collection invalid.

## 0.4.0 - 2026-09-21

Coding agents can learn how to use vrdx from the repository itself.

### Added

- `vrdx init` installs an agent skill for Codex, Cursor, Claude Code and other agents. It also adds a short section to `AGENTS.md`. Use `--dry-run` to see the changes first. ([#21](https://github.com/niklas-heer/vrdx/pull/21))
- `vrdx init` points out existing decision folders so an agent can offer to import them.

### Changed

- `vrdx context` ignores common words in your question, so its matches are more relevant.

## 0.3.0 - 2026-09-19

Decisions got quicker to write, and the dashboard opens on the graph.

### Added

- Draft a record in your own editor with `vrdx new "Title" --edit`.
- Create a record from JSON with `vrdx new --from-json`, from a file or standard input.
- `vrdx prompt` prints a prompt you can paste into any AI chat.
- `vrdx fmt` tidies the metadata and leaves your text alone. `--check` only reports.
- The dashboard has light and dark themes.
- Install vrdx with Homebrew: `brew install niklas-heer/tap/vrdx`.

### Changed

- The dashboard opens on the decision graph and shows the full record beside it. ([#19](https://github.com/niklas-heer/vrdx/pull/19))
- New records start from a shorter template.
- `vrdx validate` explains how to repair each problem it finds.

## 0.2.0 - 2026-09-19

The first release of vrdx as a command line tool. Each decision is its own Markdown file.

### Added

- Create, list, search and validate decisions from the command line. ([#17](https://github.com/niklas-heer/vrdx/pull/17))
- Follow a decision through its replacements with `vrdx chain`.
- Browse decisions in the browser with `vrdx dashboard`.
- Give agents relevant records with `vrdx context` and get suggested links with `vrdx suggest`.
- Prebuilt binaries for macOS and Linux, on ARM and Intel or AMD processors.

### Removed

- The earlier terminal editor. Records stored inside a single file are not converted automatically.
