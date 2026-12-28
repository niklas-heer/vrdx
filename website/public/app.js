// Connects the compiled sample decisions to the interactive decision map and source inspector.
import { COLLECTION } from "./data.js";
import {
  allTags,
  filterDecisions,
  fullLineage,
  nextReplacement,
  previousReplaced,
  relationshipsFor,
  sortedDecisions,
  STATUSES,
} from "./graph.js";

// Privacy-preserving counters: only these seven fixed names, each at most once per page load.
const counted = new Set();
async function count(action) {
  if (
    location.origin !== "https://vrdx.nheer.io" ||
    navigator.webdriver ||
    navigator.globalPrivacyControl ||
    navigator.doNotTrack === "1" ||
    counted.has(action)
  )
    return;
  counted.add(action);
  try {
    await fetch("/_events/" + action, {
      method: "POST",
      headers: { "X-Site-Event": "1" },
      credentials: "omit",
      referrerPolicy: "no-referrer",
      redirect: "error",
      keepalive: true,
    });
  } catch {
    // The page works the same without counting.
  }
}

function countView() {
  if (document.visibilityState !== "visible") return;
  count("view");
  document.removeEventListener("visibilitychange", countView);
}
document.addEventListener("visibilitychange", countView);
countView();

for (const link of document.querySelectorAll("a[data-count]")) {
  link.addEventListener("click", () => count(link.dataset.count));
}

const el = (id) => document.getElementById(id);
const graphData = { decisions: COLLECTION.decisions, edges: COLLECTION.edges };

// Fixed architectural slots for the 7-decision desktop map so the replacement chain reads
// left-to-right across the top while Postgres and its neighbors sit cleanly below.
const DESKTOP_SLOTS = {
  "01JNGADM503XR7Q2WKH9TB5FMV": { x: 12, y: 18 },
  "01K9W4B8T0Q7ZH4NDM8XK2TR6V": { x: 240, y: 18 },
  "01KP8N2M407VWC6RBY9FJ3K8XD": { x: 468, y: 18 },
  "01JY1NHEY08PZC4TQN6HWJ2RKY": { x: 240, y: 182 },
  "01JTW3A7K04PBM8V9N2R6Q5ZWC": { x: 12, y: 342 },
  "01K44WRBC05MTF9QXZ3VJ7NP2W": { x: 240, y: 342 },
  "01KX0PE2V02RJM7WCX5KNQ9H3T": { x: 468, y: 342 },
};

const state = {
  status: "",
  tags: new Set(),
  query: "",
  selectedId: COLLECTION.startId,
  tab: "decision",
  hoveredId: null,
};

function node(tag, className, text) {
  const item = document.createElement(tag);
  if (className) item.className = className;
  if (text !== undefined) item.textContent = text;
  return item;
}

function makeButton(className, text, handler) {
  const item = node("button", className, text);
  item.type = "button";
  item.addEventListener("click", handler);
  return item;
}

function statusBadge(status) {
  const wrap = node("span", "badge");
  wrap.append(
    node("span", `status-dot ${STATUSES.includes(status) ? status : ""}`),
    document.createTextNode(status),
  );
  return wrap;
}

function formatDate(date) {
  const parsed = new Date(`${date}T12:00:00Z`);
  return Number.isNaN(parsed.getTime())
    ? date
    : new Intl.DateTimeFormat("en", {
        day: "numeric",
        month: "short",
        year: "numeric",
        timeZone: "UTC",
      }).format(parsed);
}

function announce(text) {
  el("demo-status").textContent = text;
}

function isSpatialLayout() {
  return matchMedia("(min-width: 58rem)").matches;
}

function hasActiveFilters() {
  return Boolean(state.status || state.tags.size || state.query.trim());
}

function appendInline(target, text) {
  const pattern = /(`[^`]+`|\*\*[^*]+\*\*)/g;
  let offset = 0;
  for (const match of text.matchAll(pattern)) {
    target.append(document.createTextNode(text.slice(offset, match.index)));
    if (match[0].startsWith("`")) target.append(node("code", "", match[0].slice(1, -1)));
    else target.append(node("strong", "", match[0].slice(2, -2)));
    offset = match.index + match[0].length;
  }
  target.append(document.createTextNode(text.slice(offset)));
}

function renderMarkdown(body) {
  const box = node("div");
  let paragraph = [];
  let list = null;
  const flush = () => {
    if (paragraph.length) {
      const p = node("p");
      appendInline(p, paragraph.join(" "));
      box.append(p);
      paragraph = [];
    }
    list = null;
  };
  for (const line of body.split(/\r?\n/)) {
    if (!line.trim()) {
      flush();
      continue;
    }
    const heading = /^(#{1,6})\s+(.+)$/.exec(line);
    const bullet = /^\s*[-*+]\s+(.+)$/.exec(line);
    if (heading) {
      flush();
      const h = node("h4");
      appendInline(h, heading[2]);
      box.append(h);
    } else if (bullet) {
      if (paragraph.length) flush();
      if (!list) {
        list = node("ul");
        box.append(list);
      }
      const li = node("li");
      appendInline(li, bullet[1]);
      list.append(li);
    } else {
      list = null;
      paragraph.push(line);
    }
  }
  flush();
  return box;
}

function renderSource(raw) {
  const pre = el("source-code");
  pre.replaceChildren();
  const lines = raw.replace(/\n$/, "").split("\n");
  let inFrontmatter = false;
  lines.forEach((line, index) => {
    const row = node("span", "source-line");
    row.append(node("span", "source-num", String(index + 1)));
    if (line === "+++") {
      inFrontmatter = !inFrontmatter;
      row.append(node("span", "src-fence", line));
    } else if (inFrontmatter) {
      const eq = line.indexOf(" = ");
      if (eq > 0) {
        row.append(
          node("span", "src-key", line.slice(0, eq)),
          document.createTextNode(line.slice(eq)),
        );
      } else {
        row.append(document.createTextNode(line));
      }
    } else if (/^#{1,6}\s/.test(line)) {
      row.append(node("span", "src-heading", line));
    } else {
      row.append(document.createTextNode(line));
    }
    row.append(document.createTextNode("\n"));
    pre.append(row);
  });
}

function renderFilters() {
  const all = sortedDecisions(graphData);
  const statusWrap = el("status-filters");
  statusWrap.replaceChildren();
  for (const status of ["", ...STATUSES]) {
    const total = all.filter((item) => !status || item.status === status).length;
    const label = status ? status[0].toUpperCase() + status.slice(1) : "All";
    const button = makeButton("filter-pill", "", () => {
      state.status = status;
      count("explore");
      renderAll();
      announce(`Showing ${label.toLowerCase()} decisions.`);
    });
    button.dataset.statusFilter = status || "all";
    button.setAttribute("aria-pressed", String(state.status === status));
    if (status) button.append(node("span", `status-dot ${status}`));
    button.append(
      document.createTextNode(label),
      node("span", "pill-count", String(total)),
    );
    statusWrap.append(button);
  }

  const tagWrap = el("tag-filters");
  tagWrap.replaceChildren();
  for (const tag of allTags(graphData)) {
    const button = makeButton("tag-pill", tag.label, () => {
      if (state.tags.has(tag.key)) state.tags.delete(tag.key);
      else state.tags.add(tag.key);
      count("explore");
      renderAll();
      announce(
        state.tags.has(tag.key)
          ? `Filtered by topic ${tag.label}.`
          : `Removed topic filter ${tag.label}.`,
      );
    });
    button.dataset.tagFilter = tag.key;
    button.setAttribute("aria-pressed", String(state.tags.has(tag.key)));
    button.append(node("span", "pill-count", String(tag.count)));
    tagWrap.append(button);
  }

  el("clear-filters").hidden = !hasActiveFilters();
}

function highlightGraph(focusId) {
  const graph = el("graph");
  const activeId = focusId || state.selectedId;
  const neighbors = new Set([activeId, ...relationshipsFor(graphData, activeId).map((item) => item.id)]);
  for (const item of graph.querySelectorAll(".graph-node")) {
    const id = item.dataset.id;
    item.classList.toggle("is-neighbor", id !== activeId && neighbors.has(id));
    item.classList.toggle("is-muted", Boolean(activeId) && !neighbors.has(id));
  }
  for (const edge of graph.querySelectorAll(".graph-edge")) {
    const connected = Boolean(activeId) && (edge.dataset.from === activeId || edge.dataset.to === activeId);
    edge.classList.toggle("is-connected", connected);
    edge.classList.toggle("is-muted", Boolean(activeId) && !connected);
  }
}

function selectDecision(id, { reason = "explore", focusNode = false } = {}) {
  if (!graphData.decisions[id]) return;
  const changed = state.selectedId !== id;
  state.selectedId = id;
  if (reason === "follow") count("follow");
  else if (reason === "explore" && changed) count("explore");
  renderAll();
  if (focusNode) {
    const button = el("graph").querySelector(`.graph-node[data-id="${id}"]`);
    if (button) button.focus({ preventScroll: true });
  }
  const current = graphData.decisions[id];
  announce(`${current.title}, ${current.status}.`);
}

function switchTab(tab, { track = true } = {}) {
  state.tab = tab;
  if (tab === "source" && track) count("source");
  el("tab-decision").setAttribute("aria-selected", String(tab === "decision"));
  el("tab-source").setAttribute("aria-selected", String(tab === "source"));
  el("panel-decision").hidden = tab !== "decision";
  el("panel-source").hidden = tab !== "source";
  if (tab === "source") announce(`Viewing source Markdown for ${graphData.decisions[state.selectedId].file}.`);
}

function renderGraph(matches) {
  const graph = el("graph");
  const empty = el("graph-empty");
  const total = Object.keys(graphData.decisions).length;
  el("atlas-stats").textContent = `${matches.length} of ${total} decisions`;

  const matchIds = new Set(matches.map((item) => item.id));
  const visibleEdges = graphData.edges.filter(
    (edge) => matchIds.has(edge.from) && matchIds.has(edge.to),
  );
  el("map-caption").textContent = `${matches.length} ${matches.length === 1 ? "decision" : "decisions"} · ${visibleEdges.length} ${visibleEdges.length === 1 ? "connection" : "connections"} shown`;

  graph.replaceChildren();
  empty.hidden = matches.length > 0;
  graph.hidden = matches.length === 0;
  if (!matches.length) return;

  const spatial = isSpatialLayout();
  graph.classList.toggle("is-spatial", spatial);
  graph.classList.toggle("is-list", !spatial);

  const positions = new Map();
  if (spatial) {
    const allHaveSlots = matches.every((item) => DESKTOP_SLOTS[item.id]);
    const width = 684;
    let height = 478;
    if (allHaveSlots && !hasActiveFilters()) {
      for (const item of matches) positions.set(item.id, DESKTOP_SLOTS[item.id]);
    } else {
      const cols = Math.min(3, Math.max(1, matches.length));
      matches.forEach((item, index) => {
        const col = index % cols;
        const row = Math.floor(index / cols);
        positions.set(item.id, { x: 12 + col * 228, y: 18 + row * 154 });
      });
      height = Math.max(220, Math.ceil(matches.length / cols) * 154 + 20);
    }
    graph.style.width = `${width}px`;
    graph.style.height = `${height}px`;

    const ns = "http://www.w3.org/2000/svg";
    const svg = document.createElementNS(ns, "svg");
    svg.setAttribute("width", String(width));
    svg.setAttribute("height", String(height));
    svg.setAttribute("aria-hidden", "true");
    const defs = document.createElementNS(ns, "defs");
    for (const kind of ["supersedes", "depends_on", "related_to"]) {
      const marker = document.createElementNS(ns, "marker");
      for (const [k, v] of Object.entries({
        id: `arrow-${kind}`,
        viewBox: "0 0 10 10",
        refX: "9",
        refY: "5",
        markerWidth: "6",
        markerHeight: "6",
        orient: "auto-start-reverse",
      }))
        marker.setAttribute(k, v);
      const tip = document.createElementNS(ns, "path");
      tip.setAttribute("d", "M 0 0 L 10 5 L 0 10 z");
      tip.style.fill = `var(--edge-${kind})`;
      marker.append(tip);
      defs.append(marker);
    }
    svg.append(defs);

    const nodeW = 204;
    const nodeH = 118;
    for (const edge of visibleEdges) {
      const from = positions.get(edge.from);
      const to = positions.get(edge.to);
      if (!from || !to) continue;
      const path = document.createElementNS(ns, "path");
      let d;
      if (Math.abs(from.y - to.y) < 10) {
        // Horizontal connection (e.g., replacement chain across top row).
        const right = to.x > from.x;
        const sx = from.x + (right ? nodeW : 0);
        const tx = to.x + (right ? 0 : nodeW);
        const sy = from.y + nodeH / 2;
        const ty = to.y + nodeH / 2;
        const mid = (sx + tx) / 2;
        d = `M ${sx} ${sy} C ${mid} ${sy}, ${mid} ${ty}, ${tx} ${ty}`;
      } else {
        const down = to.y > from.y;
        const sx = from.x + nodeW / 2;
        const sy = from.y + (down ? nodeH : 0);
        const tx = to.x + nodeW / 2;
        const ty = to.y + (down ? 0 : nodeH);
        const midY = (sy + ty) / 2;
        d = `M ${sx} ${sy} C ${sx} ${midY}, ${tx} ${midY}, ${tx} ${ty}`;
      }
      path.setAttribute("d", d);
      path.setAttribute("class", "graph-edge");
      path.dataset.from = edge.from;
      path.dataset.to = edge.to;
      path.setAttribute("fill", "none");
      path.style.stroke = `var(--edge-${edge.relation})`;
      if (edge.relation !== "related_to") path.setAttribute("marker-end", `url(#arrow-${edge.relation})`);
      if (edge.relation === "depends_on") path.setAttribute("stroke-dasharray", "6 4");
      else if (edge.relation === "related_to") path.setAttribute("stroke-dasharray", "2 4");
      svg.append(path);
    }
    graph.append(svg);
  } else {
    graph.style.width = "";
    graph.style.height = "";
  }

  for (const record of matches) {
    const links = relationshipsFor(graphData, record.id);
    const button = makeButton("graph-node", "", () => selectDecision(record.id, { reason: "explore" }));
    button.dataset.id = record.id;
    button.setAttribute("aria-pressed", String(record.id === state.selectedId));
    button.setAttribute(
      "aria-label",
      `${record.title}, ${record.status}, ${record.date}, ${links.length} ${links.length === 1 ? "connection" : "connections"}`,
    );
    if (spatial) {
      const pos = positions.get(record.id);
      button.style.left = `${pos.x}px`;
      button.style.top = `${pos.y}px`;
    }
    const top = node("div", "node-top");
    top.append(statusBadge(record.status), node("span", "node-date", record.date));
    const next = nextReplacement(graphData, record.id);
    const caption = next
      ? `Replaced in ${next.date.slice(0, 4)} →`
      : `${links.length} ${links.length === 1 ? "connection" : "connections"}`;
    button.append(top, node("strong", "", record.title), node("span", "node-caption", caption));
    button.addEventListener("pointerenter", () => {
      state.hoveredId = record.id;
      highlightGraph(record.id);
    });
    button.addEventListener("pointerleave", () => {
      state.hoveredId = null;
      highlightGraph(state.selectedId);
    });
    button.addEventListener("focus", () => highlightGraph(record.id));
    button.addEventListener("blur", () => highlightGraph(state.selectedId));
    graph.append(button);
  }

  highlightGraph(state.hoveredId || state.selectedId);
}

function renderInspector(matches) {
  const record = graphData.decisions[state.selectedId];
  if (!record) return;
  const matchIds = new Set(matches.map((item) => item.id));

  const badgeRow = el("inspector-badge-row");
  badgeRow.replaceChildren(statusBadge(record.status), node("span", "", formatDate(record.date)));
  el("inspector-title").textContent = record.title;
  el("inspector-file").textContent = `decisions/${record.file} · ${record.id}`;

  const tagsWrap = el("inspector-tags");
  tagsWrap.replaceChildren(...record.tags.map((tag) => node("span", "chip", tag)));

  // Replacement chain stepper
  const lineage = fullLineage(graphData, record.id);
  const chainBox = el("chain-box");
  if (lineage.length > 1) {
    chainBox.hidden = false;
    const stepIndex = lineage.findIndex((item) => item.id === record.id);
    el("chain-step-count").textContent = `Step ${stepIndex + 1} of ${lineage.length}`;
    const stepsList = el("chain-steps");
    stepsList.replaceChildren();
    lineage.forEach((item, index) => {
      const li = node("li");
      const stepButton = makeButton("chain-step-btn", "", () =>
        selectDecision(item.id, { reason: item.id === record.id ? "none" : "follow" }),
      );
      stepButton.dataset.chainId = item.id;
      if (item.id === record.id) stepButton.setAttribute("aria-current", "step");
      stepButton.append(
        node("span", `status-dot ${item.status}`),
        document.createTextNode(`${item.date.slice(0, 4)} ${item.title}`),
      );
      li.append(stepButton);
      if (index < lineage.length - 1) li.append(node("span", "chain-arrow", "→"));
      stepsList.append(li);
    });

    const actions = el("chain-actions");
    actions.replaceChildren();
    const next = nextReplacement(graphData, record.id);
    const prev = previousReplaced(graphData, record.id);
    if (next) {
      const followBtn = makeButton("button", `Follow replacement: ${next.title} →`, () =>
        selectDecision(next.id, { reason: "follow" }),
      );
      followBtn.id = "follow-next";
      actions.append(followBtn);
    } else if (record.status === "accepted") {
      const policy = node("span", "chain-policy-badge");
      policy.append(node("span", "status-dot accepted"), document.createTextNode("Current accepted policy"));
      actions.append(policy);
    }
    if (prev) {
      const backBtn = makeButton("button-subtle", `← Replaced: ${prev.title}`, () =>
        selectDecision(prev.id, { reason: "follow" }),
      );
      backBtn.id = "follow-prev";
      actions.append(backBtn);
    }
  } else {
    chainBox.hidden = true;
  }

  const bodyWrap = el("inspector-body");
  bodyWrap.replaceChildren(renderMarkdown(record.body));

  const relWrap = el("inspector-relations");
  relWrap.replaceChildren();
  const links = relationshipsFor(graphData, record.id);
  for (const link of links) {
    const target = graphData.decisions[link.id];
    if (!target) continue;
    const isChain = link.relation === "supersedes";
    const relBtn = makeButton("relation-btn", "", () =>
      selectDecision(target.id, { reason: isChain ? "follow" : "explore" }),
    );
    relBtn.dataset.relationTarget = target.id;
    relBtn.dataset.relationKind = link.kind;
    relBtn.append(
      node("span", "relation-kind", link.kind),
      node("span", "relation-title", target.title),
    );
    if (!matchIds.has(target.id)) relBtn.append(node("span", "outside-tag", "Outside filters"));
    relWrap.append(relBtn);
  }

  el("source-path").textContent = `decisions/${record.file}`;
  renderSource(record.raw);
}

function renderAll() {
  const matches = filterDecisions(graphData, state);
  renderFilters();
  renderGraph(matches);
  renderInspector(matches);
  switchTab(state.tab, { track: false });
}

// --- Controls and keyboard ---

el("status-legend").replaceChildren(...STATUSES.map(statusBadge));

el("search").addEventListener("input", (event) => {
  state.query = event.target.value;
  if (state.query.trim()) count("explore");
  renderAll();
});

function clearFilters() {
  state.status = "";
  state.tags.clear();
  state.query = "";
  el("search").value = "";
  renderAll();
  announce("Filters cleared.");
}

el("clear-filters").addEventListener("click", clearFilters);
el("empty-clear").addEventListener("click", clearFilters);

el("start-chain").addEventListener("click", () => {
  clearFilters();
  switchTab("decision", { track: false });
  selectDecision(COLLECTION.startId, { reason: "none" });
  announce("Jumped to Store sessions in Redis (2025).");
});

el("reset-demo").addEventListener("click", () => {
  state.status = "";
  state.tags.clear();
  state.query = "";
  el("search").value = "";
  state.selectedId = COLLECTION.startId;
  state.tab = "decision";
  renderAll();
  announce("Demo reset to Store sessions in Redis.");
});

el("tab-decision").addEventListener("click", () => switchTab("decision", { track: false }));
el("tab-source").addEventListener("click", () => switchTab("source", { track: true }));

document.addEventListener("keydown", (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  const active = document.activeElement;
  const typing = active && ["INPUT", "TEXTAREA", "SELECT"].includes(active.tagName);

  if (event.key === "Escape") {
    if (typing) {
      active.blur();
      return;
    }
    if (hasActiveFilters()) clearFilters();
    return;
  }

  if (typing) return;

  if (event.key === "/") {
    event.preventDefault();
    el("search").focus();
    return;
  }

  const demo = el("demo");
  if (!demo.contains(active) && active !== document.body) return;

  if (event.key === "s") {
    event.preventDefault();
    switchTab(state.tab === "source" ? "decision" : "source", { track: true });
    return;
  }

  if (event.key === "f") {
    const next = nextReplacement(graphData, state.selectedId);
    const prev = previousReplaced(graphData, state.selectedId);
    if (next) {
      event.preventDefault();
      selectDecision(next.id, { reason: "follow" });
    } else if (prev) {
      event.preventDefault();
      selectDecision(prev.id, { reason: "follow" });
    }
    return;
  }

  if (["j", "k", "ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft"].includes(event.key)) {
    const matches = filterDecisions(graphData, state);
    if (!matches.length) return;
    event.preventDefault();
    const step = ["j", "ArrowDown", "ArrowRight"].includes(event.key) ? 1 : -1;
    const currentIndex = matches.findIndex((item) => item.id === state.selectedId);
    const nextIndex = currentIndex === -1 ? 0 : (currentIndex + step + matches.length) % matches.length;
    selectDecision(matches[nextIndex].id, { reason: "explore", focusNode: true });
  }
});

// Self-hosted promo video counting.
el("promo-video").addEventListener("play", () => count("video"));

// Copyable install commands.
for (const button of document.querySelectorAll("[data-copy]")) {
  button.addEventListener("click", async () => {
    const command = button.previousElementSibling;
    count("install");
    try {
      await navigator.clipboard.writeText(command.textContent.trim());
      button.textContent = "Copied";
      el("copied").textContent = "Command copied.";
      setTimeout(() => {
        button.textContent = "Copy";
        el("copied").textContent = "";
      }, 2200);
    } catch {
      const selection = getSelection();
      selection.selectAllChildren(command);
      el("copied").textContent = "Command selected. Use your device's Copy action.";
    }
  });
}

// Theme selector (System, Light, Dark) matching the local dashboard.
let theme = "system";
try {
  theme = localStorage.getItem("vrdx-site-theme") || "system";
} catch {
  // Appearance still works without storage.
}
if (!["system", "light", "dark"].includes(theme)) theme = "system";
function applyTheme() {
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  el("theme").value = theme;
}
el("theme").addEventListener("change", (event) => {
  theme = event.target.value;
  try {
    localStorage.setItem("vrdx-site-theme", theme);
  } catch {
    // Session-only preference.
  }
  applyTheme();
});
applyTheme();

let lastSpatial = isSpatialLayout();
addEventListener("resize", () => {
  const spatial = isSpatialLayout();
  if (spatial === lastSpatial) return;
  lastSpatial = spatial;
  renderGraph(filterDecisions(graphData, state));
});

renderAll();
