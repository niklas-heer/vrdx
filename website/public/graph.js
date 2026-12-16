// Pure decision graph, filter and replacement-chain logic matching vrdx semantics.

export const STATUSES = ["accepted", "proposed", "rejected", "deprecated", "superseded"];

export function sortedDecisions(graph) {
  return Object.values(graph.decisions).sort(
    (a, b) => b.date.localeCompare(a.date) || b.id.localeCompare(a.id),
  );
}

export function allTags(graph) {
  const map = new Map();
  for (const record of sortedDecisions(graph)) {
    for (const tag of record.tags) {
      const key = tag.toLowerCase();
      const prev = map.get(key);
      map.set(key, { key, label: prev?.label ?? tag, count: (prev?.count ?? 0) + 1 });
    }
  }
  return [...map.values()].sort((a, b) => a.key.localeCompare(b.key));
}

export function filterDecisions(graph, { status = "", tags = new Set(), query = "" } = {}) {
  const words = query.toLowerCase().trim().split(/\s+/).filter(Boolean);
  const activeTags = [...tags];
  return sortedDecisions(graph).filter((record) => {
    if (status && record.status !== status) return false;
    if (
      activeTags.length &&
      !activeTags.every((tag) => record.tags.some((candidate) => candidate.toLowerCase() === tag))
    )
      return false;
    if (!words.length) return true;
    const haystack = [
      record.title,
      record.body,
      record.id,
      record.status,
      record.file,
      ...record.tags,
    ]
      .join(" ")
      .toLowerCase();
    return words.every((word) => haystack.includes(word));
  });
}

export function relationshipsFor(graph, id) {
  const links = [];
  for (const edge of graph.edges) {
    if (edge.from === id) {
      links.push({
        relation: edge.relation,
        direction: "out",
        kind: edge.relation.replaceAll("_", " "),
        id: edge.to,
      });
    } else if (edge.to === id) {
      const inverse = {
        supersedes: "superseded by",
        depends_on: "required by",
        related_to: "related to",
      }[edge.relation];
      links.push({
        relation: edge.relation,
        direction: "in",
        kind: inverse,
        id: edge.from,
      });
    }
  }
  // Present forward replacements first so visitors see the chain progression immediately.
  const priority = {
    "superseded by": 0,
    supersedes: 1,
    "depends on": 2,
    "required by": 3,
    "related to": 4,
  };
  return links.sort(
    (a, b) =>
      (priority[a.kind] ?? 9) - (priority[b.kind] ?? 9) || a.id.localeCompare(b.id),
  );
}

// Follow replacement links forward from a decision to its terminal record (matches `vrdx chain ID`).
export function replacementChainFrom(graph, id) {
  if (!graph.decisions[id]) return [];
  const nextByOlder = new Map();
  for (const edge of graph.edges) {
    if (edge.relation === "supersedes") nextByOlder.set(edge.to, edge.from);
  }
  const chain = [];
  const seen = new Set();
  let current = id;
  while (current && !seen.has(current) && graph.decisions[current]) {
    seen.add(current);
    chain.push(graph.decisions[current]);
    current = nextByOlder.get(current);
  }
  return chain;
}

// Full replacement lineage containing `id`, ordered from oldest predecessor to newest terminal decision.
export function fullLineage(graph, id) {
  if (!graph.decisions[id]) return [];
  const nextByOlder = new Map();
  const prevByNewer = new Map();
  for (const edge of graph.edges) {
    if (edge.relation === "supersedes") {
      nextByOlder.set(edge.to, edge.from);
      if (!prevByNewer.has(edge.from)) prevByNewer.set(edge.from, edge.to);
    }
  }
  let root = id;
  const visited = new Set([root]);
  while (prevByNewer.has(root) && !visited.has(prevByNewer.get(root))) {
    root = prevByNewer.get(root);
    visited.add(root);
  }
  const lineage = [];
  const seen = new Set();
  let current = root;
  while (current && !seen.has(current) && graph.decisions[current]) {
    seen.add(current);
    lineage.push(graph.decisions[current]);
    current = nextByOlder.get(current);
  }
  return lineage;
}

export function nextReplacement(graph, id) {
  const edge = graph.edges.find((item) => item.relation === "supersedes" && item.to === id);
  return edge ? graph.decisions[edge.from] ?? null : null;
}

export function previousReplaced(graph, id) {
  const edge = graph.edges.find((item) => item.relation === "supersedes" && item.from === id);
  return edge ? graph.decisions[edge.to] ?? null : null;
}
