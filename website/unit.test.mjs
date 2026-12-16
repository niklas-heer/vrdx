import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { existsSync, readFileSync, rmSync } from "node:fs";
import { fileURLToPath } from "node:url";
import test from "node:test";
import { loadCollection } from "./build.mjs";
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
  if (!fmtProbe.stderr.includes("unrecognized subcommand")) {
    assert.equal(fmtProbe.status, 0, fmtProbe.stderr || fmtProbe.stdout);
  }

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
  assert.equal(await send("view?record=redis"), 404);
  for (const action of ["other", "explore/1", "", "constructor", "toggle"]) {
    assert.equal(await send(action), 404);
  }
  assert.equal(await send("view", {}, { method: "GET" }), 405);
  assert.deepEqual(calls, []);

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

test("the production configuration needs a Worker name and keeps it out of Git", () => {
  const configure = (name) =>
    spawnSync(process.execPath, [new URL("config.mjs", import.meta.url).pathname], {
      env: { ...process.env, COUNTER_SERVICE: name },
    }).status;
  assert.notEqual(configure(""), 0);
  assert.notEqual(configure("https://example.org"), 0);
  assert.notEqual(configure("Bad_Name"), 0);
  assert.equal(configure("example-counters"), 0);

  const file = new URL(".wrangler/production.json", import.meta.url);
  const config = JSON.parse(readFileSync(file, "utf8"));
  rmSync(file);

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
