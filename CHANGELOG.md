# Changelog

What changed in each vrdx release, written for people who use it. Versions follow
[Semantic Versioning](https://semver.org). Every version links to its downloads on GitHub.

## Unreleased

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
