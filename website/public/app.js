import { count } from "./site.js";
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
const el = (id) => document.getElementById(id);
const graphData = { decisions: COLLECTION.decisions, edges: COLLECTION.edges };

const state = {
  status: "",
  tags: new Set(),
  query: "",
  selectedId: COLLECTION.startId,
  tab: "decision",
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

function switchTab(tab, { track = true } = {}) {
  const hiding = el(tab === "source" ? "panel-decision" : "panel-source");
  const focusLeaves = hiding.contains(document.activeElement);
  state.tab = tab;
  if (tab === "source" && track) count("source");
  el("tab-decision").setAttribute("aria-selected", String(tab === "decision"));
  el("tab-source").setAttribute("aria-selected", String(tab === "source"));
  el("tab-decision").tabIndex = tab === "decision" ? 0 : -1;
  el("tab-source").tabIndex = tab === "source" ? 0 : -1;
  el("panel-decision").hidden = tab !== "decision";
  el("panel-source").hidden = tab !== "source";
  if (focusLeaves) el(`tab-${tab}`).focus();
  if (tab === "source") announce(`Viewing source Markdown for ${graphData.decisions[state.selectedId].file}.`);
}

// The sample graph has one replacement chain. Its final record depends on
// Postgres, which connects the remaining three records.
const chain = fullLineage(graphData, COLLECTION.startId);
const dependency = graphData.decisions[chain.at(-1).depends_on[0]];
const branches = relationshipsFor(graphData, dependency.id)
  .filter((link) => link.id !== chain.at(-1).id)
  .map((link) => graphData.decisions[link.id]);
const total = Object.keys(graphData.decisions).length;

function highlight(id) {
  const links = relationshipsFor(graphData, id);
  for (const button of el("graph").querySelectorAll("button"))
    button.classList.toggle("neighbor", links.some((link) => link.id === button.dataset.id));
}

function renderGraph(matches) {
  const graph = el("graph");
  graph.replaceChildren();
  el("graph-empty").hidden = matches.length > 0;
  graph.hidden = matches.length === 0;
  el("filter-label").textContent = hasActiveFilters()
    ? `Filter · ${matches.length} of ${total}` : "Search & filter";
  function group(id, title, records) {
    const list = node("ol");
    list.id = id;
    list.setAttribute("aria-label", title);
    for (const record of records) {
      if (!matches.includes(record)) continue;
      const item = node("li");
      if (record.depends_on.includes(dependency.id)) item.classList.add("depends-on");
      const button = makeButton("graph-node", "", () => {
        selectDecision(record.id);
        if (matchMedia("(max-width: 46rem)").matches) {
          el("inspector-title").focus({ preventScroll: true });
          document.querySelector(".inspector").scrollIntoView({ block: "start" });
        }
      });
      button.dataset.id = record.id;
      const meta = node("span", "meta");
      meta.append(statusBadge(record.status), node("span", "", formatDate(record.date)));
      button.append(node("strong", "", record.title), meta);
      button.addEventListener("pointerenter", () => highlight(record.id));
      button.addEventListener("pointerleave", () => highlight(state.selectedId));
      button.addEventListener("focus", () => highlight(record.id));
      button.addEventListener("blur", () => highlight(state.selectedId));
      item.append(button);
      list.append(item);
    }
    if (list.childElementCount) graph.append(list);
  }
  group("chain-steps", "Session replacements", chain);
  group("dependency", "Session storage dependency", [dependency]);
  group("branches", "Decisions connected to Postgres", branches);
  graph.classList.toggle("filtered", hasActiveFilters());
}

function renderInspector(matches) {
  const record = graphData.decisions[state.selectedId];
  for (const button of el("graph").querySelectorAll("button"))
    button.setAttribute("aria-pressed", String(button.dataset.id === record.id));
  highlight(record.id);
  el("inspector-badge-row").replaceChildren(statusBadge(record.status), node("span", "", formatDate(record.date)));
  el("inspector-title").textContent = record.title;
  const actions = el("chain-actions");
  actions.replaceChildren();
  const next = nextReplacement(graphData, record.id);
  const prev = previousReplaced(graphData, record.id);
  if (prev) {
    const back = makeButton("", "←", () => selectDecision(prev.id, "follow"));
    back.setAttribute("aria-label", "Back to " + prev.title);
    back.id = "follow-prev";
    actions.append(back);
  }
  if (next) {
    const stop = document.querySelector(`[data-stop="${chain.indexOf(next)}"]`);
    const label = stop?.textContent ?? next.title;
    const follow = makeButton("button", label + " →", () => selectDecision(next.id, "follow"));
    follow.setAttribute("aria-label", "Follow replacement to " + label);
    follow.id = "follow-next";
    actions.append(node("span", "", "Replaced by"), follow);
  } else if (prev) {
    actions.append(node("strong", "", "Current accepted policy"));
  }
  actions.hidden = !actions.childElementCount;
  el("inspector-body").replaceChildren(renderMarkdown(record.body));
  const connections = el("inspector-relations");
  connections.replaceChildren();
  for (const link of relationshipsFor(graphData, record.id)) {
    const target = graphData.decisions[link.id];
    const reason = link.relation === "supersedes" ? "follow" : "explore";
    const button = makeButton("relation", "", () => selectDecision(target.id, reason));
    button.append(node("span", "", link.kind), node("strong", "", target.title + " →"));
    if (!matches.includes(target)) button.append(node("small", "", "Outside filters"));
    connections.append(button);
  }
  el("source-path").textContent = "decisions/" + record.file;
  el("source-code").textContent = record.raw;
}

function selectDecision(id, reason = "explore") {
  if (id !== state.selectedId && reason) count(reason);
  const active = document.activeElement;
  state.selectedId = id;
  renderInspector(filterDecisions(graphData, state));
  if (!active.isConnected) {
    const target = el(active.id) || el("inspector-title");
    target.focus({ preventScroll: true });
    target.scrollIntoView({ block: "nearest" });
  }
  announce(graphData.decisions[id].title + ", " + graphData.decisions[id].status);
}

function renderAll() {
  const matches = filterDecisions(graphData, state);
  const { statusFilter, tagFilter } = document.activeElement.dataset;
  renderFilters();
  if (statusFilter) document.querySelector(`[data-status-filter="${statusFilter}"]`).focus();
  if (tagFilter) document.querySelector(`[data-tag-filter="${CSS.escape(tagFilter)}"]`).focus();
  renderGraph(matches);
  renderInspector(matches);
  switchTab(state.tab, { track: false });
}

function toggleFilters(open) {
  el("filters").hidden = !open;
  el("filters-toggle").setAttribute("aria-expanded", String(open));
}
el("filters-toggle").addEventListener("click", () => toggleFilters(el("filters").hidden));
el("search").addEventListener("input", (event) => {
  state.query = event.target.value;
  if (state.query.trim()) count("explore");
  renderAll();
  announce(el("filters-toggle").textContent);
});

function clearFilters() {
  state.status = "";
  state.tags.clear();
  state.query = "";
  el("search").value = "";
  renderAll();
  announce("Filters cleared.");
}
for (const id of ["clear-filters", "empty-clear"]) {
  el(id).addEventListener("click", () => {
    clearFilters();
    el("filters-toggle").focus();
  });
}

// Phones show the decision above the map. Move it in the document too, so the
// Tab key follows what people see in every browser.
const phone = matchMedia("(max-width: 46rem)");
function orderWorkspace() {
  const active = document.activeElement;
  const inspector = document.querySelector(".inspector");
  if (phone.matches) el("map").before(inspector);
  else el("map").after(inspector);
  if (inspector.contains(active)) active.focus({ preventScroll: true });
}
phone.addEventListener("change", orderWorkspace);
orderWorkspace();

function startAt(index) {
  state.selectedId = chain[index].id;
  state.tab = "decision";
  clearFilters();
  toggleFilters(false);
  announce(chain[index].title);
}
el("reset-demo").addEventListener("click", () => startAt(0));
document.querySelector(".to-map").addEventListener("click", () => {
  el("filters-toggle").focus({ preventScroll: true });
});
for (const link of document.querySelectorAll("[data-stop]")) {
  link.addEventListener("click", () => {
    const index = Number(link.dataset.stop);
    if (chain[index].id !== state.selectedId) count("explore");
    startAt(index);
  });
}

for (const tab of ["decision", "source"]) {
  const button = el("tab-" + tab);
  button.addEventListener("click", () => switchTab(tab));
  button.addEventListener("keydown", (event) => {
    if (!["ArrowRight", "ArrowLeft", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    event.stopPropagation();
    const next = event.key === "Home" ? "decision" : event.key === "End" ? "source"
      : tab === "decision" ? "source" : "decision";
    el("tab-" + next).focus();
    switchTab(next);
  });
}

el("demo").addEventListener("keydown", (event) => {
  if (event.ctrlKey || event.metaKey || event.altKey) return;
  if (event.key === "Escape") {
    if (el("filters").hidden && !hasActiveFilters()) return;
    // Chromium would also empty the field and leave its filter active.
    event.preventDefault();
    if (event.target === el("search")) el("filters-toggle").focus();
    else {
      clearFilters();
      toggleFilters(false);
      el("filters-toggle").focus();
    }
    return;
  }
  if (event.target === el("search")) return;
  if (event.key === "/") {
    event.preventDefault();
    toggleFilters(true);
    el("search").focus();
  } else if (event.key === "s") {
    switchTab(state.tab === "source" ? "decision" : "source");
  } else if (event.key === "f") {
    const target = nextReplacement(graphData, state.selectedId) || previousReplaced(graphData, state.selectedId);
    if (target) selectDecision(target.id, "follow");
  } else if (el("map-canvas").contains(event.target) &&
      ["j", "k", "ArrowDown", "ArrowUp", "ArrowRight", "ArrowLeft"].includes(event.key)) {
    const buttons = [...el("graph").querySelectorAll("button")];
    if (!buttons.length) return;
    event.preventDefault();
    const step = ["j", "ArrowDown", "ArrowRight"].includes(event.key) ? 1 : -1;
    const index = buttons.findIndex((button) => button.dataset.id === state.selectedId);
    const target = buttons[index < 0 ? 0 : (index + step + buttons.length) % buttons.length];
    selectDecision(target.dataset.id);
    target.focus();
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

renderAll();
