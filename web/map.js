"use strict";

// Map layout without any DOM access. Cards sit on a grid and every line runs
// through the gaps between them, so no line passes behind an unrelated card.
const cardWidth = { min: 208, max: 300, alone: 420 };
const gap = { row: 42, group: 28, edge: 16 };
const relationOffset = { supersedes: 0, depends_on: -16, related_to: 16 };

/** Split records, newest first, into connected groups and unconnected records. */
function connectedGroups(records, links) {
  const open = new Map(records.map((record) => [record.id, record]));
  const groups = [], loose = [];
  for (const first of records) {
    if (!open.delete(first.id)) continue;
    const group = [first];
    // Breadth first, so the start of a cut group is still connected.
    for (const record of group) for (const link of links.get(record.id) || []) {
      const neighbor = open.get(link.id);
      if (neighbor && open.delete(link.id)) group.push(neighbor);
    }
    if (group.length > 1) groups.push(group); else loose.push(first);
  }
  return { groups, loose };
}

/** Lines leave a decision downwards: a replacement above what it replaced. */
function downward(records, edges) {
  const rank = new Map(records.map((record) => [record.id, record.rank]));
  const below = new Map(records.map((record) => [record.id, []]));
  const above = new Map(records.map((record) => [record.id, []]));
  for (const edge of edges) {
    let { from, to } = edge;
    if (edge.relation === "related_to" && rank.get(from) > rank.get(to)) [from, to] = [to, from];
    below.get(from).push(to);
    above.get(to).push(from);
  }
  for (const ids of below.values()) ids.sort((a, b) => rank.get(b) - rank.get(a));
  return { below, above };
}

/** Visit every record after the ones above it. A cycle is entered at its newest record. */
function visitOrder(records, { below, above }) {
  const waiting = new Map(records.map((record) => [record.id, above.get(record.id).length]));
  const ready = records.filter((record) => !waiting.get(record.id)).map((record) => record.id).reverse();
  const placed = new Set();
  let next = 0;
  while (placed.size < records.length) {
    let id = ready.pop();
    if (id === undefined) {
      while (placed.has(records[next].id)) next++;
      id = records[next].id;
    }
    if (placed.has(id)) continue;
    placed.add(id);
    for (const target of below.get(id)) {
      waiting.set(target, waiting.get(target) - 1);
      if (!waiting.get(target)) ready.push(target);
    }
  }
  return [...placed];
}

/** Give each record of one group a column and a row. `rank` counts from the newest record. */
function placeGroup(group, edges, columns) {
  const records = [...group].sort((a, b) => a.rank - b.rank);
  const lines = downward(records, edges);
  const order = visitOrder(records, lines);
  if (columns === 1) return new Map(order.map((id, row) => [id, { column: 0, row }]));
  const mean = (values) => values.reduce((sum, value) => sum + value, 0) / values.length;

  const level = new Map(order.map((id) => [id, 0]));
  const seen = new Set();
  for (const id of order) {
    seen.add(id);
    for (const target of lines.below.get(id)) if (!seen.has(target)) level.set(target, Math.max(level.get(target), level.get(id) + 1));
  }
  // A decision that nothing points to belongs right above its nearest target.
  for (const id of order) if (!lines.above.get(id).length) level.set(id, Math.min(...lines.below.get(id).map((target) => level.get(target))) - 1);
  const levels = [];
  for (const id of order) (levels[Math.max(0, level.get(id))] ||= []).push(id);
  const filled = levels.filter(Boolean);

  // Sort each level by the position of its neighbors to avoid crossings.
  const position = new Map();
  const settle = (ids) => ids.forEach((id, index) => position.set(id, index - (ids.length - 1) / 2));
  filled.forEach(settle);
  for (let sweep = 0; sweep < 4; sweep++) {
    const [walk, side] = sweep % 2 ? [[...filled].reverse(), lines.below] : [filled, lines.above];
    for (const ids of walk) {
      const wish = new Map(ids.map((id) => [id, side.get(id).length ? mean(side.get(id).map((other) => position.get(other))) : position.get(id)]));
      ids.sort((a, b) => wish.get(a) - wish.get(b));
      settle(ids);
    }
  }

  const width = Math.min(columns, Math.max(...filled.map((ids) => ids.length)));
  const places = new Map();
  let row = 0;
  for (const ids of filled) for (let start = 0; start < ids.length; start += width, row++) {
    const line = ids.slice(start, start + width);
    const spots = line.map((id, index) => {
      const parents = lines.above.get(id).map((other) => places.get(other)?.column).filter((column) => column !== undefined);
      return Math.round(parents.length ? mean(parents) : (width - line.length) / 2 + index);
    });
    for (let i = 1; i < spots.length; i++) spots[i] = Math.max(spots[i], spots[i - 1] + 1);
    for (let i = spots.length - 1, last = width - 1; i >= 0; i--, last = spots[i + 1] - 1) spots[i] = Math.min(spots[i], last);
    line.forEach((id, index) => places.set(id, { column: spots[index], row }));
  }
  return places;
}

/** The selected decision on top and its neighbors in rows below. */
function placeAround(records, columns) {
  const [selected, ...neighbors] = records;
  const width = Math.max(1, Math.min(columns, neighbors.length));
  const places = new Map([[selected.id, { column: Math.floor((width - 1) / 2), row: 0 }]]);
  neighbors.forEach((record, index) => places.set(record.id, { column: index % width, row: 1 + Math.floor(index / width) }));
  return places;
}

/** Spread lines that share a gap over parallel lanes. Lines with one end in common share a lane. */
function assignLanes(uses) {
  const gaps = new Map();
  for (const use of uses) {
    const keys = gaps.get(use.gap) || gaps.set(use.gap, new Map()).get(use.gap);
    const span = keys.get(use.key);
    if (!span) keys.set(use.key, { start: use.start, end: use.end });
    else { span.start = Math.min(span.start, use.start); span.end = Math.max(span.end, use.end); }
  }
  for (const keys of gaps.values()) {
    const lanes = [];
    for (const span of [...keys.values()].sort((a, b) => a.start - b.start)) {
      let lane = lanes.findIndex((end) => end < span.start);
      if (lane < 0) lane = lanes.length;
      lanes[lane] = span.end;
      span.lane = lane;
    }
  }
  return (name, key) => gaps.get(name).get(key).lane;
}

/** Turn grid places into card positions and line points, relative to the group. */
function routeGroup(records, edges, places, size) {
  const { card, height, column: columnGap } = size;
  const box = (id) => {
    const { column, row } = places.get(id);
    const x = columnGap + column * (card + columnGap), y = row * (height + gap.row);
    return { id, column, row, x, y, center: x + card / 2, middle: y + height / 2, right: x + card, bottom: y + height };
  };
  const degree = new Map();
  for (const edge of edges) for (const id of [edge.from, edge.to]) degree.set(id, (degree.get(id) || 0) + 1);

  const uses = [];
  const plans = edges.map((edge) => {
    const end = degree.get(edge.from) > degree.get(edge.to) ? edge.from : edge.to;
    const start = end === edge.from ? edge.to : edge.from;
    const plan = { edge, a: box(start), b: box(end), key: `${end} ${edge.relation}` };
    const { a, b, key } = plan;
    const distance = Math.abs(a.row - b.row);
    if (!distance) plan.channel = Math.abs(a.column - b.column) === 1 ? null : `row ${a.row}`;
    else if (distance === 1) plan.channel = a.column === b.column ? null : `row ${Math.min(a.row, b.row)}`;
    else {
      plan.gutter = `column ${a.column}`;
      plan.channel = a.column === b.column ? null : `row ${a.row < b.row ? b.row - 1 : b.row}`;
      uses.push({ gap: plan.gutter, key, start: Math.min(a.middle, b.middle), end: Math.max(a.middle, b.middle) });
    }
    if (plan.channel) uses.push({ gap: plan.channel, key, start: Math.min(a.x, b.x), end: Math.max(a.right, b.right) });
    return plan;
  });
  const lane = assignLanes(uses);

  const lines = plans.map(({ edge, a, b, key, channel, gutter }) => {
    const offset = relationOffset[edge.relation];
    const slide = offset * .6;
    const channelY = channel && Number(channel.slice(4)) * (height + gap.row) + height + 15 + lane(channel, key) % 3 * 7;
    const gutterX = gutter && a.x - 12 - lane(gutter, key) % Math.floor((columnGap - 8) / 7) * 7;
    const down = a.row < b.row;
    let points;
    if (gutter && !channel) points = [[a.x, a.middle + slide], [gutterX, a.middle + slide], [gutterX, b.middle + slide], [b.x, b.middle + slide]];
    else if (gutter) points = [[a.x, a.middle + slide], [gutterX, a.middle + slide], [gutterX, channelY], [b.center + offset, channelY], [b.center + offset, down ? b.y : b.bottom]];
    else if (a.row === b.row && !channel) points = [[a.column < b.column ? a.right : a.x, a.middle + slide], [a.column < b.column ? b.x : b.right, b.middle + slide]];
    else if (a.row === b.row) points = [[a.center + offset, a.bottom], [a.center + offset, channelY], [b.center + offset, channelY], [b.center + offset, b.bottom]];
    else {
      const from = [a.center + offset, down ? a.bottom : a.y], to = [b.center + offset, down ? b.y : b.bottom];
      points = channel ? [from, [from[0], channelY], [to[0], channelY], to] : [from, to];
    }
    // Start at the shared end, so the dashes of lines in one lane coincide.
    return { edge, points: points.reverse(), arrow: b.id === edge.to ? "start" : "end" };
  });

  // The space each column needs, so another group can use the room below.
  const columns = [];
  const reserve = (first, last, top, bottom) => {
    for (let column = first; column <= last; column++) {
      const space = columns[column] ||= { top: Infinity, bottom: -Infinity };
      space.top = Math.min(space.top, top);
      space.bottom = Math.max(space.bottom, bottom);
    }
  };
  const nodes = records.map((record) => box(record.id));
  for (const node of nodes) reserve(node.column, node.column, node.y, node.bottom);
  const columnAt = (x) => Math.floor(x / (card + columnGap));
  for (const { points } of lines) for (let i = 1; i < points.length; i++) {
    const [[x1, y1], [x2, y2]] = [points[i - 1], points[i]];
    reserve(columnAt(Math.min(x1, x2)), columnAt(Math.max(x1, x2) - 1), Math.min(y1, y2), Math.max(y1, y2));
  }
  return { nodes, lines, columns };
}

/**
 * Lay out groups of connected records in the given width.
 * With `around`, the first record of the only group is the selected one.
 */
function layoutMap({ groups, edgesOf, width, height, around }) {
  const columnGap = width < 480 ? 30 : 42;
  const columns = Math.max(1, Math.floor((width - gap.edge) / (cardWidth.min + columnGap)));
  const card = Math.min(columns === 1 ? cardWidth.alone : cardWidth.max, Math.floor((width - gap.edge) / columns) - columnGap);
  const size = { card, height, column: columnGap };
  const skyline = Array(columns).fill(gap.edge);
  const nodes = [], lines = [];
  let used = 0;
  for (const records of groups) {
    const edges = edgesOf(records);
    const places = around ? placeAround(records, columns) : placeGroup(records, edges, columns);
    const group = routeGroup(records, edges, places, size);
    let best = { y: Infinity, column: 0 };
    for (let column = 0; column + group.columns.length <= columns; column++) {
      const y = Math.max(...group.columns.map((space, index) => skyline[column + index] - space.top));
      if (y < best.y) best = { y, column };
    }
    const x = best.column * (card + columnGap);
    group.columns.forEach((space, index) => { skyline[best.column + index] = best.y + space.bottom + gap.group; });
    used = Math.max(used, best.column + group.columns.length);
    for (const node of group.nodes) nodes.push({ id: node.id, x: node.x + x, y: node.y + best.y });
    for (const line of group.lines) lines.push({ ...line, points: line.points.map(([px, py]) => [px + x, py + best.y]) });
  }
  return { nodes, lines, card, width: used * (card + columnGap) + gap.edge, height: Math.max(...skyline) - gap.group + gap.edge };
}

/** An SVG path through the points, with rounded corners. */
function linePath(points) {
  const [first, ...rest] = points;
  let path = `M ${first[0]} ${first[1]}`;
  rest.forEach(([x, y], index) => {
    const next = rest[index + 1];
    if (!next) { path += ` L ${x} ${y}`; return; }
    const [px, py] = points[index];
    const before = Math.hypot(x - px, y - py), after = Math.hypot(next[0] - x, next[1] - y);
    const radius = Math.min(8, before / 2, after / 2);
    if (!radius) return;
    path += ` L ${x + (px - x) / before * radius} ${y + (py - y) / before * radius} Q ${x} ${y} ${x + (next[0] - x) / after * radius} ${y + (next[1] - y) / after * radius}`;
  });
  return path;
}
