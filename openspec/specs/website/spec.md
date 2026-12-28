# website Specification

## Purpose
Let visitors follow a decision through its replacements and inspect the underlying Markdown before installing vrdx.

## Requirements
### Requirement: Standalone Interactive Website
The repository SHALL include a standalone static website in `website/` built into `dist/website` with Node.js, without modifying the Rust CLI or adding Python dependencies.

#### Scenario: Build static site from repository sources
- **WHEN** `mise run site` is executed
- **THEN** `website/build.mjs` builds `dist/website` using the package version from `Cargo.toml`, release notes from `CHANGELOG.md`, the sample decisions from `website/decisions/`, and the shared logo and promo media from `assets/`

#### Scenario: README links to the website demo
- **WHEN** a reader views `README.md`
- **THEN** the README provides a working link to `https://vrdx.nheer.io/#demo`

### Requirement: Static Changelog
The website SHALL publish a readable release history at `/changelog`. The build SHALL use the root `CHANGELOG.md` as its only source of release content and render escaped HTML without a Markdown dependency.

#### Scenario: Browse releases
- **WHEN** a visitor opens the changelog with or without JavaScript
- **THEN** a version index links to each release, and each entry shows a version, date, summary, grouped changes, a permalink such as `/changelog#v0.4.4` and a GitHub release link
- **AND** the latest release and releases with additions stand out from routine dependency patches
- **AND** the home page links to the changelog and its latest release

#### Scenario: Pending changes
- **WHEN** the changelog contains an Unreleased section
- **THEN** the site shows it above released versions only when it contains changes and keeps the latest release link on the newest published version

#### Scenario: Inconsistent release notes
- **WHEN** the build cannot parse the release notes or the newest released version differs from `Cargo.toml`
- **THEN** the build fails and identifies the error in `CHANGELOG.md`

#### Scenario: Discover both pages
- **WHEN** a crawler visits the home page or changelog
- **THEN** each page has a canonical URL, Open Graph metadata and a same-origin social image
- **AND** `robots.txt` points to a sitemap that lists both pages

### Requirement: Interactive Decision Graph Demo
The website SHALL provide an interactive demo at `#demo` backed by authentic, public sample decisions verified by `vrdx validate` and `vrdx fmt --check`, with a connected map and a reading pane.

#### Scenario: Follow a replacement chain to the current reason
- **WHEN** a visitor selects a superseded decision in `#demo` and follows its replacement links
- **THEN** the interface steps through the replacement chain to the current accepted decision and shows the reasoning and relationships at each step

#### Scenario: Start from the illustrated route
- **WHEN** a visitor follows a stop on the home page illustration
- **THEN** the demo opens the corresponding session record
- **AND** the three session records remain readable without JavaScript

#### Scenario: Inspect actual source Markdown
- **WHEN** a visitor switches to the source view for the selected decision
- **THEN** the interface displays the exact raw Markdown file from disk, including its `+++` TOML metadata block, ULID, and Markdown body

#### Scenario: Filter and search decisions
- **WHEN** a visitor filters by lifecycle status, topic tags, or search text
- **THEN** matching decisions update in the map, active filters can be cleared, and connected decisions outside active filters remain identifiable as context

#### Scenario: Keyboard and phone usability
- **WHEN** a visitor uses `#demo` with keyboard controls on desktop or touch controls on a phone viewport
- **THEN** every primary action is reachable without horizontal page overflow or console errors

### Requirement: Self-Hosted Video, Documentation, and Installation
The website SHALL present the built-in promo video at `#video`, installation options at `#install`, documentation links, GitHub links, and a link to more projects at `https://nheer.io/?v=1`.

#### Scenario: Query decisions from a coding agent
- **WHEN** a visitor reads the agent example
- **THEN** the page shows `vrdx init`, a `vrdx context` query with JSON output and the current session policy from the sample records
- **AND** the command and output wrap without clipping on phones

#### Scenario: Self-hosted promo video with poster
- **WHEN** a visitor navigates to `#video`
- **THEN** the page displays a same-origin `<video>` element playing `/promo.mp4` with `/promo-poster.webp` as its poster and standard playback controls

#### Scenario: Copyable install commands and project links
- **WHEN** a visitor visits `#install` and the page navigation and footer
- **THEN** the page provides copyable commands for Homebrew, Arch Linux, Omarchy, Nix, release archives and source builds, release links for the current version, documentation links (`docs/format.md` and `docs/ai-guide.md`), repository links, and `https://nheer.io/?v=1`

### Requirement: Cloudflare Static Worker and Privacy-Preserving Counters
The website SHALL ship Cloudflare static Worker configuration for Worker `vrdx` on custom domain `vrdx.nheer.io` with strict security headers, a custom 404 page, ignored private counter service configuration, and privacy-preserving counting for exactly seven fixed actions.

#### Scenario: Worker deployment configuration and security defaults
- **WHEN** `website/wrangler.jsonc`, `website/config.mjs`, and `website/public/_headers` are inspected
- **THEN** `workers_dev` and `preview_urls` are `false`, custom domain `vrdx.nheer.io` is configured, `not_found_handling` is `404-page`, rate limit `EVENT_LIMIT` uses namespace `16122053` with 120 requests per 60 seconds, `COUNTER_SERVICE` generates an ignored `website/.wrangler/production.json` targeting entrypoint `VrdxMetrics`, and responses declare strict CSP, `Referrer-Policy: no-referrer`, `Permissions-Policy`, `X-Content-Type-Options: nosniff`, and CSP `frame-ancestors 'self' https://nheer.io`

#### Scenario: Privacy contract enforced by browser and Worker
- **WHEN** a visitor interacts with the page on `https://vrdx.nheer.io`
- **THEN** the browser sends at most one empty same-origin `POST` per page load to `/_events/<action>` for `view`, `explore`, `follow`, `source`, `install`, `github`, and `video` with `X-Site-Event: 1`, no cookies, and no referrer, sends nothing when DNT, GPC, automation, or another origin is active, and the Worker rejects unknown actions, non-POST methods, query strings, cross-origin requests, non-empty bodies, DNT, GPC, and bots

#### Scenario: Short privacy disclosure
- **WHEN** a visitor reads the page footer
- **THEN** a concise disclosure explains the seven daily totals, states that there are no cookies or visitor IDs, and notes that Do Not Track and Global Privacy Control turn counting off

### Requirement: Automated Website Verification
The website SHALL include automated unit, Worker, and browser tests covering desktop, phone, accessibility, privacy, and an optional `--live` check that sends no counts.

#### Scenario: Run local verification suite
- **WHEN** `mise run test-site` is executed
- **THEN** `website/unit.test.mjs` verifies sample decision parity with `vrdx`, graph behavior, release parsing and version checks, Worker rules, and private config generation, and `website/browser.test.cjs` verifies both pages, reading without JavaScript, desktop, keyboard, mobile layout, light and dark accessibility, video, install copy, links, and privacy counters without sending live counts
