# vrdx.nheer.io

The website is a standalone static page with an [interactive decision map](https://vrdx.nheer.io/#demo) that runs in the browser. Visitors explore a verified sample collection, follow a replacement chain from an old choice to its current reason, inspect the raw Markdown files, and filter the list. A Cloudflare Worker named `vrdx` serves the page.

## Build and test

You need Node.js 22 or newer. No Python is required. `mise run site` builds the site in `dist/website`. It reads the package version from `Cargo.toml`, compiles the sample decisions from `website/decisions/`, and copies `assets/logo.svg`, `assets/promo.mp4`, and `assets/promo-poster.png`. Git keeps only one copy of each asset.

The browser checks need Playwright and axe-core. Install them once into `website/node_modules/` (ignored by Git), then run the full suite:

```sh
npm install --prefix website --no-save --package-lock=false playwright@1.63.0 axe-core@4.10.3
website/node_modules/.bin/playwright install chromium webkit
mise run test-site
```

- `unit.test.mjs` checks that `website/decisions/` passes `vrdx validate` and `vrdx fmt --check`. It also verifies exact parity with `vrdx rebuild --json` and `vrdx chain`, tests graph filters, and checks the Worker and config generator.
- `browser.test.cjs` serves the built files to Chromium under the live content security policy. It tests desktop keyboard and mouse flows, phone touch layout, ten viewport widths, the video, light and dark accessibility with axe-core, install copy buttons, links, and privacy counters. When WebKit is installed, the touch suite runs there too. Add `--shots DIR` to save screenshots.

To preview locally without Cloudflare, serve `dist/website` with a static HTTP server:

```sh
npx --yes serve dist/website
```

## Sample decisions

`website/decisions/` contains seven public sample decisions for an orders API. They cover all five vrdx lifecycle statuses (`accepted`, `proposed`, `rejected`, `deprecated`, `superseded`) and all three relationship types (`supersedes`, `depends_on`, `related_to`). They also form a three-step replacement chain from Redis sessions to signed cookies to short-lived tokens with revocable refresh sessions.

Verify any change to the sample decisions with `vrdx`:

```sh
vrdx validate --dir website/decisions
vrdx fmt --check --dir website/decisions
```

## Daily totals

The page can report seven fixed actions, each at most once per page load:

| Action | Counted when |
| --- | --- |
| `view` | the page is visible |
| `explore` | another decision is selected on the map, or a status, topic or search filter is used |
| `follow` | a replacement chain link or chain step is followed |
| `source` | the raw `Source .md` view is opened |
| `install` | an install command is copied, or a release download link is clicked |
| `github` | a GitHub repository, docs, or license link is clicked |
| `video` | the self-hosted promo video is played |

Each request is an empty same-origin `POST` to `/_events/<action>` with `X-Site-Event: 1`, `credentials: "omit"`, and `referrerPolicy: "no-referrer"`. Decisions, filters, cookies, and visitor IDs are never sent. The page sends nothing for automated browsers, local previews, Do Not Track, or Global Privacy Control.

Only `/_events/*` runs the Worker. It validates each request again and enforces the rate limit (120 requests per 60 seconds in namespace `16122053`). It then forwards the action name through a private service binding to the `VrdxMetrics` entrypoint. The page works the same when counting fails.

## Deploy

1. Deploy the private counter Worker with its `VrdxMetrics` entrypoint first. Its `record(action)` method takes one of the seven action names and returns `true` when counted.
2. Check that the GitHub release for the version in `Cargo.toml` exists, because the install section links to it.
3. Run `mise run test-site`.
4. Sign in to Cloudflare with Wrangler and set `COUNTER_SERVICE` to the private counter Worker's name.
5. Run `mise run deploy-site`. It builds `dist/website`, writes the ignored config to `website/.wrangler/production.json`, and deploys with Wrangler 4.171.0 to `vrdx.nheer.io` (`workers_dev` and `preview_urls` stay disabled).
6. Verify the live site with `node website/browser.test.cjs --live`. It sends no counts.

To dry-run deployment locally without publishing:

```sh
mise run site
COUNTER_SERVICE=example-counters node website/config.mjs
npx --yes wrangler@4.171.0 deploy --dry-run --config website/.wrangler/production.json
```

To roll back a deployment, open the `vrdx` Worker in Cloudflare, pick the previous good version under **Deployments**, and roll back.

## Assets

`assets/logo.svg`, `assets/promo.mp4`, and `assets/promo-poster.png` are copied at build time so Git keeps a single copy. `website/public/social.png` is a 1200 x 630 preview card taken from the built site. Regenerate it when the hero or demo layout changes.
