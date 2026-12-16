## 1. Sample Decisions and Build Pipeline
- [x] 1.1 Create authentic, public sample decision records in `website/decisions/` covering a 3-step replacement chain, all five statuses, and all three relationship types, and verify them with `vrdx validate` and `vrdx fmt --check`.
- [x] 1.2 Implement `website/build.mjs` (Node.js 22+) to read `Cargo.toml` version, parse `website/decisions/*.md`, bundle raw Markdown and derived graph data, and copy static assets including `assets/logo.svg`, `assets/promo.mp4`, and `assets/promo-poster.png` into `dist/website`.

## 2. Interactive Website
- [x] 2.1 Implement `website/public/index.html`, `website/public/style.css`, `website/public/graph.js`, and `website/public/app.js` drawing from vrdx's real dashboard aesthetic in light and dark modes.
- [x] 2.2 Implement interactive graph exploration at `#demo`, replacement-chain traversal from old choices to current reasons, verbatim source Markdown inspection, status/topic/search filters, keyboard navigation, and phone-friendly responsive layout.
- [x] 2.3 Add self-hosted promo video at `#video` with poster, CLI/AI workflow and docs links, copyable install commands at `#install`, footer with More projects (`https://nheer.io/?v=1`), GitHub, docs, imprint, and concise privacy disclosure, plus `website/public/404.html` and social card image.

## 3. Cloudflare Worker and Privacy Contract
- [x] 3.1 Implement `website/wrangler.jsonc`, `website/worker.mjs`, `website/config.mjs`, and `website/public/_headers` matching the `vrdx` Worker, `VrdxMetrics` entrypoint, `16122053` 120/60 rate limit, custom domain `vrdx.nheer.io`, disabled `workers_dev` and `preview_urls`, 404 handling, and 7 fixed privacy-preserving actions (`view`, `explore`, `follow`, `source`, `install`, `github`, `video`).

## 4. Documentation, Tasks, and Verification
- [x] 4.1 Add `website/README.md`, update `mise.toml` (`site`, `test-site`, `deploy-site`), `.gitignore`, and link to `https://vrdx.nheer.io/#demo` from `README.md`.
- [x] 4.2 Add `website/unit.test.mjs` (vrdx CLI parity, graph/filter logic, Worker contract, private config generation) and `website/browser.test.cjs` (desktop, keyboard, phone/touch, multi-width layout, video, light/dark axe-core accessibility, privacy counters, and `--live` mode).
- [x] 4.3 Run `mise run test-site`, Wrangler `--dry-run` with a dummy `COUNTER_SERVICE`, `vrdx validate`/`fmt --check` on `website/decisions/`, `mise run check`, and `git diff --check`.
