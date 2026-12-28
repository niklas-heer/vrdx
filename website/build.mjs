// Build the static website in dist/website from website/, Cargo.toml and assets/.
import { cpSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

import { escapeHtml, parseChangelog, renderChangelog } from "./changelog.mjs";
import { replacementChainFrom } from "./public/graph.js";

const RELATION_ORDER = { supersedes: 0, depends_on: 1, related_to: 2 };

function parseStringArray(raw) {
  const inner = raw.trim();
  if (!inner.startsWith("[") || !inner.endsWith("]"))
    throw Error(`Expected TOML string array, got: ${raw}`);
  const body = inner.slice(1, -1).trim();
  if (!body) return [];
  const items = [];
  const pattern = /"((?:\\.|[^"\\])*)"/g;
  for (const match of body.matchAll(pattern)) items.push(JSON.parse(`"${match[1]}"`));
  return items;
}

export function parseDecision(file, raw) {
  const match = /^\+\+\+\r?\n([\s\S]*?)\r?\n\+\+\+\r?\n?([\s\S]*)$/.exec(raw);
  if (!match) throw Error(`${file}: missing +++ TOML metadata block`);
  const [, header, body] = match;
  const meta = {
    schema_version: 1,
    id: "",
    title: "",
    date: "",
    status: "",
    tags: [],
    supersedes: [],
    superseded_by: [],
    depends_on: [],
    related_to: [],
  };
  for (const line of header.split(/\r?\n/)) {
    const trimmed = line.trim();
    if (!trimmed || trimmed.startsWith("#")) continue;
    const eq = trimmed.indexOf("=");
    if (eq === -1) throw Error(`${file}: invalid metadata line: ${line}`);
    const key = trimmed.slice(0, eq).trim();
    const value = trimmed.slice(eq + 1).trim();
    if (key === "schema_version") meta.schema_version = Number(value);
    else if (["id", "title", "date", "status"].includes(key)) meta[key] = JSON.parse(value);
    else if (["tags", "supersedes", "superseded_by", "depends_on", "related_to"].includes(key))
      meta[key] = parseStringArray(value);
    else throw Error(`${file}: unsupported metadata key: ${key}`);
  }
  return { ...meta, file, body, raw };
}

export function loadCollection(directory) {
  const files = readdirSync(directory)
    .filter((name) => name.endsWith(".md") && !name.startsWith(".") && name !== "README.md")
    .sort();
  const decisions = {};
  for (const file of files) {
    const raw = readFileSync(join(directory, file), "utf8");
    const record = parseDecision(file, raw);
    decisions[record.id] = record;
  }
  const edgeMap = new Map();
  const addEdge = (from, relation, to) => {
    const key = `${from}|${relation}|${to}`;
    if (!edgeMap.has(key)) edgeMap.set(key, { from, relation, to });
  };
  for (const record of Object.values(decisions)) {
    for (const older of record.supersedes) addEdge(record.id, "supersedes", older);
    for (const newer of record.superseded_by) addEdge(newer, "supersedes", record.id);
    for (const dep of record.depends_on) addEdge(record.id, "depends_on", dep);
    for (const other of record.related_to) {
      const [a, b] = record.id <= other ? [record.id, other] : [other, record.id];
      addEdge(a, "related_to", b);
    }
  }
  const edges = [...edgeMap.values()].sort(
    (a, b) =>
      a.from.localeCompare(b.from) ||
      RELATION_ORDER[a.relation] - RELATION_ORDER[b.relation] ||
      a.to.localeCompare(b.to),
  );
  return { decisions, edges };
}

export function build() {
  const at = (path) => fileURLToPath(new URL(path, import.meta.url));
  const cargo = readFileSync(at("../Cargo.toml"), "utf8");
  const version = /^version = "([\d.]+)"$/m.exec(cargo)?.[1];
  if (!version) throw Error("Cargo.toml has no version");

  const collection = loadCollection(at("decisions"));
  const startId = "01JNGADM503XR7Q2WKH9TB5FMV";
  const chain = replacementChainFrom(collection, startId);
  const releases = parseChangelog(readFileSync(at("../CHANGELOG.md"), "utf8"), version);
  const out = at("../dist/website");
  rmSync(out, { recursive: true, force: true });
  cpSync(at("public"), out, { recursive: true });
  cpSync(at("../assets/header/OFL.txt"), join(out, "OFL.txt"));
  cpSync(at("../assets/logo.svg"), join(out, "logo.svg"));
  cpSync(at("../assets/promo.mp4"), join(out, "promo.mp4"));

  const layout = readFileSync(at("layout.html"), "utf8");
  function page(slug, title, description, content) {
    const values = {
      slug, title, description, content, version,
      current: slug === "changelog" ? 'aria-current="page"' : "",
      canonical: slug === "404" ? '<meta name="robots" content="noindex">' :
        `<link rel="canonical" href="https://vrdx.nheer.io/${slug}">
    <meta property="og:url" content="https://vrdx.nheer.io/${slug}">`,
      script: slug ? "" : '<script src="/app.js" type="module"></script>',
    };
    writeFileSync(join(out, (slug || "index") + ".html"),
      layout.replace(/{{(\w+)}}/g, (_, key) => values[key]));
  }
  const home = readFileSync(at("public/index.html"), "utf8")
    .replaceAll("{{version}}", version)
    .replace("{{records}}", () => chain.map(({ title, raw }) =>
      `<details><summary>${escapeHtml(title)}</summary><pre>${escapeHtml(raw)}</pre></details>`
    ).join(""));
  page("", "vrdx | Engineering decisions in Markdown",
    "Keep the decision. Keep the why. Trace decisions through Git, explore the local dashboard and give coding agents the reasoning behind your choices.", home);
  page("changelog", "Changelog | vrdx",
    "Read the changes in every vrdx release and download binaries for macOS and Linux.",
    renderChangelog(releases));
  page("404", "Page not found | vrdx", "Return to vrdx or browse the changelog.",
    readFileSync(at("public/404.html"), "utf8"));

  const payload = {
    version,
    startId,
    decisions: collection.decisions,
    edges: collection.edges,
  };
  writeFileSync(
    join(out, "data.js"),
    `// Generated by website/build.mjs from website/decisions/*.md.\nexport const COLLECTION = ${JSON.stringify(payload, null, 2)};\n`,
  );
  return { version, count: Object.keys(collection.decisions).length, out };
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const { version, count } = build();
  console.log(`Built the website for vrdx ${version} (${count} sample decisions) in dist/website`);
}
