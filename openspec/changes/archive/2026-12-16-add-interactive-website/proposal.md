# Add interactive public website for vrdx

## Why
People evaluating vrdx should be able to explore a real decision graph, follow a replacement chain from an old choice to its current reason, and inspect the actual Markdown files in their browser before installing the CLI. Niklas approved a standalone public project website at `https://vrdx.nheer.io/` with no CLI changes.

## What Changes
- Add a standalone static website in `website/` built into `dist/website` with Node.js (no Python dependency) and no changes to the Rust CLI or embedded `web/` dashboard.
- Provide an interactive decision-graph demo at `https://vrdx.nheer.io/#demo` drawn from vrdx's real dashboard palette, layout language, status indicators, and relationship types, backed by an authentic sample decision collection verified with `vrdx`.
- Let visitors explore the decision graph, follow a multi-step replacement chain from a superseded choice to the current accepted decision, inspect the verbatim source Markdown file (`+++` TOML metadata and body), and filter by status, topic tags, and search text using mouse, touch, or keyboard.
- Serve the existing `assets/promo.mp4` and `assets/promo-poster.png` as a self-hosted video at `#video`, alongside install commands, CLI/AI documentation links, GitHub links, and a link to more projects at `https://nheer.io/?v=1`.
- Add Cloudflare static Worker configuration (`website/wrangler.jsonc`, `website/worker.mjs`, `website/config.mjs`, `website/public/_headers`, `website/public/404.html`) for the `vrdx` Worker on custom domain `vrdx.nheer.io`, with `workers_dev: false`, `preview_urls: false`, rate limiting (120 requests per 60 seconds, namespace `16122053`), ignored private deployment configuration via `COUNTER_SERVICE` binding to entrypoint `VrdxMetrics`, and privacy-preserving counting for exactly `view`, `explore`, `follow`, `source`, `install`, `github`, and `video`.
- Add `website/README.md`, `mise.toml` tasks (`site`, `test-site`, `deploy-site`), `.gitignore` entries for `/website/node_modules/` and `/website/.wrangler/`, a link to the website from `README.md`, and automated unit, Worker, and browser tests (desktop, mobile, accessibility, privacy, and optional `--live` mode that sends no counts).

## Impact
- Affected specs: `website` (new capability)
- Affected code: `website/`, `mise.toml`, `.gitignore`, `README.md`
- Non-goals: No changes to `src/`, `web/`, `Cargo.toml`, `decisions/`, or Rust CI gates; no cookies, referrers, or private data; no external video host or third-party scripts.
