# vrdx.nheer.io

Visitors can [follow the session decisions](https://vrdx.nheer.io/#demo) from Redis to the current policy and read the original Markdown. The [changelog](https://vrdx.nheer.io/changelog) lists each release and links to its downloads. Cloudflare serves both pages as static files.

## Build and test

You need Node.js 22 or newer. No Python is required. `mise run site` builds the site in `dist/website`. It checks the package version in `Cargo.toml`, compiles the examples in `website/decisions/` and renders both pages with `website/layout.html`.

Install Playwright and axe-core once into `website/node_modules/`. Then run the full suite. It builds `vrdx` first, so it also needs Rust, which `mise install` provides.

```sh
npm ci --prefix website
website/node_modules/.bin/playwright install chromium webkit
mise run test-site
```

- `unit.test.mjs` checks that `website/decisions/` passes `vrdx validate` and `vrdx fmt --check`. It compares the decision graph, replacement chain and agent example with real CLI output. It tests graph filters, release parsing, the Worker and config generator.
- `browser.test.cjs` serves the built files to Chromium under the live content security policy. It checks keyboard, mouse and touch controls, ten viewport widths, video, install commands, links and privacy counters. It runs axe-core in both themes. When WebKit is installed, the touch suite runs there too. Pass `--shots DIR` to save both pages at 390, 768, 1280 and 1920 pixels in light and dark mode.

To preview locally without Cloudflare, serve `dist/website` with a static HTTP server.

```sh
npx --yes serve dist/website
```

## Release notes

Edit only the root `CHANGELOG.md` for release content. The build writes `changelog.html`, which Cloudflare serves at `/changelog`. Each version has a permanent link such as `/changelog#v0.4.4`.

Put the newest release first. Use a heading like `## 0.4.4 - 2026-12-27`, a short summary and one or more groups. Start a group with `### Added`, `### Changed`, `### Fixed`, `### Security` or `### Removed`. Start each change with `- ` and indent continuation lines by two spaces. Keep the list flat. Summaries and changes can include emphasis, inline code and HTTPS links.

You can keep pending changes under `## Unreleased` above the latest version. The site hides that heading when the section is empty. The build stops on malformed release notes or if the newest release differs from `Cargo.toml`.

## Sample decisions

`website/decisions/` contains seven public sample decisions for an orders API. They cover all five vrdx lifecycle statuses (`accepted`, `proposed`, `rejected`, `deprecated`, `superseded`) and all three relationship types (`supersedes`, `depends_on`, `related_to`). They also form a three-step replacement chain from Redis sessions to signed cookies to short-lived tokens with revocable refresh sessions.

Verify changes to the samples with both commands.

```sh
vrdx validate --dir website/decisions
vrdx fmt --check --dir website/decisions
```

## Daily totals

The home page can report seven actions, each at most once per page load. The changelog only reports `view` and `github`.

| Action | Counted when |
| --- | --- |
| `view` | the page is visible |
| `explore` | another decision is selected on the illustration or map, or a status, topic or search filter is used |
| `follow` | someone follows a replacement link or steps back |
| `source` | the raw `Source .md` view is opened |
| `install` | an install command is copied, or a release download link is clicked |
| `github` | someone follows a repository, docs, license or changelog GitHub link |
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

To check deployment locally, use Wrangler’s dry run.

```sh
mise run site
COUNTER_SERVICE=example-counters node website/config.mjs
npx --yes wrangler@4.171.0 deploy --dry-run --config website/.wrangler/production.json
```

To roll back a deployment, open the `vrdx` Worker in Cloudflare, pick the previous good version under **Deployments**, and roll back.

## Assets

The build copies `assets/logo.svg`, `assets/promo.mp4` and the shared font license from `assets/header/OFL.txt`. Run `node assets/header/render.mjs` to regenerate the shared header and social image.

The home page serves smaller WebP copies of the illustration and poster. To refresh them with ImageMagick 7, run these commands from the repository root.

```sh
magick assets/header/atlas.webp -alpha on -fuzz 9% -fill none -draw 'alpha 0,0 floodfill' -quality 83 website/public/atlas.webp
magick assets/promo-poster.png -resize '1440x>' -quality 86 website/public/promo-poster.webp
```

The site uses the normal width of Bricolage Grotesque and one weight of Fraunces. Both keep optical sizing. To refresh the Latin font subsets from the originals, use FontTools via `uvx`. Only this optional step needs FontTools.

```sh
tmp=$(mktemp -d)
for font in bricolage-grotesque fraunces; do
  axis=wdth=100
  if [ "$font" = fraunces ]; then axis=wght=490; fi
  uvx --from 'fonttools[woff]' fonttools varLib.instancer "assets/header/$font.woff2" "$axis" -o "$tmp/$font.woff2"
  uvx --from 'fonttools[woff]' pyftsubset "$tmp/$font.woff2" --flavor=woff2 \
    --unicodes='U+0000-00FF,U+0300-036F,U+2000-206F,U+20AC,U+2190-2199,U+21BA,U+2212' \
    --output-file="website/public/$font.woff2"
done
rm "$tmp/bricolage-grotesque.woff2" "$tmp/fraunces.woff2"
rmdir "$tmp"
```
