import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { loadCollection } from "./build.mjs";
import { parseChangelog, renderChangelog } from "./changelog.mjs";
import {
  allTags,
  filterDecisions,
  fullLineage,
  nextReplacement,
  previousReplaced,
  relationshipsFor,
  replacementChainFrom,
  STATUSES,
} from "./public/graph.js";
import worker from "./worker.mjs";

const rootDir = fileURLToPath(new URL("..", import.meta.url));
const decisionsDir = fileURLToPath(new URL("./decisions", import.meta.url));

function findVrdxBinary() {
  for (const candidate of [
    `${rootDir}target/release/vrdx`,
    `${rootDir}target/debug/vrdx`,
    "vrdx",
  ]) {
    if (candidate !== "vrdx" && !existsSync(candidate)) continue;
    const probe = spawnSync(candidate, ["--version"], { encoding: "utf8" });
    if (probe.status === 0) return candidate;
  }
  return null;
}

test("sample decisions cover all statuses, relations, and a 3-step replacement chain", () => {
  const collection = loadCollection(decisionsDir);
  const records = Object.values(collection.decisions);
  assert.equal(records.length, 7);

  for (const status of STATUSES) {
    assert.ok(
      records.some((record) => record.status === status),
      `Expected sample collection to include status ${status}`,
    );
  }
  for (const relation of ["supersedes", "depends_on", "related_to"]) {
    assert.ok(
      collection.edges.some((edge) => edge.relation === relation),
      `Expected sample collection to include relation ${relation}`,
    );
  }

  const chain = replacementChainFrom(collection, "01JNGADM503XR7Q2WKH9TB5FMV");
  assert.deepEqual(
    chain.map((item) => [item.title, item.status]),
    [
      ["Store sessions in Redis", "superseded"],
      ["Sign sessions into cookies", "superseded"],
      ["Split short-lived tokens and revocable sessions", "accepted"],
    ],
  );
  assert.deepEqual(
    fullLineage(collection, "01K9W4B8T0Q7ZH4NDM8XK2TR6V").map((item) => item.id),
    chain.map((item) => item.id),
  );
  assert.equal(nextReplacement(collection, "01JNGADM503XR7Q2WKH9TB5FMV")?.id, "01K9W4B8T0Q7ZH4NDM8XK2TR6V");
  assert.equal(previousReplaced(collection, "01KP8N2M407VWC6RBY9FJ3K8XD")?.id, "01K9W4B8T0Q7ZH4NDM8XK2TR6V");
  assert.equal(nextReplacement(collection, "01KP8N2M407VWC6RBY9FJ3K8XD"), null);
});

test("filters and inverse relationships match vrdx semantics", () => {
  const collection = loadCollection(decisionsDir);
  assert.equal(filterDecisions(collection, { status: "rejected" }).length, 1);
  assert.equal(filterDecisions(collection, { tags: new Set(["sessions"]) }).length, 3);
  assert.equal(filterDecisions(collection, { tags: new Set(["sessions", "security"]) }).length, 2);
  assert.equal(filterDecisions(collection, { query: "opentelemetry" }).length, 1);
  assert.equal(filterDecisions(collection, { query: "01JNGADM503" }).length, 1);
  assert.ok(allTags(collection).length >= 8);

  const postgresLinks = relationshipsFor(collection, "01JY1NHEY08PZC4TQN6HWJ2RKY");
  assert.deepEqual(
    postgresLinks.map((item) => item.kind),
    ["required by", "required by", "related to", "related to"],
  );
});

test("sample decisions validate, format cleanly, and match real vrdx CLI output", () => {
  const vrdx = findVrdxBinary();
  assert.ok(vrdx, "Expected a vrdx binary (target/release/vrdx, target/debug/vrdx, or PATH)");

  const validate = JSON.parse(
    execFileSync(vrdx, ["validate", "--dir", decisionsDir, "--json"], { encoding: "utf8" }),
  );
  assert.equal(validate.ok, true);
  assert.equal(validate.data.valid, true);
  assert.deepEqual(validate.data.findings, []);

  const fmtProbe = spawnSync(vrdx, ["fmt", "--check", "--dir", decisionsDir], { encoding: "utf8" });
  assert.equal(fmtProbe.status, 0, fmtProbe.stderr || fmtProbe.stdout);

  const rebuilt = JSON.parse(
    execFileSync(vrdx, ["rebuild", "--dir", decisionsDir, "--json"], { encoding: "utf8" }),
  );
  assert.equal(rebuilt.ok, true);
  const parsed = loadCollection(decisionsDir);
  assert.deepEqual(parsed.edges, rebuilt.data.graph.edges);
  assert.deepEqual(
    Object.keys(parsed.decisions).sort(),
    Object.keys(rebuilt.data.graph.decisions).sort(),
  );
  for (const [id, expected] of Object.entries(rebuilt.data.graph.decisions)) {
    const actual = parsed.decisions[id];
    assert.equal(actual.title, expected.title);
    assert.equal(actual.date, expected.date);
    assert.equal(actual.status, expected.status);
    assert.equal(actual.file, expected.file);
    assert.deepEqual(actual.tags, expected.tags);
  }

  const cliChain = JSON.parse(
    execFileSync(vrdx, ["chain", "01JNGADM503XR7Q2WKH9TB5FMV", "--dir", decisionsDir, "--json"], {
      encoding: "utf8",
    }),
  );
  assert.equal(cliChain.ok, true);
  assert.deepEqual(
    replacementChainFrom(parsed, "01JNGADM503XR7Q2WKH9TB5FMV").map((item) => item.id),
    cliChain.data.chain.map((item) => item.id),
  );
});

test("only fixed, empty, same-origin POSTs reach the private counters", async () => {
  const origin = "https://vrdx.nheer.io";
  const calls = [];
  const env = {
    COUNTERS: { record: async (action) => calls.push(action) > 0 },
    EVENT_LIMIT: { limit: async () => ({ success: true }) },
  };
  const send = async (action, headers = {}, options = {}) =>
    (
      await worker.fetch(
        new Request(origin + "/_events/" + action, {
          method: "POST",
          headers: {
            Origin: origin,
            "Sec-Fetch-Site": "same-origin",
            "X-Site-Event": "1",
            ...headers,
          },
          ...options,
        }),
        env,
      )
    ).status;

  for (const headers of [
    { DNT: "1" },
    { "Sec-GPC": "1" },
    { Origin: "https://example.org" },
    { "Sec-Fetch-Site": "same-site" },
    { "User-Agent": "HeadlessChrome" },
    { "User-Agent": "Googlebot/2.1" },
    { "X-Site-Event": "0" },
  ]) {
    assert.equal(await send("view", headers), 204);
  }
  assert.equal(await send("explore", {}, { body: "private text" }), 204);
  assert.equal(await send("view", { "Content-Length": "1" }), 204);
  for (const headers of [{}, { "Content-Length": "0" }]) {
    let cancelled = false;
    const body = new ReadableStream({
      start(controller) { controller.enqueue(new Uint8Array([1])); },
      cancel() { cancelled = true; },
    });
    assert.equal(await send("view", headers, { body, duplex: "half" }), 204);
    assert.equal(cancelled, true);
  }
  assert.equal(await send("view?record=redis"), 404);
  for (const action of ["other", "explore/1", "", "constructor", "toggle"]) {
    assert.equal(await send(action), 404);
  }
  assert.equal(await send("view", {}, { method: "GET" }), 405);
  assert.deepEqual(calls, []);

  for (const chunks of [[], [new Uint8Array(0)]]) {
    const body = new ReadableStream({
      start(controller) {
        for (const chunk of chunks) controller.enqueue(chunk);
        controller.close();
      },
    });
    assert.equal(await send("view", {}, { body, duplex: "half" }), 204);
    assert.deepEqual(calls.splice(0), ["view"]);
  }

  const actions = ["view", "explore", "follow", "source", "install", "github", "video"];
  for (const action of actions) assert.equal(await send(action), 204);
  assert.deepEqual(calls, actions);

  env.EVENT_LIMIT.limit = async () => ({ success: false });
  assert.equal(await send("view"), 204);
  assert.deepEqual(calls, actions);

  env.EVENT_LIMIT.limit = async () => {
    throw Error("unavailable");
  };
  assert.equal(await send("view"), 503);
});

test("the production configuration needs a Worker name and keeps it out of Git", (t) => {
  const directory = mkdtempSync(rootDir + "website/.config-test-");
  t.after(() => rmSync(directory, { recursive: true, force: true }));
  const file = directory + "/production.json";
  const configure = (name) =>
    spawnSync(process.execPath, [new URL("config.mjs", import.meta.url).pathname, file], {
      env: { ...process.env, COUNTER_SERVICE: name },
    }).status;
  assert.notEqual(configure(""), 0);
  assert.notEqual(configure("https://example.org"), 0);
  assert.notEqual(configure("Bad_Name"), 0);
  assert.equal(configure("example-counters"), 0);

  const config = JSON.parse(readFileSync(file, "utf8"));

  assert.equal(config.name, "vrdx");
  assert.deepEqual(config.services, [
    { binding: "COUNTERS", service: "example-counters", entrypoint: "VrdxMetrics" },
  ]);
  assert.equal(config.main, "../worker.mjs");
  assert.equal(config.assets.directory, "../../dist/website");
  assert.equal(config.assets.not_found_handling, "404-page");
  assert.deepEqual(config.assets.run_worker_first, ["/_events/*"]);
  assert.equal(config.ratelimits[0].namespace_id, "16122053");
  assert.deepEqual(config.ratelimits[0].simple, { limit: 120, period: 60 });
  assert.equal(config.workers_dev, false);
  assert.equal(config.preview_urls, false);
  assert.deepEqual(config.routes, [{ pattern: "vrdx.nheer.io", custom_domain: true }]);
});

const sampleRelease = `# Changelog

## Unreleased

## 0.4.10 - 2026-12-27

The <new> "CLI" now works on Linux & macOS.

### Added

- Try \`vrdx <cmd>\` in your shell.
  See [#4](https://github.com/niklas-heer/vrdx/pull/4).
- [unsafe](javascript:alert) <img src=x onerror=alert()>.

### Removed

- An old command.
`;

test("changelog handles code, wrapped bullets, links and untrusted text", () => {
  const releases = parseChangelog(sampleRelease.replaceAll("\n", "\r\n"), "0.4.10");
  assert.equal(releases.length, 1);
  assert.equal(releases[0].groups[0].items.length, 2);
  const html = renderChangelog(releases);
  assert.doesNotMatch(html, /Unreleased|<img|href="javascript:|<new>/);
  assert.match(html, /&lt;new&gt; &quot;CLI&quot; now works on Linux &amp; macOS/);
  assert.match(html, /<code>vrdx &lt;cmd&gt;<\/code>/);
  assert.match(html, /href="https:\/\/github.com\/niklas-heer\/vrdx\/pull\/4" data-count="github">#4/);
  assert.match(html, /href="#v0.4.10"/);
  assert.match(html, /releases\/tag\/v0.4.10/);
});

test("changelog accepts emphasis, a padded heading and code in a link to a balanced URL", () => {
  for (const [summary, tag] of [["**Bold**", "strong"], ["*Italic*", "em"]]) {
    const notes = sampleRelease.replace("# Changelog", "# Changelog  ").replace(/^The .+$/m, summary)
      .replace("An old command.", "See [`vrdx <new>`](https://example.org/a_(b(c))?d=1&e=2).");
    const html = renderChangelog(parseChangelog(notes, "0.4.10"));
    assert.ok(html.includes(`<p><${tag}>${summary.replaceAll("*", "")}</${tag}></p>`));
    assert.ok(html.includes('<a href="https://example.org/a_(b(c))?d=1&amp;e=2"><code>vrdx &lt;new&gt;</code></a>.'));
  }
});

test("pending changes have their own anchor and never take over Latest", () => {
  const notes = sampleRelease.replace("## Unreleased", "## Unreleased\n\n### Changed\n\n- A new default.");
  const html = renderChangelog(parseChangelog(notes, "0.4.10"));
  const [unreleased, current] = html.split('<article id="v0.4.10"');
  assert.match(unreleased, /id="unreleased"/);
  assert.match(unreleased, /Pending release/);
  assert.match(unreleased, /A new default/);
  assert.doesNotMatch(unreleased, /Latest|releases\/tag|<time/);
  assert.match(current, /Latest/);
});

test("changelog rejects bad syntax, missing entries, wrong order and Cargo version drift", () => {
  for (const [source, why] of [
    ["# Changelog\n\n## Unreleased", /no releases/],
    [sampleRelease.replace("0.4.10", "0.4.11"), /0\.4\.11 differs from Cargo.toml 0\.4\.10/],
    [sampleRelease.replace("2026-12-27", "2026-02-30"), /invalid date/],
    [sampleRelease.replace(" - ", " / "), /unexpected heading/],
    [sampleRelease.replace("### Added", "### Other"), /unexpected heading/],
    [sampleRelease.replace("### Added", ""), /grouped change/],
    [sampleRelease + "  - subitem", /nested lists/],
    [sampleRelease.replace(/^The .+$/m, ""), /missing summary/],
    [sampleRelease.replace("- An old command.", ""), /missing changes/],
    [sampleRelease + "## 0.4.10 - 2026-12-20", /newest first/],
    [sampleRelease + "## 0.5.0 - 2026-12-20", /newest first/],
  ]) assert.throws(() => parseChangelog(source, "0.4.10"), why);
});

test("the poster and self-hosted fonts are optimized and cached", () => {
  const read = (file) => readFileSync(rootDir + "dist/website/" + file);
  const headers = read("_headers").toString();
  for (const file of ["promo-poster.webp", "bricolage-grotesque.woff2", "fraunces.woff2", "atlas.webp", "contours.svg"]) {
    assert.ok(headers.includes(`/${file}\n  Cache-Control: public, max-age=`));
    assert.ok(read(file).length > 0);
  }
  assert.ok(read("promo-poster.webp").length < 80000);
  assert.ok(read("bricolage-grotesque.woff2").length + read("fraunces.woff2").length < 130000);
  assert.match(read("OFL.txt").toString(), /SIL Open Font License/);
});

test("website release history, discovery metadata and version links match the repository", () => {
  const version = /^version = "(.+)"$/m.exec(readFileSync(rootDir + "Cargo.toml", "utf8"))[1];
  const releases = parseChangelog(readFileSync(rootDir + "CHANGELOG.md", "utf8"), version);
  const read = (file) => readFileSync(rootDir + "dist/website/" + file, "utf8");
  const history = read("changelog.html");
  assert.ok(history.includes(renderChangelog(releases)));
  assert.ok(read("index.html").includes(`href="/changelog#v${version}"`));
  assert.match(read("robots.txt"), /Sitemap: https:\/\/vrdx.nheer.io\/sitemap.xml/);
  for (const slug of ["", "changelog"]) {
    const url = "https://vrdx.nheer.io/" + slug;
    assert.ok(read("sitemap.xml").includes(`<loc>${url}</loc>`));
    const page = read((slug || "index") + ".html");
    assert.ok(page.includes(`rel="canonical" href="${url}"`));
    assert.ok(page.includes(`property="og:url" content="${url}"`));
    assert.ok(page.includes('property="og:image" content="https://vrdx.nheer.io/social.png"'));
    assert.doesNotMatch(page, /{{\w+}}|<style| style=|<script(?! src=)/);
  }
});

test("agent example selects the current decision from real vrdx context output", () => {
  const { data } = JSON.parse(execFileSync(findVrdxBinary(),
    ["context", "sessions", "--json", "--dir", decisionsDir], { encoding: "utf8" }));
  const current = data.decisions.filter((d) => d.applies && d.tags.includes("sessions"));
  const page = readFileSync(rootDir + "dist/website/index.html", "utf8");
  const output = /<pre id="output">([\s\S]+?)<\/pre>/.exec(page)[1].replace(/<[^>]+>/g, "");
  assert.deepEqual([JSON.parse(output)], current.map(({ title, status, applies }) => ({ title, status, applies })));
});
