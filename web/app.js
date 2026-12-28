"use strict";

// All record content enters the document as text; Markdown never becomes raw HTML.
const $ = (id) => document.getElementById(id);
const statuses = ["accepted", "proposed", "rejected", "deprecated", "superseded"];
const relationNames = {
  supersedes: ["supersedes", "superseded by"],
  depends_on: ["depends on", "required by"],
  related_to: ["related to", "related to"],
};
const relationOrder = ["superseded by", "supersedes", "depends on", "required by", "related to"];
const pageSize = 150;
const dateFormat = new Intl.DateTimeFormat("en", { day: "numeric", month: "short", year: "numeric", timeZone: "UTC" });
const timeFormat = new Intl.DateTimeFormat("en", { hour: "2-digit", minute: "2-digit" });

let version = 0; // Counts the changes of the collection.
const state = {
  loaded: false,
  valid: true,
  findings: [],
  collection: { name: "", path: "", command: "vrdx" },
  records: [], // Newest first.
  byId: new Map(),
  links: new Map(),
  statusCounts: new Map(),
  tagCounts: new Map(),
  status: "",
  tags: new Set(),
  query: "",
  route: { view: "map", map: null, record: null },
  known: new Set(), // Every ID seen so far, to tell a removed record from a wrong link.
  limit: pageSize,
  neighborLimit: pageSize,
  pinned: null, // A record the overview shows first, because its place is beyond the limit.
  origin: null, // Where the overview was when a decision was selected.
  mapWidth: 0,
};

// --- Small DOM helpers -------------------------------------------------------

function element(tag, className, text) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}
function button(className, text, action, key) {
  const node = element("button", className, text);
  node.type = "button";
  if (key) node.dataset.key = key;
  node.addEventListener("click", action);
  return node;
}
function badge(status) {
  const node = element("span", "badge");
  node.append(element("span", `status-dot ${status}`), capitalize(status));
  return node;
}
function capitalize(text) {
  return text ? text[0].toUpperCase() + text.slice(1) : text;
}
function count(number, singular, plural = `${singular}s`) {
  return `${number.toLocaleString("en")} ${number === 1 ? singular : plural}`;
}
function dateLabel(date) {
  const value = new Date(`${date}T12:00:00Z`);
  return Number.isNaN(value.getTime()) ? date : dateFormat.format(value);
}
function setText(node, text) {
  if (node.textContent !== text) node.textContent = text;
}
/** Replace a node's children only when what they show has changed. */
const signatures = new WeakMap();
function patch(node, signature, build) {
  if (signatures.get(node) === signature) return false;
  signatures.set(node, signature);
  node.replaceChildren(...build());
  return true;
}
/** Update a list of keyed children, keeping the nodes of items that stay. */
function keyed(container, items, key, create, update) {
  const wanted = new Set(items.map(key));
  const existing = new Map();
  for (const node of [...container.children]) {
    if (wanted.has(node.dataset.key)) existing.set(node.dataset.key, node); else node.remove();
  }
  let next = container.firstElementChild;
  for (const item of items) {
    const id = key(item);
    let node = existing.get(id);
    if (!node) { node = create(item); node.dataset.key = id; }
    update(node, item);
    if (node === next) next = next.nextElementSibling; else container.insertBefore(node, next);
  }
}
/** Run an update and give focus back to the same control, or to the fallback. */
function keepFocus(update, fallback) {
  const before = document.activeElement;
  const key = before?.dataset.key;
  const areas = [];
  for (let node = before?.parentElement; node && node !== document.body; node = node.parentElement) areas.push(node);
  update();
  const usable = (node) => node && node !== document.body && node.isConnected && node.checkVisibility();
  if (!before || before === document.body || usable(document.activeElement)) return;
  const area = areas.find((node) => node.isConnected);
  const same = key && area?.querySelector(`[data-key="${CSS.escape(key)}"]`);
  const target = [before, same].find(usable) || fallback?.();
  target?.focus({ preventScroll: true });
}
function copyButton(label, text) {
  const node = button("small-button", label, async () => {
    try { await navigator.clipboard.writeText(text); node.textContent = "Copied"; }
    catch { node.textContent = "Select the text to copy"; }
  }, "copy");
  return node;
}

// --- Address: every selection, open record and view is one history step ------

function readRoute() {
  const hash = location.hash.slice(1);
  if (/^[0-9A-Za-z]{10,}$/.test(hash)) return { view: "map", map: null, record: hash.toUpperCase() };
  const values = new URLSearchParams(hash);
  return { view: values.get("view") === "records" ? "records" : "map", map: values.get("map") || null, record: values.get("record") || null };
}
function routeHash({ view, map, record }) {
  if (record && !map && view === "map") return `#${record}`;
  const values = new URLSearchParams();
  if (view === "records") values.set("view", view);
  if (map) values.set("map", map);
  if (record) values.set("record", record);
  return values.size ? `#${values}` : "";
}
function pushRoute(change) {
  const next = { ...state.route, ...change };
  if (routeHash(next) === routeHash(state.route)) return false;
  history.pushState(null, "", routeHash(next) || location.pathname);
  return next;
}
function go(change) {
  const next = pushRoute(change);
  if (next) show(next);
}
const selectDecision = (id) => go({ map: id, view: "map", record: null });
const openRecord = (id) => go({ record: id });

/** Show another route and move focus and scroll to where the reader looks next. */
function show(next) {
  const previous = state.route;
  const pane = $("graph-scroll");
  const selected = next.map !== previous.map && state.byId.has(next.map);
  const returning = previous.map && !next.map && next.view === "map";
  if (next.map && !previous.map) state.origin = { id: next.map, pane: pane.scrollTop, page: scrollY };
  if (next.map !== previous.map) state.neighborLimit = pageSize;
  const origin = state.origin || { id: previous.map };
  if (returning) includeInMap(origin.id);
  state.route = next;
  keepFocus(render, () => next.view === "map" ? $("graph-view") : $("cards-view"));
  if (selected && next.view === "map") {
    pane.scrollTop = 0;
    const panel = $("graph-panel").getBoundingClientRect();
    if (panel.top < 0 || panel.top > innerHeight / 2) $("graph-panel").scrollIntoView({ block: "start" });
    if (!next.record) mapNode(next.map)?.focus({ preventScroll: true });
  } else if (returning) {
    state.origin = null;
    pane.scrollTop = origin.pane ?? 0;
    if (origin.page !== undefined) scrollTo(0, origin.page);
    const node = mapNode(origin.id);
    if (!next.record) (node || $("graph-view")).focus({ preventScroll: true });
    if (node && origin.pane === undefined) node.scrollIntoView({ block: "center" });
  }
}

// --- Data --------------------------------------------------------------------

function ingest({ graph, valid, collection }) {
  state.loaded = true;
  state.valid = valid;
  state.findings = graph.findings;
  state.collection = collection;
  state.records = Object.values(graph.decisions).sort((a, b) => b.date.localeCompare(a.date) || (b.id > a.id ? 1 : -1));
  state.byId = new Map(state.records.map((record) => [record.id, record]));
  state.links = new Map();
  state.statusCounts = new Map([["", state.records.length]]);
  state.tagCounts = new Map();
  for (const [rank, record] of state.records.entries()) {
    state.known.add(record.id);
    record.rank = rank;
    record.search = [record.title, record.body, record.id, record.status, ...record.tags].join("\n").toLowerCase();
    record.tagKeys = new Set(record.tags.map((tag) => tag.toLowerCase()));
    record.dateLabel = dateLabel(record.date);
    state.statusCounts.set(record.status, (state.statusCounts.get(record.status) || 0) + 1);
    for (const tag of record.tags) {
      const previous = state.tagCounts.get(tag.toLowerCase());
      state.tagCounts.set(tag.toLowerCase(), { label: previous?.label || tag, count: (previous?.count || 0) + 1 });
    }
  }
  const add = (id, link) => { if (state.links.has(id)) state.links.get(id).push(link); else state.links.set(id, [link]); };
  for (const edge of graph.edges) {
    const [forward, backward] = relationNames[edge.relation];
    add(edge.from, { id: edge.to, kind: forward, edge });
    if (edge.from !== edge.to) add(edge.to, { id: edge.from, kind: backward, edge });
  }
  for (const links of state.links.values()) links.sort((a, b) => relationOrder.indexOf(a.kind) - relationOrder.indexOf(b.kind));
  for (const id of contents.keys()) if (!state.byId.has(id)) contents.delete(id);
}
const linksOf = (id) => state.links.get(id) || [];
let found = { key: "", records: [] };
function matches() {
  const key = JSON.stringify([version, state.status, [...state.tags], state.query]);
  if (found.key !== key) found = { key, records: search() };
  return found.records;
}
function search() {
  const words = state.query.toLowerCase().split(/\s+/).filter(Boolean);
  return state.records.filter((record) => (!state.status || record.status === state.status)
    && [...state.tags].every((tag) => record.tagKeys.has(tag))
    && words.every((word) => record.search.includes(word)));
}
const isFiltered = () => !!(state.status || state.tags.size || state.query.trim());

/** Apply a filter. It leaves the selected decision, which may no longer match. */
function filter(change, fallback) {
  change();
  state.limit = pageSize;
  state.pinned = state.origin = null;
  state.route = pushRoute({ map: null }) || state.route;
  keepFocus(() => { renderFilters(); render(); }, fallback);
  $("graph-scroll").scrollTop = 0;
}
function toggleTag(tag) {
  if (!state.tags.delete(tag)) state.tags.add(tag);
}
let searchTimer = 0;
function resetFilters() {
  clearTimeout(searchTimer);
  $("search").value = "";
  filter(() => { state.status = ""; state.query = ""; state.tags.clear(); }, () => $("search"));
}

// --- Rendering ---------------------------------------------------------------

function renderFilters() {
  keyed($("status-filters"), ["", ...statuses], (status) => status || "all", (status) => {
    const node = button("filter-button", "", () => filter(() => { state.status = status; }));
    node.append(element("span", `status-dot ${status}`), element("span", "", status ? capitalize(status) : "All decisions"), element("span", "filter-count"));
    return node;
  }, (node, status) => {
    node.setAttribute("aria-pressed", String(state.status === status));
    setText(node.lastElementChild, String(state.statusCounts.get(status) || 0));
  });
  const tags = [...state.tagCounts].sort(([a], [b]) => a.localeCompare(b));
  keyed($("tag-filters"), tags, ([tag]) => tag, ([tag]) => {
    const node = button("tag-button", "", () => filter(() => toggleTag(tag)));
    node.append(element("span", "tag-name"), element("span", "tag-count"));
    return node;
  }, (node, [tag, { label, count: total }]) => {
    node.setAttribute("aria-pressed", String(state.tags.has(tag)));
    setText(node.firstElementChild, label);
    setText(node.lastElementChild, String(total));
  });
  $("no-tags").hidden = !!tags.length;
  $("clear-tags").hidden = !state.tags.size;
}

function render() {
  const { route, collection } = state;
  const found = matches();
  const total = state.records.length;
  const selected = route.view === "map" && state.byId.get(route.map);
  setText($("page-title"), collection.name);
  setText($("collection-path"), collection.path);
  const open = state.byId.get(route.record) || selected;
  const place = collection.path === "decisions" || !collection.path ? collection.name : `${collection.name}/${collection.path}`;
  document.title = open ? `${open.title} · ${place}` : `${place} · Decisions`;

  setText($("collection-title"), state.status ? `${capitalize(state.status)} decisions` : "All decisions");
  setText($("result-count"), isFiltered() ? `${found.length.toLocaleString("en")} of ${count(total, "record")}` : count(total, "record"));
  keyed($("active-filters"), [...state.tags], (tag) => tag, (tag) => {
    const label = state.tagCounts.get(tag)?.label || tag;
    const node = button("chip", `${label} ×`, () => {
      const next = node.nextElementSibling || node.previousElementSibling;
      filter(() => state.tags.delete(tag), () => next || $("search"));
    });
    node.setAttribute("aria-label", `Remove topic ${label}`);
    return node;
  }, () => {});
  $("cards-view").setAttribute("aria-pressed", String(route.view === "records"));
  $("graph-view").setAttribute("aria-pressed", String(route.view === "map"));
  $("controls").hidden = $("summary").hidden = !total;
  $("records").hidden = route.view !== "records" || !found.length;
  $("graph-panel").hidden = route.view !== "map" || !(found.length || selected);
  $("empty").hidden = !!(found.length || selected);
  $("more").hidden = true;
  renderMissing();
  if (!$("empty").hidden) renderEmpty(total);
  else if (route.view === "map") renderMap(found, selected);
  else renderCards(found);
  renderDialog();
}
function renderMissing() {
  const missing = [state.route.record, state.route.map].find((id) => id && !state.byId.has(id));
  $("missing").hidden = !missing;
  patch($("missing"), missing || "", () => !missing ? [] : [
    element("strong", "", state.known.has(missing) ? "This record is no longer in this collection" : "No record with this ID in this collection"),
    element("code", "", missing),
    element("p", "", "Its file may have been removed, or vrdx could not read it."),
    button("secondary-button", "Show all decisions", () => { go({ map: null, record: null }); $("main").focus({ preventScroll: true }); }, "all"),
  ]);
}
function renderEmpty(total) {
  patch($("empty"), JSON.stringify([!!total, state.valid, state.collection.command]), () => {
    if (total) return [element("h2", "", "No matching decisions"), element("p", "", "Try another topic or a broader search."), button("primary-button", "Clear filters", resetFilters, "clear")];
    if (!state.valid) return [element("h2", "", "No readable decisions"), element("p", "", "Fix the files listed above. This page updates within a few seconds.")];
    const command = `${state.collection.command} new "Use a local cache"`;
    const line = element("div", "command");
    line.append(element("code", "", command), copyButton("Copy", command));
    return [element("h2", "", "No decisions yet"), element("p", "", "Create the first one in your terminal. It appears here within a few seconds."), line];
  });
}
function renderMore(shown, total, noun) {
  $("more").hidden = shown >= total;
  setText($("more-count"), `Showing ${shown.toLocaleString("en")} of ${count(total, noun)}`);
}

/** The first words of the reasoning, without Markdown marks. */
function excerpt(body) {
  const words = [];
  let fence = null;
  for (const line of body.split(/\r?\n/)) {
    const mark = line.match(/^\s*(```|~~~)/)?.[1];
    if (mark && (!fence || fence === mark)) { fence = fence ? null : mark; continue; }
    if (fence || /^\s*(#{1,6}\s|\||<|-{3,}\s*$|={3,}\s*$)/.test(line)) continue;
    words.push(line.replace(/^\s*(?:>\s?|[-*+]\s+(?:\[[ xX]\]\s+)?|\d+[.)]\s+)+/, ""));
    if (words.length > 12) break;
  }
  return words.join(" ").replace(/!?\[([^\]]*)\]\([^)\s]*\)+/g, "$1").replace(/[*`]|~~|\\(?=\W)|(?<!\w)_|_(?!\w)/g, "").replace(/\s+/g, " ").trim().slice(0, 400);
}
function renderCards(found) {
  const records = found.slice(0, state.limit);
  renderMore(records.length, found.length, "record");
  keyed($("records"), records, (record) => record.id, (record) => button("card", "", () => openRecord(record.id)), (node, record) => {
    const links = linksOf(record.id).length;
    record.excerpt ??= excerpt(record.body);
    patch(node, JSON.stringify([record.title, record.status, record.date, record.tags, links, record.excerpt]), () => {
      node.setAttribute("aria-label", `${record.title}, ${record.status}, ${record.dateLabel}, ${count(links, "connection")}. Read decision.`);
      const top = element("span", "card-top");
      top.append(badge(record.status), element("span", "muted", record.dateLabel));
      const bottom = element("span", "card-bottom");
      bottom.append(...record.tags.map((tag) => element("span", "tag", tag)), element("span", "card-links", count(links, "connection")));
      return [top, element("strong", "", record.title), ...(record.excerpt ? [element("span", "card-excerpt", record.excerpt)] : []), bottom];
    });
  });
}

// --- Map ---------------------------------------------------------------------

const mapNode = (id) => id && $("graph-workspace").querySelector(`.graph-node[data-key="${CSS.escape(id)}"]`);
let mapLines = new Map(); // Record ID to the lines drawn for it.
let traced = [];

/** Whole connected groups first, then unconnected records, up to the limit. */
function visibleGroups(found, limit) {
  const pinned = found.find((record) => record.id === state.pinned);
  const { groups, loose } = connectedGroups(pinned ? [pinned, ...found] : found, state.links);
  const visible = [];
  // An unconnected pinned record is shown even when the groups fill the map.
  const kept = pinned && loose[0] === pinned ? 1 : 0;
  let shown = kept, complete = true;
  for (const group of groups) {
    const room = limit - shown;
    if (group.length > room && shown >= limit / 2) { complete = false; break; }
    // A huge group is cut, starting from its newest or its pinned record.
    const part = group.length > room && group.length > limit * 1.5 ? group.slice(0, room) : group;
    visible.push(part);
    shown += part.length;
    if (part.length < group.length) { complete = false; break; }
  }
  const rest = loose.slice(0, kept + (complete ? Math.max(0, limit - shown) : 0));
  return { groups: visible, loose: rest, shown: shown - kept + rest.length };
}
/** Keep the overview at its size. A record beyond it comes first with its group. */
function includeInMap(id) {
  const { groups, loose } = visibleGroups(matches(), state.limit);
  if (![...groups, loose].some((group) => group.some((record) => record.id === id))) state.pinned = id;
}
/** The links between the given records. */
function edgesBetween(records) {
  const ids = new Set(records.map((record) => record.id));
  const edges = new Set();
  for (const id of ids) for (const { edge } of linksOf(id)) if (edge.from !== edge.to && ids.has(edge.from) && ids.has(edge.to)) edges.add(edge);
  return [...edges];
}
function renderMap(found, selected, repeated = false) {
  $("graph-workspace").classList.toggle("has-selection", !!selected);
  $("clear-selection").hidden = !selected;
  $("graph-selection").hidden = !selected;
  const isMatch = new Set(found.map((record) => record.id));
  let groups, loose = [], total = found.length, shown;
  const kinds = new Map();
  if (selected) {
    for (const link of linksOf(selected.id)) if (state.byId.has(link.id) && link.id !== selected.id) kinds.set(link.id, [...(kinds.get(link.id) || []), link.kind]);
    const near = [...kinds.keys()].slice(0, state.neighborLimit);
    groups = [[selected, ...near.map((id) => state.byId.get(id))]];
    total = kinds.size;
    shown = near.length;
  } else ({ groups, loose, shown } = visibleGroups(found, state.limit));
  renderMore(shown, total, selected ? "connected decision" : "record");
  setText($("graph-hint"), selected
    ? (kinds.size ? `${count(kinds.size, "connected decision")}. Select one to follow it.` : "No connections yet. This decision stands on its own.")
    : "Select a decision to read it beside the map.");

  state.mapWidth = $("graph-scroll").clientWidth;
  const layout = layoutMap({
    groups,
    edgesOf: selected ? (records) => edgesBetween(records).filter((edge) => edge.from === selected.id || edge.to === selected.id) : edgesBetween,
    width: state.mapWidth,
    height: selected ? 108 : 92,
    around: !!selected,
  });
  const graph = $("graph");
  graph.hidden = !groups.length;
  graph.style.width = `${layout.width}px`;
  graph.style.height = `${layout.height}px`;
  graph.style.setProperty("--card-width", `${layout.card}px`);
  keyed($("graph-nodes"), layout.nodes, ({ id }) => id, createNode, (node, { id, x, y }) => {
    node.style.left = `${x}px`;
    node.style.top = `${y}px`;
    updateNode(node, state.byId.get(id), { selected: id === selected?.id, kinds: kinds.get(id), outside: !isMatch.has(id) });
  });
  drawLines(layout);
  $("loose").hidden = !loose.length;
  setText($("loose-title"), isFiltered() ? "No connections to other matches" : "Not connected");
  keyed($("loose-nodes"), loose, ({ id }) => id, createNode, (node, record) => updateNode(node, record, {}));
  trace(tracedId());
  if (selected) renderPane(reader, selected.id);
  else reader.id = null;
  // The new height can add or remove the page's scrollbar, which changes the width.
  if (!repeated && $("graph-scroll").clientWidth !== state.mapWidth) renderMap(found, selected, true);
}
/** The card whose lines are highlighted: the one with keyboard focus, or the one under the pointer. */
function tracedId() {
  return (document.querySelector(".graph-node:focus-visible") || document.querySelector(".graph-node:hover"))?.dataset.id;
}
function createNode({ id }) {
  const node = button("graph-node", "", () => selectDecision(id));
  node.dataset.id = id;
  node.addEventListener("pointerenter", () => trace(tracedId()));
  node.addEventListener("pointerleave", () => trace(tracedId()));
  node.addEventListener("focus", () => { if (node.matches(":focus-visible")) trace(id); });
  node.addEventListener("blur", () => trace(null));
  return node;
}
function updateNode(node, record, { selected, kinds, outside }) {
  const caption = [kinds && capitalize(kinds.join(", ")), outside && "Outside filters"].filter(Boolean).join(" · ");
  const links = linksOf(record.id).length;
  node.setAttribute("aria-pressed", String(!!selected));
  patch(node, JSON.stringify([record.title, record.status, record.date, caption, links]), () => {
    node.setAttribute("aria-label", `${record.title}, ${record.status}, ${caption || count(links, "connection")}. Read decision.`);
    node.title = record.title;
    const top = element("span", "node-top");
    top.append(badge(record.status), element("span", "node-date", record.dateLabel));
    return [top, element("strong", "", record.title), ...(caption ? [element("span", "node-caption", caption)] : [])];
  });
}
function drawLines({ lines, width, height }) {
  $("graph-lines").setAttribute("width", String(width));
  $("graph-lines").setAttribute("height", String(height));
  mapLines = new Map();
  $("graph-paths").replaceChildren(...lines.map(({ edge, points, arrow }) => {
    const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
    path.setAttribute("d", linePath(points));
    path.setAttribute("class", `graph-edge ${edge.relation}`);
    path.dataset.from = edge.from;
    path.dataset.to = edge.to;
    if (edge.relation !== "related_to") path.setAttribute(`marker-${arrow}`, `url(#arrow-${edge.relation})`);
    for (const id of [edge.from, edge.to]) { if (mapLines.has(id)) mapLines.get(id).push(path); else mapLines.set(id, [path]); }
    return path;
  }));
}
/** Highlight one decision with its lines and neighbors. One class dims the rest. */
function trace(id) {
  for (const node of traced) node.classList.remove("is-highlighted", "is-neighbor", "is-connected");
  traced = [];
  // All lines of the selected decision are visible anyway.
  const lines = (id && id !== state.route.map && mapLines.get(id)) || [];
  $("graph-workspace").classList.toggle("is-tracing", !!lines.length);
  if (!lines.length) return;
  const mark = (node, name) => { if (node) { node.classList.add(name); traced.push(node); } };
  mark(mapNode(id), "is-highlighted");
  for (const line of lines) {
    mark(line, "is-connected");
    mark(mapNode(line.dataset.from === id ? line.dataset.to : line.dataset.from), "is-neighbor");
  }
}

// --- Reading a record --------------------------------------------------------

function createPane(root, scroller, head, follow) {
  const part = (name) => root.querySelector(`[data-part="${name}"]`);
  return { id: null, root, scroller, head, follow, parts: { head: part("head"), body: part("body"), links: part("links"), suggestions: part("suggestions") } };
}
const reader = createPane($("graph-selection"), $("graph-selection"), (record) => {
  const top = element("div", "reader-top");
  top.append(badge(record.status), button("primary-button", "Open full record", () => openRecord(record.id), "open"));
  return [top, element("h2", "reader-title", record.title), element("p", "reader-source", `${record.dateLabel} · ${record.file}`)];
}, selectDecision);
const dialog = createPane($("detail"), $("detail"), (record) => {
  const top = element("div", "reader-top");
  top.append(badge(record.status), element("span", "muted", record.dateLabel));
  const title = element("h2", "reader-title", record.title);
  title.id = "detail-title";
  title.tabIndex = -1;
  const tags = element("div", "detail-tags");
  tags.append(...record.tags.map((tag) => element("span", "tag", tag)));
  const identity = element("div", "identity");
  identity.append(element("code", "", record.id), copyButton("Copy ID", record.id), element("span", "identity-file", record.file));
  return [top, title, tags, identity];
}, openRecord);

function renderPane(pane, id) {
  const record = state.byId.get(id);
  const changed = pane.id !== id;
  pane.id = id;
  const { valid } = state;
  patch(pane.parts.head, JSON.stringify([id, record.title, record.status, record.date, record.file, record.tags, valid]), () => {
    const nodes = pane.head(record);
    if (!valid) nodes.push(element("p", "detail-warning", "This collection has problems. Check them before you rely on this record’s status or connections."));
    return nodes;
  });
  const inside = new Set(matches().map((match) => match.id));
  const links = linksOf(id).map((link) => ({ ...link, title: state.byId.get(link.id)?.title, outside: !inside.has(link.id) }));
  patch(pane.parts.links, JSON.stringify([id, links.map((link) => [link.kind, link.id, link.title, link.outside])]), () => {
    const section = element("section", "detail-section");
    section.append(element("h3", "", "Connected decisions"));
    if (!links.length) section.append(element("p", "muted", "No connections yet. Add decision IDs to the relationship fields in this record’s metadata."));
    for (const link of links) {
      const node = button("relation", "", () => pane.follow(link.id), `${link.kind} ${link.id}`);
      node.disabled = !link.title;
      node.append(element("span", "relation-kind", capitalize(link.kind)), element("span", "relation-title", link.title || `Missing: ${link.id}`));
      if (link.title && link.outside) node.append(element("span", "context-label", "Outside filters"));
      section.append(node);
    }
    return [section];
  });
  void loadContent(pane, changed);
  if (pane.parts.suggestions) void loadSuggestions(pane, changed);
  if (changed) pane.scroller.scrollTop = 0;
  return changed;
}

const contents = new Map(); // The latest /api/record answers, with their version and request number.
const contentLimit = 50;
let requests = 0; // Numbers the requests, because a later one may be answered first.
function remember(id, answer) {
  if (contents.get(id)?.request > answer.request || !state.byId.has(id)) return;
  contents.delete(id);
  contents.set(id, answer);
  if (contents.size > contentLimit) contents.delete(contents.keys().next().value);
}
async function loadContent(pane, changed, retry = false) {
  const { id } = pane;
  const cached = contents.get(id);
  pane.failed = false;
  const showContent = (text) => {
    pane.shown = id;
    const updated = patch(pane.parts.body, `${id} ${text}`, () => {
      const nodes = JSON.parse(text).data.content;
      return nodes.length ? renderNodes(nodes, pane.follow) : [element("p", "muted", "This record has no written reasoning yet.")];
    });
    if (updated) markScrollable(pane.parts.body);
  };
  if (cached) showContent(cached.text);
  else if (changed) {
    pane.shown = null;
    patch(pane.parts.body, `${id} loading`, () => [element("p", "muted", "Loading…")]);
  }
  if (cached?.version === version) return;
  const requested = version, request = pane.contentRequest = ++requests;
  const outdated = () => pane.id !== id || pane.contentRequest !== request;
  const fail = (reason) => {
    pane.failed = true;
    if (pane.shown !== id) patch(pane.parts.body, `${id} failed ${reason}`, () => [element("p", "", "This record could not be loaded."), element("p", "muted", reason)]);
  };
  try {
    const response = await fetch(`/api/record?id=${encodeURIComponent(id)}`, { cache: "no-store" });
    const text = await response.text();
    if (!response.ok) {
      if (outdated()) return;
      fail(response.status === 404 ? "Its file may have been removed, or vrdx could not read it." : JSON.parse(text).error.message);
      // The collection has changed since the page read it.
      if (!retry) refreshAgain();
      return;
    }
    remember(id, { text, version: requested, request });
    if (pane.id === id) keepFocus(() => showContent((contents.get(id) || { text }).text), () => pane.scroller);
  } catch {
    if (outdated()) return;
    fail("Check that vrdx dashboard is still running in your terminal.");
    setConnection(false);
  }
}
async function loadSuggestions(pane, changed) {
  const { id } = pane;
  if (!changed && pane.suggested === version) return;
  pane.suggested = version;
  const request = pane.suggestionRequest = ++requests;
  if (changed) patch(pane.parts.suggestions, "", () => []);
  try {
    const response = await fetch(`/api/suggest?id=${encodeURIComponent(id)}`, { cache: "no-store" });
    const text = await response.text();
    if (pane.id !== id || pane.suggestionRequest !== request) return;
    if (!response.ok) pane.suggested = null;
    const suggestions = response.ok ? JSON.parse(text).data.suggestions.slice(0, 5).filter((suggestion) => state.byId.has(suggestion.decision.id)) : [];
    keepFocus(() => patch(pane.parts.suggestions, JSON.stringify([id, suggestions]), () => {
      if (!suggestions.length) return [];
      const section = element("section", "detail-section");
      section.append(element("h3", "", "Possibly related"), element("p", "muted", "These records share topics or words. vrdx has not recorded a relationship."));
      for (const suggestion of suggestions) {
        const target = state.byId.get(suggestion.decision.id);
        const node = button("relation", "", () => pane.follow(target.id), `suggestion ${target.id}`);
        const title = element("span", "relation-title", target.title);
        if (Array.isArray(suggestion.reasons)) title.append(element("small", "", suggestion.reasons.join(" · ")));
        node.append(badge(target.status), title);
        section.append(node);
      }
      return [section];
    }), () => pane.scroller);
  } catch { /* Suggestions are optional. The next refresh reports a stopped server. */ }
}
function renderDialog() {
  const { record } = state.route;
  const node = $("detail");
  if (!state.byId.has(record)) {
    dialog.id = null;
    if (node.open) node.close();
    return;
  }
  const wasOpen = node.open;
  const changed = renderPane(dialog, record);
  if (!wasOpen) { node.showModal(); node.scrollTop = 0; markScrollable(dialog.parts.body); }
  else if (changed) $("detail-title").focus({ preventScroll: true });
}

/** Build DOM nodes from the tree that /api/record returns. */
function renderNodes(nodes, follow) {
  return nodes.map((node) => typeof node === "string" ? document.createTextNode(node) : renderNode(node, follow));
}
function renderNode(node, follow) {
  const children = renderNodes(node.c || [], follow);
  const wrap = (tag, className) => { const parent = element(tag, className); parent.append(...children); return parent; };
  switch (node.t) {
    case "p": case "ul": case "li": case "em": case "strong": case "del": case "code": case "br": case "hr": case "tr": return wrap(node.t);
    case "ol": { const list = wrap("ol"); if (node.start !== 1) list.start = node.start; return list; }
    case "h": return wrap(`h${Math.min(node.level + 1, 6)}`);
    case "quote": return wrap("blockquote");
    case "html": return wrap("p", "raw-html");
    case "pre": { const pre = element("pre"); pre.append(wrap("code")); return pre; }
    case "task": {
      const box = element("span", node.done ? "task is-done" : "task");
      box.setAttribute("role", "img");
      box.setAttribute("aria-label", node.done ? "Done:" : "Open:");
      return box;
    }
    case "table": return renderTable(node, follow);
    case "a": case "img": return renderLink(node, children, follow);
    default: return wrap("span");
  }
}
function renderTable(node, follow) {
  const table = element("table"), body = element("tbody");
  for (const row of node.c || []) {
    const line = element("tr");
    (row.c || []).forEach((cell, index) => {
      const box = element(row.t === "thead" ? "th" : "td");
      if (node.align[index]) box.style.textAlign = node.align[index];
      box.append(...renderNodes(cell.c || [], follow));
      line.append(box);
    });
    if (row.t === "thead") { const head = element("thead"); head.append(line); table.append(head); } else body.append(line);
  }
  table.append(body);
  const scroller = element("div", "table-scroll");
  scroller.append(table);
  return scroller;
}
function renderLink(node, children, follow) {
  const { href, record, target } = node.link || {};
  const address = href || target || "";
  if (node.t === "img") children.unshift(document.createTextNode(children.length ? "Image: " : `Image: ${address}`));
  let url = null;
  try { if (href) url = new URL(href); } catch { /* Malformed addresses stay text. */ }
  if (record || (url && ["http:", "https:", "mailto:"].includes(url.protocol))) {
    const link = element("a", node.t === "img" ? "image-link" : "");
    link.append(...children);
    if (record) {
      link.href = `#${record}`;
      link.addEventListener("click", (event) => {
        if (event.ctrlKey || event.metaKey || event.shiftKey) return;
        event.preventDefault();
        follow(record);
      });
    } else {
      link.href = url.href;
      link.rel = "noopener noreferrer";
      if (url.protocol !== "mailto:") link.target = "_blank";
    }
    return link;
  }
  const text = element("span");
  text.append(...children);
  if (address && !text.textContent.includes(address)) text.append(" (", element("span", "link-target", address), ")");
  return text;
}
/** Wide code and tables scroll on their own, so the keyboard must reach them. */
function markScrollable(container) {
  for (const node of container.querySelectorAll("pre, .table-scroll")) {
    if (node.scrollWidth > node.clientWidth) { node.tabIndex = 0; node.setAttribute("role", "group"); node.setAttribute("aria-label", node.tagName === "PRE" ? "Code" : "Table"); }
    else for (const name of ["tabindex", "role", "aria-label"]) node.removeAttribute(name);
  }
}

// --- Collection state --------------------------------------------------------

function renderNotice() {
  $("notice").hidden = state.valid;
  patch($("notice"), JSON.stringify(state.findings), () => {
    if (state.valid) return [];
    const shown = new Set(state.records.map((record) => record.file));
    const hidden = (duplicate) => new Set(state.findings.filter((finding) => finding.file && !shown.has(finding.file) && (finding.code === "duplicate_id") === duplicate).map((finding) => finding.file)).size;
    const unread = hidden(false), repeated = hidden(true);
    const lead = [
      unread && `${count(unread, "file")} could not be read and ${unread === 1 ? "is" : "are"} not shown.`,
      repeated && `${count(repeated, "file")} ${repeated === 1 ? "repeats" : "repeat"} an existing ID and ${repeated === 1 ? "is" : "are"} not shown.`,
    ].filter(Boolean).join(" ") || `This collection has ${count(state.findings.length, "problem")}.`;
    const details = element("details");
    details.open = state.findings.length <= 3;
    const list = element("ul");
    list.append(...state.findings.map((finding) => {
      const item = element("li");
      item.append(element("code", "finding-file", finding.file || "Collection"), element(finding.message.trim().includes("\n") ? "pre" : "p", "finding-message", finding.message.trim()), element("p", "finding-hint", finding.hint));
      return item;
    }));
    details.append(element("summary", "", count(state.findings.length, "problem")), list);
    return [element("strong", "", lead), element("p", "", "Until this is fixed, do not rely on accepted decisions or replacements in this view."), details];
  });
}
function setConnection(online, error) {
  document.documentElement.classList.toggle("is-offline", !online);
  $("connection").hidden = online;
  setText($("sync-status"), online ? `Synced ${timeFormat.format(new Date())}` : error ? "Not up to date" : "Not responding");
  patch($("connection"), online ? "" : JSON.stringify(error || "stopped"), () => online ? [] : [
    element("strong", "", error ? "vrdx could not read this collection" : "The dashboard is not responding"),
    element("p", "", error ? `${error.message} ${error.hint || ""}` : "Check that vrdx dashboard is still running in your terminal."),
    ...(state.loaded ? [element("p", "", "This page shows the last version it read.")] : []),
  ]);
  if (!online && !state.loaded) setText($("result-count"), "Collection unavailable");
}
let snapshot = "";
let loading = false;
let again = false;
/** Refresh now, or once more when the running refresh may have read older files. */
function refreshAgain() {
  if (loading) again = true; else void refresh();
}
async function refresh() {
  if (loading) return;
  loading = true;
  $("refresh").setAttribute("aria-busy", "true");
  try {
    const response = await fetch("/api/graph", { cache: "no-store" });
    const text = await response.text();
    if (text !== snapshot) {
      const envelope = JSON.parse(text);
      if (!envelope.ok) { setConnection(false, envelope.error); return; }
      const first = !state.loaded;
      snapshot = text;
      version++;
      ingest(envelope.data);
      if (first) state.route = readRoute();
      keepFocus(() => { renderNotice(); renderFilters(); render(); }, () => $("main"));
    }
    setConnection(true);
    for (const pane of [reader, dialog]) if (pane.failed && state.byId.has(pane.id)) {
      void loadContent(pane, false, true);
      if (pane.parts.suggestions) void loadSuggestions(pane, false);
    }
  } catch {
    setConnection(false);
  } finally {
    loading = false;
    $("refresh").removeAttribute("aria-busy");
    if (again) { again = false; void refresh(); }
  }
}

// --- Events ------------------------------------------------------------------

// Safari does not focus a clicked button. Without this, closing a record or
// filtering would have no control to return to.
document.addEventListener("click", (event) => {
  const control = event.target.closest?.("button");
  if (control && control !== document.activeElement) control.focus({ preventScroll: true });
}, { capture: true });
$("skip").addEventListener("click", (event) => { event.preventDefault(); $("main").focus(); });
$("search").addEventListener("input", () => {
  clearTimeout(searchTimer);
  searchTimer = setTimeout(() => filter(() => { state.query = $("search").value; }), 120);
});
$("clear-tags").addEventListener("click", () => filter(() => state.tags.clear(), () => $("tag-filters").firstElementChild || $("search")));
$("cards-view").addEventListener("click", () => go({ view: "records" }));
$("graph-view").addEventListener("click", () => go({ view: "map" }));
$("clear-selection").addEventListener("click", () => go({ map: null }));
$("show-more").addEventListener("click", () => {
  const list = state.route.view === "records" ? $("records") : state.byId.has(state.route.map) ? $("graph-nodes") : $("graph-workspace");
  const before = new Set([...list.querySelectorAll("[data-key]")].map((node) => node.dataset.key));
  if (state.route.view === "map" && state.byId.has(state.route.map)) state.neighborLimit += pageSize; else state.limit += pageSize;
  keepFocus(render, () => [...list.querySelectorAll("[data-key]")].find((node) => !before.has(node.dataset.key)));
});
$("refresh").addEventListener("click", refresh);
$("close-detail").addEventListener("click", () => go({ record: null }));
// Escape updates the page before the browser closes the dialog. The close event
// arrives late: another key may come first, or the dialog may be open again.
$("detail").addEventListener("cancel", (event) => { if (event.target === $("detail")) go({ record: null }); });
$("detail").addEventListener("close", () => { if (!$("detail").open && state.byId.has(state.route.record)) go({ record: null }); });
$("detail").addEventListener("click", (event) => { if (event.target === $("detail") && event.clientX < $("detail").getBoundingClientRect().left) go({ record: null }); });
history.scrollRestoration = "manual";
window.addEventListener("popstate", () => show(readRoute()));
document.addEventListener("keydown", (event) => {
  const typing = ["INPUT", "SELECT", "TEXTAREA"].includes(event.target.tagName);
  if ($("detail").open || typing || event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.key === "Escape" && state.route.map) go({ map: null });
  if (event.key === "/") { event.preventDefault(); $("search").focus(); }
});
let resizeTimer = 0;
window.addEventListener("resize", () => {
  clearTimeout(resizeTimer);
  resizeTimer = setTimeout(() => {
    for (const pane of [reader, dialog]) markScrollable(pane.parts.body);
    // A phone's address bar changes only the height. The map does not depend on it.
    if (state.loaded && !$("graph-panel").hidden && $("graph-scroll").clientWidth !== state.mapWidth) keepFocus(render);
  }, 120);
});
setInterval(() => { if (!document.hidden) void refresh(); }, 10000);
document.addEventListener("visibilitychange", () => { if (!document.hidden) void refresh(); });
void refresh();
