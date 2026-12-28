<p align="center">
  <a href="https://vrdx.nheer.io/"><img src="assets/header.png" alt="vrdx. Keep the decision. Keep the why. An open book unfolds into a mountain landscape where a green path leads past an abandoned fork." width="100%"></a>
</p>

<p align="center">
  <a href="https://vrdx.nheer.io/#demo">Try the demo</a> ·
  <a href="#install">Install</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="docs/ai-guide.md">AI guide</a> ·
  <a href="docs/format.md">File format</a> ·
  <a href="https://vrdx.nheer.io/changelog">Changelog</a>
</p>

Six months from now, someone will ask why the project uses signed cookies instead of Redis. The code
shows what you chose. The chat where you discussed it is gone.

vrdx keeps each engineering decision as a small Markdown file in your repository: what you chose,
why, and what it costs you. When a decision is replaced, the old one stays and links to the new one.
Your team reads the files in any editor, and coding agents look them up before they change something.

<p align="center">
  <img src="assets/demo.gif" alt="Terminal recording: listing decisions, creating one, following a replacement chain, querying evidence as JSON, creating a record from JSON, validating, installing the agent skill and starting the dashboard" width="900">
</p>

- **Plain files.** The Markdown is the only source. Review it in pull requests like any other file.
- **Connected history.** Every record has a permanent ID, so links survive renamed files and changed titles.
- **One answer for people and agents.** Browse the local dashboard, or query the same records as JSON.
- **Nothing to run.** vrdx is one native binary. It needs no database, account or AI service.

Watch the [50-second video](https://vrdx.nheer.io/#video), or [follow a replacement chain in your browser](https://vrdx.nheer.io/#demo).

## Install

```sh
brew install niklas-heer/tap/vrdx
```

This works on macOS 15 or newer and on Linux with glibc 2.28 or newer, such as Debian 10,
Ubuntu 20.04 or RHEL 8. ARM and Intel/AMD processors are both supported.

<details>
<summary><strong>Arch Linux and Omarchy</strong></summary>

Set up the signed [`[nheer]` package repository](https://github.com/niklas-heer/arch-repo) once.
Its README explains the manual setup and how to verify the key.

```sh
curl -fsSLO https://raw.githubusercontent.com/niklas-heer/arch-repo/main/scripts/install-repo.sh
sudo bash install-repo.sh
```

Then install vrdx (`x86_64` only):

```sh
omarchy pkg add vrdx    # Omarchy
sudo pacman -S vrdx     # Arch Linux
```

</details>

<details>
<summary><strong>Nix</strong></summary>

With flakes on Linux or Apple Silicon macOS, this builds the latest `main` from source:

```sh
nix profile add github:niklas-heer/vrdx
```

</details>

<details>
<summary><strong>Download a binary</strong></summary>

Download the archive for your system and `SHA256SUMS` from the
[latest release](https://github.com/niklas-heer/vrdx/releases/latest).

| System | Archive target |
| --- | --- |
| Linux, Intel/AMD 64-bit | `x86_64-unknown-linux-gnu` |
| Linux, ARM 64-bit | `aarch64-unknown-linux-gnu` |
| macOS, Apple Silicon | `aarch64-apple-darwin` |
| macOS, Intel | `x86_64-apple-darwin` |

Check the download, extract it and put `vrdx` in a directory on your `PATH`, such as `~/.local/bin`:

```sh
sha256sum -c SHA256SUMS --ignore-missing        # Linux
shasum -a 256 -c SHA256SUMS --ignore-missing    # macOS
```

The checksums detect damaged downloads. They are not code signatures.

Each Linux release is tested on Ubuntu 24.04 and started on Debian 12. The build fails if the binary
needs a glibc newer than 2.28. macOS releases are tested on macOS 15.

</details>

<details>
<summary><strong>Build from source</strong></summary>

You need [mise](https://mise.jdx.dev/installing-mise.html) and a C compiler: the Xcode Command Line
Tools on macOS, or `gcc`/`clang` on Linux.

```sh
git clone https://github.com/niklas-heer/vrdx.git
cd vrdx
mise trust
mise install rust
mise exec -- cargo install --locked --path .
```

Put Cargo's binary directory, normally `~/.cargo/bin`, on your `PATH`.

</details>

## Quick start

Run this in the repository where you want to keep decisions:

```sh
vrdx new "Use a local cache" --tag performance --edit
vrdx list
vrdx validate
vrdx dashboard
```

`new --edit` opens a short template in your `$VISUAL` or `$EDITOR` and saves the finished record in
`decisions/`. Editors with arguments work too, such as `EDITOR="code --wait"`. Without `--edit`, the
template is written straight away for you to fill in.

New records start as `proposed`. Change the status to `accepted` when the decision is made, then
commit the file with the code it explains. Aim for under 150 words.

## A decision is an ordinary file

```markdown
+++
schema_version = 1
id = "01ARZ3NDEKTSV4RRFFQ69G5FAV"
title = "Use a local cache"
date = "2026-09-19"
status = "accepted"
tags = ["performance", "data access"]
+++

## Decision

Cache successful reads for one minute.

## Why

Repeated reads are expensive. We considered refreshing on every request.

## Consequences

- Lower latency and fewer upstream requests.
- Reads may be stale for a minute.
```

The file is named after its date, time and title, for example
`decisions/2026-09-19_143052123_use-a-local-cache.md`. Rename it whenever you like: links use the
`id`. The text below the metadata is free-form Markdown.

| Status | Meaning |
| --- | --- |
| `proposed` | Under discussion |
| `accepted` | Applies now |
| `rejected` | Considered but not adopted |
| `deprecated` | No longer applies, kept as history |
| `superseded` | Replaced by another decision |

### Replace a decision

Keep the old record. Edit both files, then run `vrdx validate`:

1. In the old record, set `status = "superseded"`.
2. In the new record, set `status = "accepted"` and add `supersedes = ["FULL_OLD_ID"]`.

`vrdx chain OLD_ID` now leads from the old choice to the current one. Two more links are available:
`depends_on` for a decision that relies on another, and `related_to` for a shared topic. The
[format guide](docs/format.md) has every rule.

## Browse the dashboard

```sh
vrdx dashboard
```

Open **http://127.0.0.1:7878**. The map shows how your decisions connect. Select one to read it
beside its neighbours, follow its replacements, or filter by status, topic and text. The page updates
when files change. It has light and dark themes and works from the keyboard.

The dashboard runs only on your computer and never changes a file. Use `--port` to choose another
port and Ctrl-C to stop it.

## Work with coding agents

```sh
vrdx init
```

Run this once per repository. It teaches agents to look up earlier decisions before a choice with
lasting consequences, and to record the new one after you agree. It installs a skill in
`.agents/skills/vrdx/` for Codex, Cursor and other agents, links it for Claude Code, and adds a short
section to `AGENTS.md`. Preview the changes with `--dry-run`, and run it again after you upgrade vrdx.

An agent then works with commands like these:

```sh
vrdx context "How should we cache reads?" --json
vrdx show ID --json
vrdx new --from-json - --json <<'JSON'
{"title":"Cache for one minute","decision":"Cache successful reads for 60 seconds.","why":"Repeated reads are expensive.","consequences":["Fewer requests.","Reads may be stale for a minute."]}
JSON
```

`context` finds records by the words in the question. It adds the decisions they link to and the
replacements of all these records, so an agent sees what applies today. Links that lead further
are listed without an excerpt of their text. It matches words, not meaning, and it calls no AI service.

For an AI chat without command line access, `vrdx prompt "Cache for one minute"` prints a prompt to
paste. The [AI guide](docs/ai-guide.md) covers the whole workflow.

## Commands

| Command | What it does |
| --- | --- |
| `new "Title" [--edit]` | Create a record, optionally in your editor |
| `new --from-json PATH` | Create a record from JSON; `-` reads standard input |
| `list` | List records by date; filter with `--status` and `--tag` |
| `search QUERY` | Search titles, text, tags, status and IDs |
| `show ID` | Read one record and its links |
| `relations ID` | List what a record links to and what links to it |
| `chain ID` | Follow replacements to the current decision |
| `suggest ID` | Find records that may be worth linking |
| `context [QUESTION]` | Collect relevant records for an agent |
| `validate` | Check every file and link, with repair hints |
| `fmt [--check]` | Tidy the metadata; your text stays untouched |
| `rebuild` | Export all records and links as JSON |
| `dashboard` | Browse the records in your browser |
| `init` | Set up coding agents in this repository |
| `completions bash\|zsh\|fish` | Print a completion script for your shell |
| `prompt "Title"` | Print a prompt for an AI chat |
| `guide` | Explain the format and writing conventions |

Every command accepts `--dir PATH` for a folder other than `decisions/`. For scripts, add `--json`;
only `new --edit` does not support it.
An ID can be shortened as long as it stays unique. JSON fields, error codes and exit codes are
documented in the [format guide](docs/format.md#machine-readable-output).

## Scope

vrdx manages one flat folder of records at a time. It leaves Git to you, and it changes existing
records only when you run `fmt`. There is no semantic search and no editing in the dashboard. See the
[limits](docs/format.md#portability-and-boundaries) before you build on it.

## Contribute

[Contributing](CONTRIBUTING.md) explains the setup, tests and conventions. The project records its own
choices in [`decisions/`](decisions/). To report a security problem, see [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE). Your decision records remain yours.
