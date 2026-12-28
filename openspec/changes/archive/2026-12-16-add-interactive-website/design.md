## Context
vrdx is a local Rust CLI with a bundled read-only dashboard (`web/`). Its public website at `https://vrdx.nheer.io/` sits alongside sibling Niklas Heer project sites (`tdx.nheer.io`, `focal.nheer.io`) and shares the same Cloudflare static assets Worker model and strict privacy contract.

## Goals / Non-Goals
- Goals:
  - Present a distinctive, responsive, accessible static site whose interactive `#demo` draws directly from vrdx's real dashboard palette, typography, dot-grid map, status indicators, and relationship rendering.
  - Back the demo with authentic, public sample decision files in `website/decisions/` that pass `vrdx validate` and `vrdx fmt --check`, and include a multi-step replacement chain plus all five lifecycle statuses and all three relationship types.
  - Build `dist/website` with pure Node.js 22+ (`website/build.mjs`), reusing `assets/logo.svg`, `assets/promo.mp4`, and `assets/promo-poster.png` without duplicating binaries in Git.
  - Enforce the Cloudflare Worker static asset and privacy contract (`vrdx`, `VrdxMetrics`, namespace `16122053`, 120/60 rate limit, empty same-origin POSTs, DNT/GPC/automation respect, once-per-action counting, ignored `website/.wrangler/production.json`).
  - Provide automated unit, Worker, parity, and Playwright + axe-core browser tests covering desktop, phone, keyboard, light/dark schemes, privacy, and `--live`.
- Non-Goals:
  - Modifying the vrdx CLI, embedded `web/` dashboard, Rust dependencies, or `Cargo.toml` package contents.
  - Introducing Python build dependencies, external CDNs, cookies, visitor IDs, or remote analytics services.
  - Deploying to Cloudflare or modifying shared counter services from this branch.

## Decisions
- Decision: Keep a dedicated 7-record sample collection in `website/decisions/` instead of altering `demo/collection/`.
  - Rationale: `demo/vrdx.tape` expects the 5 files in `demo/collection/` unchanged. A dedicated `website/decisions/` collection can cover a 3-step replacement chain (`Store sessions in Redis` -> `Sign sessions into cookies` -> `Split short-lived tokens and revocable sessions`), all five statuses (`accepted`, `proposed`, `rejected`, `deprecated`, `superseded`), and all three relationship types (`supersedes`, `depends_on`, `related_to`), while remaining verified by `vrdx validate`, `vrdx fmt --check`, `vrdx rebuild --json`, and `vrdx chain`.
- Decision: Derive the browser graph data from `website/decisions/*.md` inside `website/build.mjs` and verify exact parity against `vrdx rebuild --json` and `vrdx chain` in `website/unit.test.mjs`.
  - Rationale: Building the static website stays fast and self-contained on Node.js 22+ without requiring a Rust compilation step, while automated tests prove the generated graph matches the real CLI output.
- Decision: Serve `assets/promo.mp4` and `assets/promo-poster.png` directly from the same origin (`default-src 'self'`) at `#video`.
  - Rationale: Keeps the page free of third-party hosts, cookies, and CSP exceptions while showcasing the existing 50-second promo video.

## Risks / Trade-offs
- Contrast tuning vs. exact dashboard colors: Some secondary muted shades in the local dashboard are soft on warm paper. Slightly deepening muted text in light mode and brightening it in dark mode preserves the exact sage-paper and deep-forest identity while guaranteeing zero WCAG AA / axe-core contrast violations.
- Mobile graph readability: A 2D canvas with 7 cards can feel cramped on a 320px to 390px phone screen. Switching the graph to a clean vertical flow on narrow screens while preserving interactive selection, chain stepping, filters, and source inspection ensures zero horizontal overflow and comfortable touch targets.
