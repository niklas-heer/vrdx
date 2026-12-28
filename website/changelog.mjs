// The release notes use a small Markdown subset. Fail on unfamiliar structure
// rather than silently dropping a release or attaching a fix to the wrong one.
export function parseChangelog(source, version) {
  const releases = [];
  let release, group;
  const lines = source.trim().split(/\r?\n/);
  if (lines[0].trimEnd() !== "# Changelog") throw Error("CHANGELOG.md: expected # Changelog");
  for (const [i, raw] of lines.entries()) {
    const fail = (why) => { throw Error(`CHANGELOG.md:${i + 1}: ${why}`); };
    const line = raw.trimEnd();
    if (!i || !line) continue;
    const heading = /^## (\d+\.\d+\.\d+) - (\d{4}-\d{2}-\d{2})$/.exec(line);
    if (heading || line === "## Unreleased") {
      const [, number, date] = heading ?? [];
      if (number) {
        const time = Date.parse(date);
        if (!Number.isFinite(time) || new Date(time).toISOString().slice(0, 10) !== date)
          fail(`invalid date ${date}`);
        if (release?.number && number.localeCompare(release.number, "en", { numeric: true }) >= 0)
          fail("expected unique versions, newest first");
      } else if (release) fail("Unreleased must come first");
      release = { number, date, summary: "", groups: [], id: number ? "v" + number : "unreleased" };
      releases.push(release);
      group = null;
      continue;
    }
    const category = /^### (Added|Changed|Fixed|Security|Removed)$/.exec(line);
    if (category && release) {
      if (release.groups.some((g) => g.title === category[1])) fail("duplicate group");
      group = { title: category[1], items: [] };
      release.groups.push(group);
    } else if (line.startsWith("#")) {
      fail(`unexpected heading "${line}", expected ## x.y.z - YYYY-MM-DD or a change group`);
    } else if (line.startsWith("- ") && group) {
      group.items.push(line.slice(2));
    } else if (/^\s+(?:[-*+]|\d+[.)])\s/.test(line)) {
      fail("nested lists are unsupported, use one top-level bullet per change");
    } else if (/^  \S/.test(line) && group?.items.length) {
      group.items[group.items.length - 1] += " " + line.trim();
    } else if (group || /^[-*+]\s/.test(line)) {
      fail("expected a grouped change starting with '- '");
    } else if (release) {
      release.summary = (release.summary + " " + line).trim();
    }
  }
  for (const { number, id, summary, groups } of releases) {
    if (number && !summary) throw Error(`CHANGELOG.md: missing summary for ${id}`);
    if (((number || summary) && !groups.length) || groups.some((g) => !g.items.length))
      throw Error(`CHANGELOG.md: missing changes for ${id}`);
  }
  const newest = releases.find((r) => r.number);
  if (!newest) throw Error("CHANGELOG.md: no releases found");
  if (newest.number !== version)
    throw Error(`CHANGELOG.md: newest release ${newest.number} differs from Cargo.toml ${version}`);
  return releases.filter((r) => r.groups.length);
}

export function escapeHtml(text) {
  return text.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;").replaceAll("'", "&#39;");
}

function linkEnd(text, start) {
  let depth = 1;
  for (let i = start; i < text.length; i++) {
    if (/\s/.test(text[i])) return -1;
    if (text[i] === "(") depth++;
    if (text[i] === ")" && --depth === 0) return i;
  }
  return -1;
}

function inline(text, allowLinks = true) {
  const token = /`([^`]+)`|\*\*([^*]+)\*\*|\*([^*]+)\*|\[([^\]]+)\]\(https:\/\//g;
  let result = "", offset = 0;
  let match;
  while ((match = token.exec(text))) {
    const [, code, bold, italic, label] = match;
    result += escapeHtml(text.slice(offset, match.index));
    if (label && allowLinks) {
      const end = linkEnd(text, token.lastIndex);
      if (end > token.lastIndex) {
        const href = text.slice(token.lastIndex - "https://".length, end);
        const counter = href.startsWith("https://github.com/") ? ' data-count="github"' : "";
        result += `<a href="${escapeHtml(href)}"${counter}>${inline(label, false)}</a>`;
        token.lastIndex = end + 1;
      } else result += escapeHtml(match[0]);
    } else if (code) result += `<code>${escapeHtml(code)}</code>`;
    else if (bold) result += `<strong>${escapeHtml(bold)}</strong>`;
    else if (italic) result += `<em>${escapeHtml(italic)}</em>`;
    else result += escapeHtml(match[0]);
    offset = token.lastIndex;
  }
  return result + escapeHtml(text.slice(offset));
}

export function renderChangelog(releases) {
  const latest = releases.find((r) => r.number);
  const links = [], articles = [];
  for (const release of releases) {
    const { id, number, date, summary, groups } = release;
    const label = number ? id : "Unreleased";
    const feature = groups.some((group) => group.title === "Added");
    const kind = !number ? "pending" : feature || release === latest ? "major" : "patch";
    links.push(`<a href="#${id}" class="${kind}">${label}</a>`);
    const stamp = date && new Date(date).toLocaleDateString("en-US", {
      day: "numeric", month: "short", year: "numeric", timeZone: "UTC",
    });
    articles.push(`
      <article id="${id}" class="release ${kind}">
        <header>
          <h2><a href="#${id}" aria-label="${label} permalink">${label}</a></h2>
          ${release === latest ? '<span class="latest">Latest</span>' : ""}
          ${number ? "" : '<span class="pending-note">Pending release</span>'}
          ${date ? `<time datetime="${date}">${stamp}</time>
          <a class="download" href="https://github.com/niklas-heer/vrdx/releases/tag/${id}" data-count="github">GitHub release ↗</a>` : ""}
        </header>
        ${summary ? `<p>${inline(summary)}</p>` : ""}
        ${groups.map(({ title, items }) => `<section><h3>${title}</h3>
          <ul>${items.map((item) => `<li>${inline(item)}</li>`).join("")}</ul></section>`).join("")}
      </article>`);
  }
  return `<div class="log-head"><div class="wrap"><h1>Changelog</h1>
    <p>What changed in each vrdx release.</p>
    <svg class="route" viewBox="0 0 510 210" fill="none" stroke="currentColor" aria-hidden="true">
      <path d="M151 123C190 124 236 195 296 112" stroke-dasharray="6 7" stroke-width="2.5"/>
      <path d="M22 182C91 196 72 110 151 123S229 49 296 112S361 24 456 44" stroke-width="4" pathLength="1"/>
      <g stroke-width="3">
        <circle cx="22" cy="182" r="7"/><circle cx="151" cy="123" r="8"/>
        <circle cx="296" cy="112" r="8"/><circle cx="456" cy="44" r="13"/>
      </g>
      <circle cx="456" cy="44" r="6" fill="currentColor"/>
    </svg></div></div>
    <div class="wrap history"><nav id="versions" aria-label="Versions"><strong>Versions</strong>${links.join("")}</nav>
    <div>${articles.join("")}</div></div>`;
}
