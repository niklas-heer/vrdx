# Contributing to vrdx

This page covers the setup, what the checks exercise and how to work with the
larger fixtures.

## Set up

Install [mise](https://mise.jdx.dev/installing-mise.html) and a C compiler, then run:

```sh
mise trust
mise install
mise run ci-native
```

If bacon fails with a `rustc` version error, your rustup default is too old: run
`rustup update stable` and retry.

| Command | Runs |
| --- | --- |
| `mise run ci-native` | Every check on your machine except the website and dashboard tests, including an installed binary |
| `mise run ci` | The same checks in a Linux container through Dagger |
| `mise run check`, `clippy`, `test`, `test-doc` | One check at a time |
| `mise run test-site`, `test-dashboard` | The website and dashboard, also in a real browser; set up once as in [website/README.md](website/README.md#build-and-test) |
| `mise run build` | The optimized binary in `target/release/vrdx` |
| `mise run bench` | Speed with 1,000 records; reports only |
| `mise run package` | The Cargo package |
| `mise run clean-debug` | Removes debug builds, which take several GB |

`mise run ci` needs a running container engine, such as Docker Desktop, OrbStack or
Colima. Check it with `docker info` first. No Dagger account is needed.

Use [Conventional Commits](https://www.conventionalcommits.org/). Lasting technical
choices belong in `decisions/`, and `openspec/specs/` describes the expected behavior.

## Before you start

Small fixes can go straight to a pull request. For a new command, a change to the
file format or a change to the JSON output, open an issue first so we can agree on
the approach. The maintainers track such changes as proposals in `openspec/`; you
do not need to install anything for that.

Add a line under `Unreleased` in [CHANGELOG.md](CHANGELOG.md) when users will notice
your change. Say what they can do now or what no longer goes wrong.

## Test suites

- `tests/cli.rs`, `tests/ai.rs`, `tests/dashboard.rs` and `tests/init.rs` run the
  installed or freshly built binary in temporary projects and check its JSON.
- `tests/authoring.rs` covers the JSON input contract, editor success and
  recovery, formatting round trips, rejected input and a relocated executable
  with no runtime tools on `PATH`.
- `tests/documentation.rs` checks the README example, the toolchain pins and
  that the checked-in skill files match the copies embedded in the binary.
  After editing `.agents/skills/vrdx/`, run `mise run run -- init` in the
  repository root so the copies come from the checkout, not an older binary.
- `mise run bench` reports warm-filesystem subprocess latency for 1,000 records
  and a 250-record replacement chain. It does not impose a CI time threshold.

`scripts/verify-install.sh` installs the binary outside the checkout and reruns
the subprocess suites against it through `VRDX_TEST_BINARY`.

## Simulation

`tests/simulation.rs` runs a 221-record, 12-topic CLI/HTTP journey and three
replayable seeds with 48 edits each. It checks renames, status and tag changes,
relationships, invalid edits, repairs, retrieval and preservation of source
files, and also runs against installed and extracted release binaries. It
measures modeled workflow behavior, not real adoption or semantic retrieval
quality.

To keep the narrative fixture for browser inspection, run

```sh
VRDX_SIMULATION_KEEP_DIR=/tmp/vrdx-example mise exec -- cargo test --test simulation mixed_project_history
vrdx --dir /tmp/vrdx-example dashboard
```

with a new or empty target directory.

## Packaging locally

Release PR checks build native archives for all four supported targets. To
package a local build:

```sh
mise exec -- cargo build --locked --release --target TARGET
mise run package-release -- TARGET
```

`TARGET` is your host's Rust target from the README table. Packaging extracts
the archive and exercises its binary outside the checkout. A matching `vVERSION`
tag publishes the verified archives and checksums only after the full quality
workflow and all four platform jobs pass; see [Releasing vrdx](docs/releasing.md).

## Agent skill

`.agents/skills/vrdx/SKILL.md` and its `references/onboarding.md` are embedded
with `include_str!` and installed by `vrdx init`. Keep the skill short, keep the
trigger in its `description`, and defer format rules to `vrdx guide`. Changing
the skill is a release: users receive it by upgrading and rerunning `init`.

## Demo recordings

`demo/` holds the showcase sources. They are optional tooling; the CLI, tests
and CI do not depend on them.

- `demo/collection/` is a small fictional decision collection with fixed IDs
  and every relationship type. The tape and the promo both use it, and
  `vrdx --dir demo/collection validate` keeps it honest.
- `demo/vrdx.tape` is a [VHS](https://github.com/charmbracelet/vhs) script.
  `mise run demo` builds the release binary and renders `assets/demo.gif`, the
  recording embedded in the README. It needs `vhs`, `ttyd`, `ffmpeg`, `bat` and
  `jq` on the host, and it runs each command in a scratch copy of the
  collection under `/tmp/orders-api`. Rerender the GIF after changing CLI
  output that the tape shows.
- `demo/promo/` is a [Remotion](https://www.remotion.dev) project for the
  promotional video. `mise run promo` installs its pinned npm dependencies and
  renders `assets/promo.mp4` plus the `assets/promo-poster.png` frame that the
  README links to the video; `npm run preview` in that directory opens the
  Remotion studio. Node.js is a host prerequisite for this project
  only. The dashboard screenshot in `demo/promo/public/` was captured from the
  demo collection; retake it after visible dashboard changes. The rendered video is
  committed so the README and other places can link to it; rerender it only
  when the scenes change, since each render adds a few megabytes of history.
