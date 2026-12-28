// Browser checks for the local dashboard. Build vrdx first, then run
//   node web/browser.test.cjs [part of a check's name]
// Every check runs in Chromium and WebKit, both at the same time.
// VRDX_TEST_BINARY selects another binary. Playwright and axe-core come from
// website/node_modules.
const assert = require("node:assert/strict");
const { spawn } = require("node:child_process");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");

const root = path.join(__dirname, "..");
const website = path.join(root, "website", "node_modules");
const playwright = require(path.join(website, "playwright"));
const engines = ["chromium", "webkit"];
const engine = process.env.VRDX_TEST_ENGINE;
const axePath = path.join(website, "axe-core", "axe.min.js");
const binary = process.env.VRDX_TEST_BINARY || path.join(root, "target", "debug", process.platform === "win32" ? "vrdx.exe" : "vrdx");
const temporary = fs.mkdtempSync(path.join(fs.realpathSync(os.tmpdir()), "vrdx-browser-"));
const processes = [];
function cleanUp() {
  for (const child of processes) child.kill();
  fs.rmSync(temporary, { recursive: true, force: true });
}
// Leave nothing behind, also after a crash or Ctrl+C.
process.on("exit", cleanUp);
for (const signal of ["SIGINT", "SIGTERM", "SIGHUP"]) process.on(signal, () => process.exit(1));

// --- Fixtures ----------------------------------------------------------------

const id = (number) => `01K0000000ABCDEFGH${String(number).padStart(8, "0")}`;
const longText = "\n\nA paragraph that gives the reader something to scroll through. ".repeat(40);
function write(directory, number, options = {}) {
  const { title = `Decision ${number}`, status = "accepted", tags = [], links = "", body = `## Decision\n\nText ${number}.` } = options;
  const date = new Date(Date.UTC(2024, 0, number)).toISOString().slice(0, 10);
  fs.writeFileSync(path.join(directory, `r${number}.md`), `+++\nschema_version = 1\nid = "${id(number)}"\ntitle = ${JSON.stringify(title)}\ndate = "${date}"\nstatus = "${status}"\ntags = ${JSON.stringify(tags)}\n${links}+++\n\n${body}\n`);
}
function collection(name, fill) {
  const directory = path.join(temporary, name, "decisions");
  fs.mkdirSync(directory, { recursive: true });
  fill(directory);
  return directory;
}
const markdown = [
  "## Decision\n\nUse *italic*, ~~gone~~ and \\*plain\\*. See [the second](./r2.md), [other](./other.md), [web](https://example.com/a_(b)), [bad](javascript:alert(1)) and ![diagram](https://example.com/x.png).",
  "| Option | Cost |\n| --- | ---: |\n| Redis | 10 |",
  "- One wraps\n  over two lines\n  - Nested\n- [x] Done\n- [ ] Open",
  "1. First\n\n   ```sh\n   vrdx list\n   ```\n\n2. Second",
  "> Two\n> lines",
  `~~~\n# not a heading ${"wide ".repeat(60)}\n~~~`,
  "---\n\n<script>window.hacked = true</script>\n\n<b>raw</b> <img src=x onerror=\"window.hacked = true\">",
].join("\n\n");
/** Six decisions: a chain of three, a pair, and one on its own. */
function fillSmall(directory) {
  write(directory, 1, { title: "Oldest", status: "superseded", tags: ["storage"], body: `## Decision\n\nOld.${longText}` });
  write(directory, 2, { title: "Middle", status: "superseded", tags: ["storage", "api"], links: `supersedes = ["${id(1)}"]\n`, body: `## Decision\n\nMiddle.${longText}` });
  write(directory, 3, { title: "Newest", tags: ["storage"], links: `supersedes = ["${id(2)}"]\n`, body: `## Decision\n\nNew.${longText}` });
  write(directory, 4, { title: "Database", tags: ["api"] });
  write(directory, 5, { title: "Tracing", status: "proposed", tags: ["metrics"], links: `related_to = ["${id(4)}"]\n` });
  write(directory, 6, { title: "Alone", status: "rejected", tags: ["api"], body: markdown });
}
/** 240 decisions in chains of eight. Forty more depend on number 240. */
function fillLarge(directory) {
  for (let number = 1; number <= 240; number++) {
    const first = number <= 30, last = number > 210;
    write(directory, number, { status: last ? "accepted" : "superseded", tags: [`topic ${number % 12}`], links: first ? "" : `supersedes = ["${id(number - 30)}"]\n` });
  }
  for (let number = 241; number <= 280; number++) write(directory, number, { status: "proposed", links: `depends_on = ["${id(240)}"]\n` });
}

async function serve(directory, options = {}) {
  const child = spawn(binary, ["--dir", directory, "dashboard", "--port", "0", "--json"], { stdio: ["ignore", "pipe", "inherit"], ...options });
  processes.push(child);
  const line = await new Promise((resolve, reject) => {
    child.once("error", reject);
    child.once("exit", () => reject(new Error("vrdx stopped before it was ready")));
    child.stdout.once("data", (data) => resolve(String(data)));
  });
  return { url: JSON.parse(line).data.url, stop: () => new Promise((resolve) => { child.once("exit", resolve); child.kill(); }) };
}

// --- Helpers -----------------------------------------------------------------

let browser;
async function open(server, { hash = "", width = 1280, height = 800, theme = "light", expectErrors = false, ...options } = {}) {
  const context = await browser.newContext({ viewport: { width, height }, colorScheme: theme, reducedMotion: "reduce", ...options });
  const page = await context.newPage();
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()));
  page.on("request", (request) => assert.ok(request.url().startsWith(server.url), `Unexpected request: ${request.url()}`));
  page.done = async () => { if (!expectErrors) assert.deepEqual(errors, []); await context.close(); };
  await page.goto(`${server.url}/${hash}`);
  await page.waitForFunction(() => document.querySelector("#sync-status").textContent.startsWith("Synced"));
  return page;
}
const node = (page, number) => page.locator(`.graph-node[data-id="${id(number)}"]`);
const focused = (page) => page.evaluate(() => {
  const active = document.activeElement;
  return active.dataset.key || active.id || active.tagName;
});
const refresh = async (page) => {
  const answer = page.waitForResponse((response) => response.url().endsWith("/api/graph"));
  await page.evaluate(() => document.dispatchEvent(new Event("visibilitychange")));
  await answer;
  await page.waitForTimeout(150);
};
const hash = (page) => page.evaluate(() => location.hash);
const card = (page, number) => page.locator(`#records [data-key="${id(number)}"]`);
const recordTitle = (page) => page.evaluate(() => document.querySelector("#detail").open ? document.querySelector("#detail-title").textContent : null);
const readerText = (page, text) => page.locator("#graph-selection .markdown", { hasText: text }).waitFor();
/** Lines behind unrelated cards, overlapping cards and sideways scroll. */
const mapProblems = (page) => page.evaluate(() => {
  const cards = [...document.querySelectorAll("#graph-nodes .graph-node")].map((card) => ({ id: card.dataset.id, left: card.offsetLeft, top: card.offsetTop, right: card.offsetLeft + card.offsetWidth, bottom: card.offsetTop + card.offsetHeight }));
  let behind = 0, overlaps = 0;
  cards.forEach((a, index) => { for (const b of cards.slice(index + 1)) if (a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom) overlaps++; });
  for (const line of document.querySelectorAll(".graph-edge")) {
    const others = cards.filter((card) => card.id !== line.dataset.from && card.id !== line.dataset.to);
    for (let at = 0; at <= line.getTotalLength(); at += 5) {
      const { x, y } = line.getPointAtLength(at);
      if (others.some((card) => x > card.left && x < card.right && y > card.top && y < card.bottom)) { behind++; break; }
    }
  }
  const pane = document.querySelector("#graph-scroll");
  return { behind, overlaps, mapScrolls: pane.scrollWidth > pane.clientWidth, pageScrolls: document.documentElement.scrollWidth > innerWidth };
});
const noProblems = { behind: 0, overlaps: 0, mapScrolls: false, pageScrolls: false };

// --- Checks ------------------------------------------------------------------

const checks = {
  async "Markdown renders safely and completely"({ small }) {
    const page = await open(small, { hash: `#${id(6)}` });
    const body = page.locator("#detail .markdown");
    await body.locator("table").waitFor();
    assert.equal(await body.locator("em").textContent(), "italic");
    assert.equal(await body.locator("del").textContent(), "gone");
    assert.equal(await body.locator("td").nth(1).evaluate((cell) => getComputedStyle(cell).textAlign), "right");
    assert.equal(await body.locator("ul ul li").textContent(), "Nested");
    assert.deepEqual(await body.locator(".task").evaluateAll((tasks) => tasks.map((task) => task.getAttribute("aria-label"))), ["Done:", "Open:"]);
    assert.equal(await body.locator("ol > li").count(), 2);
    assert.equal(await body.locator("ol pre").textContent(), "vrdx list\n");
    assert.equal(await body.locator("blockquote").count(), 1);
    assert.equal(await body.locator("hr").count(), 1);
    assert.equal(await body.locator("h2").count(), 0);
    assert.match(await body.textContent(), /\*plain\*.*other \(\.\/other\.md\).*bad \(javascript:alert\(1\)\)/s);
    assert.match(await body.textContent(), /<script>window\.hacked = true<\/script>/);
    assert.equal(await body.locator("script, img, b").count(), 0);
    assert.equal(await page.evaluate(() => window.hacked), undefined);
    assert.deepEqual(await body.locator("a").evaluateAll((links) => links.map((link) => [link.textContent, link.getAttribute("href"), link.rel])), [
      ["the second", `#${id(2)}`, ""],
      ["web", "https://example.com/a_(b)", "noopener noreferrer"],
      ["Image: diagram", "https://example.com/x.png", "noopener noreferrer"],
    ]);
    // Wide code scrolls on its own and the keyboard can reach it.
    assert.equal(await body.locator("pre").last().getAttribute("tabindex"), "0");
    await body.locator("a").first().click();
    assert.equal(await recordTitle(page), "Middle");
    await page.done();
  },

  async "Filters keep keyboard focus"({ small }) {
    const page = await open(small);
    const press = async (selector, key = "Enter") => { await page.locator(selector).focus(); await page.keyboard.press(key); };
    await press('[data-key="accepted"]');
    assert.equal(await focused(page), "accepted");
    assert.equal(await page.textContent("#result-count"), "2 of 6 records");
    await press('[data-key="all"]');
    await press('#tag-filters [data-key="api"]', "Space");
    assert.equal(await focused(page), "api");
    await press('#tag-filters [data-key="storage"]');
    assert.equal(await page.textContent("#result-count"), "1 of 6 records");
    await press('#active-filters [data-key="api"]');
    assert.equal(await focused(page), "storage");
    await page.keyboard.press("Enter");
    assert.equal(await focused(page), "search");
    await page.keyboard.type("no such words");
    await page.locator("#empty button").focus();
    await page.keyboard.press("Enter");
    assert.equal(await focused(page), "search");
    assert.equal(await page.textContent("#result-count"), "6 records");
    await press('#tag-filters [data-key="metrics"]');
    await press("#clear-tags");
    assert.equal(await focused(page), "api");
    await page.done();
  },

  async "Address, Back and Forward follow every step"({ small }) {
    const page = await open(small);
    const steps = [[await hash(page), null]];
    const step = async (action, title) => { await action(); assert.equal(await recordTitle(page), title); steps.push([await hash(page), title]); };
    await step(() => node(page, 3).click(), null);
    assert.equal(steps[1][0], `#map=${id(3)}`);
    assert.match(await page.title(), /^Newest · small$/);
    await step(() => page.locator(".primary-button", { hasText: "Open full record" }).click(), "Newest");
    await step(() => page.locator("#detail .relation", { hasText: "Middle" }).first().click(), "Middle");
    assert.equal(await focused(page), "detail-title");
    await step(() => page.click("#close-detail"), null);
    assert.equal(steps[4][0], `#map=${id(3)}`);
    for (const [address, title] of steps.slice(0, -1).reverse()) {
      await page.goBack();
      assert.deepEqual([await hash(page), await recordTitle(page)], [address, title]);
    }
    for (const [address, title] of steps.slice(1)) {
      await page.goForward();
      assert.deepEqual([await hash(page), await recordTitle(page)], [address, title]);
    }
    assert.equal(await node(page, 3).getAttribute("aria-pressed"), "true");
    await page.click("#cards-view");
    await page.reload();
    await page.locator("#records .card").first().waitFor();
    await page.done();
  },

  async "A missing record is explained"({ small }) {
    for (const address of ["#01AAAAAAAAAAAAAAAAAAAAAAAA", "#map=01AAAAAAAAAAAAAAAAAAAAAAAA"]) {
      const page = await open(small, { hash: address });
      assert.match(await page.textContent("#missing"), /No record with this ID in this collection.*could not read it/s);
      assert.equal(await recordTitle(page), null);
      await page.click("#missing button");
      assert.equal(await page.locator("#missing").isVisible(), false);
      assert.equal(await hash(page), "");
      await page.done();
    }
  },

  async "Changes in other files leave the reader alone"() {
    const directory = collection("reload", fillSmall);
    const server = await serve(directory);
    const page = await open(server, { height: 600 });
    await page.click("#cards-view");
    await page.locator(`#records [data-key="${id(3)}"]`).click();
    await page.locator("#detail .markdown", { hasText: "New." }).waitFor();
    await page.locator('#detail [data-key="copy"]').focus();
    await page.evaluate(() => { document.querySelector("#detail").scrollTop = 300; });
    write(directory, 6, { title: "Alone, but changed" });
    await refresh(page);
    assert.match(await page.textContent("#records"), /Alone, but changed/);
    assert.deepEqual([await page.evaluate(() => document.querySelector("#detail").scrollTop), await focused(page)], [300, "copy"]);
    // A change to the open record shows up without moving the reader.
    write(directory, 3, { title: "Newest", tags: ["storage"], links: `supersedes = ["${id(2)}"]\n`, body: `## Decision\n\nRewritten.${longText}` });
    await refresh(page);
    await page.locator("#detail .markdown", { hasText: "Rewritten." }).waitFor();
    assert.deepEqual([await page.evaluate(() => document.querySelector("#detail").scrollTop), await focused(page)], [300, "copy"]);
    await page.keyboard.press("Escape");
    assert.equal(await focused(page), id(3));

    await page.click("#graph-view");
    await node(page, 3).click();
    await readerText(page, "Rewritten.");
    await page.evaluate(() => { document.querySelector("#graph-selection").scrollTop = 200; });
    write(directory, 6, { title: "Changed again" });
    await refresh(page);
    assert.deepEqual([await page.evaluate(() => document.querySelector("#graph-selection").scrollTop), await focused(page)], [200, id(3)]);
    fs.rmSync(path.join(directory, "r3.md"));
    write(directory, 2, { title: "Middle" });
    await refresh(page);
    assert.match(await page.textContent("#missing"), /no longer in this collection/);
    await page.done();
  },

  async "A late answer never replaces newer content"() {
    const directory = collection("late", fillSmall);
    const page = await open(await serve(directory));
    await page.click("#cards-view");
    // Hold the first answers until the page shows newer ones.
    let release;
    const released = new Promise((resolve) => { release = resolve; });
    const held = [];
    for (const name of ["record", "suggest"]) await page.route(`**/api/${name}?*`, async (route) => {
      const response = await route.fetch();
      held.push(name);
      await released;
      await route.fulfill({ response });
    }, { times: 1 });
    await card(page, 4).click();
    while (held.length < 2) await page.waitForTimeout(10);
    write(directory, 4, { title: "Database", tags: ["api"], body: "Rewritten." });
    write(directory, 6, { title: "Alone", tags: ["other"], body: "Nothing in common." });
    await refresh(page);
    const suggestions = page.locator('#detail [data-part="suggestions"]');
    await page.locator("#detail .markdown", { hasText: "Rewritten." }).waitFor();
    await suggestions.locator(".relation", { hasText: "Middle" }).waitFor();
    const late = ["record", "suggest"].map((name) => page.waitForResponse((response) => response.url().includes(`/api/${name}?`)));
    release();
    await Promise.all(late);
    await page.waitForTimeout(100);
    assert.equal(await page.textContent("#detail .markdown"), "Rewritten.");
    assert.doesNotMatch(await suggestions.textContent(), /Alone/);
    await page.click("#close-detail");
    await card(page, 4).click();
    assert.equal(await page.textContent("#detail .markdown"), "Rewritten.");
    await page.done();
  },

  async "A late failure does not touch newer content"() {
    const directory = collection("late-failure", fillSmall);
    const page = await open(await serve(directory), { expectErrors: true });
    await page.click("#cards-view");
    let fail;
    const failed = new Promise((resolve) => { fail = resolve; });
    let held = false;
    await page.route("**/api/record?*", async (route) => { held = true; await failed; await route.abort(); }, { times: 1 });
    await card(page, 4).click();
    while (!held) await page.waitForTimeout(10);
    write(directory, 4, { title: "Database", tags: ["api"], body: "Rewritten." });
    await refresh(page);
    await page.locator("#detail .markdown", { hasText: "Rewritten." }).waitFor();
    const gone = page.waitForEvent("requestfailed");
    fail();
    await gone;
    await page.waitForTimeout(100);
    assert.equal(await page.isVisible("#connection"), false);
    assert.equal(await page.textContent("#detail .markdown"), "Rewritten.");
    await page.done();
  },

  async "Nothing is loaded again for a decision that was left"() {
    const directory = collection("left", fillSmall);
    const page = await open(await serve(directory), { expectErrors: true });
    fs.renameSync(directory, `${directory}-away`);
    await node(page, 4).click();
    await page.locator("#graph-selection .markdown", { hasText: "could not be loaded" }).waitFor();
    await page.click("#clear-selection");
    fs.renameSync(`${directory}-away`, directory);
    const requests = [];
    page.on("request", (request) => { if (request.url().includes("/api/record")) requests.push(request.url()); });
    await refresh(page);
    await page.waitForTimeout(100);
    assert.deepEqual(requests, []);
    await page.done();
  },

  async "A record that disappears before it loads is explained"() {
    const directory = collection("vanishing", fillSmall);
    const page = await open(await serve(directory), { expectErrors: true });
    const soon = { timeout: 3000 }; // Well before the next regular refresh.
    await page.click("#cards-view");
    fs.rmSync(path.join(directory, "r5.md"));
    await card(page, 5).click();
    await page.locator("#missing", { hasText: "no longer in this collection" }).waitFor(soon);
    assert.equal(await recordTitle(page), null);
    await page.click("#missing button");
    await page.click("#cards-view");

    fs.renameSync(directory, `${directory}-away`);
    await card(page, 3).click();
    await page.locator("#detail .markdown", { hasText: "could not be loaded" }).waitFor(soon);
    await page.locator("#connection", { hasText: "could not read this collection" }).waitFor({ ...soon, state: "attached" });
    // The same files are back, so only the open record has to load again.
    fs.renameSync(`${directory}-away`, directory);
    await refresh(page);
    await page.locator("#detail .markdown", { hasText: "New." }).waitFor(soon);
    await page.locator('#detail [data-part="suggestions"] .relation').first().waitFor(soon);

    // The same holds for a record that was read before and is no longer kept.
    await page.click("#close-detail");
    await page.evaluate(() => contents.clear());
    fs.renameSync(directory, `${directory}-away`);
    await card(page, 3).click();
    await page.locator("#detail .markdown", { hasText: "could not be loaded" }).waitFor(soon);
    await page.done();
  },

  async "Escape twice closes the record and then the selection"({ small }) {
    const page = await open(small);
    const openFull = async () => { await node(page, 3).click(); await page.locator(".primary-button", { hasText: "Open full record" }).click(); };
    await openFull();
    // Press the second Escape after the dialog closed, but before its close event.
    await page.evaluate(() => {
      const observer = new MutationObserver(() => {
        observer.disconnect();
        document.activeElement.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
      });
      observer.observe(document.querySelector("#detail"), { attributeFilter: ["open"] });
    });
    await page.keyboard.press("Escape");
    await page.waitForTimeout(100);
    assert.deepEqual([await recordTitle(page), await hash(page), await focused(page)], [null, "", id(3)]);
    await openFull();
    await page.keyboard.press("Escape");
    await page.keyboard.press("Escape");
    await page.waitForTimeout(100);
    assert.deepEqual([await recordTitle(page), await hash(page), await focused(page)], [null, "", id(3)]);
    await page.done();
  },

  async "Loaded records are dropped when they are gone or too many"() {
    const directory = collection("memory", (target) => { for (let number = 1; number <= 60; number++) write(target, number); });
    const page = await open(await serve(directory));
    const kept = () => page.evaluate(() => [...contents.keys()]);
    await page.evaluate(async (ids) => {
      for (const key of ids) {
        openRecord(key);
        while (!contents.has(key)) await new Promise((resolve) => setTimeout(resolve, 5));
      }
    }, Array.from({ length: 60 }, (_, index) => id(index + 1)));
    const before = await kept();
    assert.ok(before.length <= 50 && before.includes(id(60)), `${before.length} records kept`);
    await page.click("#close-detail");
    fs.rmSync(path.join(directory, "r59.md"));
    await refresh(page);
    assert.equal((await kept()).includes(id(59)), false);
    await page.done();
  },

  async "Resizing keeps focus and rebuilds only for a new width"({ small }) {
    const page = await open(small);
    await node(page, 3).click();
    await readerText(page, "New.");
    await page.evaluate(() => {
      document.querySelector("#graph-selection").scrollTop = 200;
      window.changes = 0;
      new MutationObserver((records) => { window.changes += records.length; }).observe(document.querySelector("#graph-workspace"), { childList: true, subtree: true, attributes: true });
    });
    await page.setViewportSize({ width: 1280, height: 640 });
    await page.waitForTimeout(250);
    assert.equal(await page.evaluate(() => window.changes), 0);
    assert.deepEqual([await page.evaluate(() => document.querySelector("#graph-selection").scrollTop), await focused(page)], [200, id(3)]);
    await page.setViewportSize({ width: 700, height: 640 });
    await page.waitForTimeout(250);
    assert.equal(await focused(page), id(3));
    assert.deepEqual(await mapProblems(page), noProblems);
    await page.done();
  },

  async "The map keeps lines clear at every width"({ small, large }) {
    await Promise.all([small, large].flatMap((server) => [[320, 640], [390, 844], [1280, 800], [1920, 1080]].map(async ([width, height]) => {
      const page = await open(server, { width, height });
      assert.deepEqual(await mapProblems(page), noProblems, `overview at ${width}`);
      const top = await page.locator("#graph-scroll").evaluate((pane) => pane.getBoundingClientRect().top);
      assert.ok(top < (width < 500 ? 400 : 260), `The map starts at ${top} px at ${width}`);
      if (server === small) {
        const tops = await page.evaluate((ids) => ids.map((key) => document.querySelector(`[data-id="${key}"]`).offsetTop), [id(3), id(2), id(1)]);
        assert.ok(tops[0] < tops[1] && tops[1] < tops[2], "A replacement stands above what it replaced");
        assert.equal(await page.locator("#loose .graph-node").textContent().then((text) => text.includes("Alone")), true);
      }
      await page.locator("#graph-nodes .graph-node").nth(1).click();
      assert.deepEqual(await mapProblems(page), noProblems, `selection at ${width}`);
      await page.done();
    })));
  },

  async "Large collections stay bounded and reachable"({ large }) {
    const page = await open(large);
    const shown = () => page.locator(".graph-node").count();
    assert.ok(await shown() <= 225, `${await shown()} cards`);
    assert.match(await page.textContent("#more"), /Showing \d+ of 280 records/);
    await page.locator("#show-more").focus();
    while (await page.locator("#more").isVisible()) await page.keyboard.press("Enter");
    assert.equal(await shown(), 280);
    assert.notEqual(await focused(page), "BODY");
    assert.deepEqual(await mapProblems(page), noProblems);

    // Return to the same place after reading.
    const pane = page.locator("#graph-scroll");
    await node(page, 5).evaluate((card) => card.scrollIntoView({ block: "center" }));
    const before = [await pane.evaluate((element) => element.scrollTop), await page.evaluate(() => scrollY)];
    assert.ok(before[0] > 1000);
    await node(page, 5).click();
    await node(page, 35).click();
    await page.click("#clear-selection");
    assert.deepEqual([await pane.evaluate((element) => element.scrollTop), await page.evaluate(() => scrollY)], before);
    assert.equal(await focused(page), id(5));

    // The hub stays in view above its 41 neighbors.
    await page.fill("#search", "decision 240");
    await page.locator("#result-count", { hasText: "1 of 280 records" }).waitFor();
    await node(page, 240).click();
    const [hub, top] = [await node(page, 240).boundingBox(), (await pane.boundingBox()).y];
    assert.ok(hub.y >= top && hub.y < top + 60 && hub.y + hub.height < 800, `The hub is at ${hub.y}`);
    assert.equal(await page.locator("#graph-nodes .graph-node").count(), 42);
    assert.equal(await page.locator("#graph-nodes .node-caption", { hasText: "Required by · Outside filters" }).count(), 40);
    await page.click("#cards-view");
    await page.click("#graph-view");
    await page.done();

    const linked = await open(large, { hash: `#map=${id(1)}` });
    await linked.click("#clear-selection");
    assert.equal(await focused(linked), id(1));
    await linked.done();
  },

  async "Leaving a linked decision keeps the map bounded"() {
    // Number 300 has no connections, so it comes after all groups.
    const server = await serve(collection("deep", (directory) => { fillLarge(directory); write(directory, 300); }));
    for (const number of [1, 300]) {
      const page = await open(server, { hash: `#map=${id(number)}` });
      const keys = () => page.locator(".graph-node").evaluateAll((nodes) => nodes.map((element) => element.dataset.key));
      await page.click("#clear-selection");
      const shown = await keys();
      assert.ok(shown.length <= 225, `${shown.length} cards`);
      assert.equal(await focused(page), id(number));
      const [box, pane] = [await node(page, number).boundingBox(), await page.locator("#graph-scroll").boundingBox()];
      assert.ok(box.y >= pane.y && box.y + box.height <= pane.y + pane.height && box.y + box.height <= 800, `The card is at ${box.y}`);
      assert.deepEqual(await mapProblems(page), noProblems);
      await page.click("#show-more");
      const more = await keys();
      assert.ok(more.length > shown.length && new Set(more).size === more.length && more.includes(id(number)));
      await page.done();
    }
  },

  async "Highlighting touches one neighborhood"({ small }) {
    const page = await open(small);
    await node(page, 2).hover();
    assert.deepEqual(await page.evaluate(() => [".is-highlighted", ".is-neighbor", ".is-connected"].map((name) => document.querySelectorAll(name).length)), [1, 2, 2]);
    await page.mouse.move(5, 5);
    assert.equal(await page.locator(".is-tracing, .is-highlighted, .is-neighbor").count(), 0);
    await page.keyboard.press("Tab");
    await node(page, 4).focus();
    assert.equal(await page.locator(".is-neighbor").count(), 1);
    await page.done();
  },

  async "A refresh keeps the highlight and updates the connection count"() {
    const directory = collection("connected", fillSmall);
    const server = await serve(directory);
    const page = await open(server);
    await page.keyboard.press("Tab");
    await node(page, 4).focus();
    assert.match(await node(page, 4).getAttribute("aria-label"), /, 1 connection\./);
    write(directory, 7, { links: `depends_on = ["${id(4)}"]\n` });
    await refresh(page);
    await node(page, 7).waitFor();
    assert.equal(await focused(page), id(4));
    assert.match(await node(page, 4).getAttribute("aria-label"), /, 2 connections\./);
    assert.equal(await page.locator(".is-neighbor").count(), 2);
    await page.done();
  },

  async "The collection is named and an empty one shows the first command"({ small, empty }) {
    const page = await open(small);
    assert.equal(await page.textContent("h1"), "small");
    assert.equal(await page.title(), "small · Decisions");
    await page.done();
    const other = await open(empty);
    assert.equal(await other.textContent("#empty code"), 'vrdx new "Use a local cache"');
    await other.done();
  },

  async "Unreadable files are counted and explained"({ invalid }) {
    const page = await open(invalid);
    assert.match(await page.textContent("#notice"), /1 file could not be read and is not shown\./);
    const message = page.locator(".finding-message");
    assert.match(await message.textContent(), /\n.*\|/);
    assert.equal(await message.evaluate((element) => getComputedStyle(element).whiteSpace), "pre-wrap");
    assert.match(await page.textContent(".finding-hint"), /Fix the named metadata field/);
    await page.done();
  },

  async "A stopped server is reported"() {
    const server = await serve(collection("stopped", fillSmall));
    const page = await open(server, { expectErrors: true });
    const color = () => page.locator(".live-dot").evaluate((dot) => getComputedStyle(dot).backgroundColor);
    const online = await color();
    await server.stop();
    await page.click("#refresh");
    await page.locator("#connection").waitFor();
    assert.match(await page.textContent("#connection"), /The dashboard is not responding.*vrdx dashboard is still running.*last version it read/s);
    assert.equal(await page.textContent("#sync-status"), "Not responding");
    assert.notEqual(await color(), online);
    assert.equal(await page.locator(".graph-node").count(), 6);
    await page.done();
  },

  async "A dark page never starts light"({ small }) {
    const context = await browser.newContext({ colorScheme: "dark" });
    const page = await context.newPage();
    await page.route("**/app.js", () => {});
    await page.goto(small.url, { waitUntil: "commit" });
    await page.waitForFunction(() => getComputedStyle(document.documentElement).backgroundColor === "rgb(22, 30, 27)");
    await context.close();
  },

  async "Printing shows the whole open record"({ small }) {
    for (const selected of [true, false]) {
      const page = await open(small, { theme: "dark" });
      await node(page, 3).click();
      await readerText(page, "New.");
      if (!selected) await page.locator(".primary-button", { hasText: "Open full record" }).click();
      const pane = page.locator(selected ? "#graph-selection" : "#detail");
      await pane.locator(".markdown", { hasText: "New." }).waitFor();
      await page.emulateMedia({ media: "print" });
      assert.deepEqual(await pane.evaluate((element) => [element.scrollHeight <= element.clientHeight + 1, getComputedStyle(element).overflowY, getComputedStyle(document.documentElement).backgroundColor]), [true, "visible", "rgb(255, 255, 255)"]);
      for (const hidden of [".sidebar", ".skip-link", "#graph-scroll", ".controls"]) assert.equal(await page.locator(hidden).isVisible(), false, hidden);
      // Only Chromium can write a PDF in Playwright.
      if (engine === "chromium") {
        const pdf = await page.pdf({ format: "A5" });
        const pages = pdf.toString("latin1").match(/\/Type \/Page\b/g).length;
        assert.ok(pages > 1, `${pages} pages`);
      }
      await page.done();
    }
  },

  async "Printing a selected record leaves out page messages"({ invalid }) {
    const page = await open(invalid);
    await node(page, 3).click();
    await readerText(page, "New.");
    await page.evaluate(() => { for (const name of ["connection", "missing", "notice"]) document.getElementById(name).hidden = false; });
    await page.emulateMedia({ media: "print" });
    for (const name of ["#connection", "#missing", "#notice"]) assert.equal(await page.locator(name).isVisible(), false, name);
    assert.equal(await page.locator("#graph-selection .detail-warning").isVisible(), true);
    // The list is printed as a whole, also when a decision is still selected on the map.
    await page.emulateMedia({ media: "screen" });
    await page.click("#cards-view");
    await page.emulateMedia({ media: "print" });
    assert.equal(await page.locator("h1").isVisible(), true);
    await page.done();
  },

  async "The status never covers the logo"({ small }) {
    const page = await open(small);
    for (const width of [320, 360, 375, 381, 390, 410, 860]) {
      await page.setViewportSize({ width, height: 700 });
      for (const text of ["Synced 10:48 AM", "Not up to date", "Not responding"]) {
        const [logo, status] = await page.evaluate((value) => {
          document.documentElement.classList.toggle("is-offline", !value.startsWith("Synced"));
          document.querySelector("#sync-status").textContent = value;
          return [document.querySelector(".brand").getBoundingClientRect().right, document.querySelector(".sync").getBoundingClientRect().left];
        }, text);
        assert.ok(logo + 6 <= status, `${text} at ${width} px: the logo ends at ${logo}, the status starts at ${status}`);
      }
      // The name gives way only where it does not fit. A scrollbar can take 20 px.
      if (width === 320 || width >= 410) assert.equal(await page.locator(".brand > span").isVisible(), width > 320, `name at ${width} px`);
    }
    await page.done();
  },

  async "Text and touch targets are large enough"({ small }) {
    const page = await open(small, { width: 390, height: 844 });
    const measure = () => page.evaluate(() => {
      const visible = (element) => element.checkVisibility() && element.getBoundingClientRect().height > 1;
      const texts = [...document.querySelectorAll("body *")].filter((element) => visible(element) && [...element.childNodes].some((child) => child.nodeType === 3 && child.data.trim()));
      return {
        small: texts.filter((element) => parseFloat(getComputedStyle(element).fontSize) < 12).map((element) => element.className || element.tagName),
        targets: [...document.querySelectorAll("button, select, summary, .brand")].filter((element) => visible(element) && element.getBoundingClientRect().height < 32).map((element) => element.textContent),
      };
    });
    assert.deepEqual(await measure(), { small: [], targets: [] });
    await node(page, 3).click();
    await readerText(page, "New.");
    assert.deepEqual(await measure(), { small: [], targets: [] });
    assert.ok(await page.locator("#graph-selection .markdown").evaluate((element) => parseFloat(getComputedStyle(element).fontSize)) >= 15);
    await page.done();
  },

  async "axe finds no problems in either theme"({ small, invalid, empty }) {
    const views = {
      map: async () => {},
      hover: (page) => node(page, 2).hover(),
      selected: async (page) => { await node(page, 3).click(); await readerText(page, "New."); },
      records: async (page) => { await page.click('#tag-filters [data-key="api"]'); await page.click("#cards-view"); },
      record: async (page) => { await page.goto(`${small.url}/#${id(6)}`); await page.locator("#detail table").waitFor(); await page.locator("#detail .relation").first().waitFor(); },
      missing: (page) => page.goto(`${small.url}/#map=${id(99)}`),
    };
    const runs = ["light", "dark"].flatMap((theme) => [1280, 390].flatMap((width) => [
      ...Object.entries(views).map(([name, prepare]) => ({ name, server: small, prepare, theme, width })),
      { name: "invalid", server: invalid, theme, width },
      { name: "empty", server: empty, theme, width },
    ]));
    const work = async () => {
      for (let run = runs.shift(); run; run = runs.shift()) {
        const page = await open(run.server, { theme: run.theme, width: run.width, bypassCSP: true });
        await run.prepare?.(page);
        await page.addScriptTag({ path: axePath });
        const violations = await page.evaluate(async () => (await axe.run()).violations.map((violation) => `${violation.id}: ${violation.nodes.map((element) => element.target.join(" ")).slice(0, 4).join(", ")}`));
        assert.deepEqual(violations, [], `${run.name}, ${run.theme}, ${run.width} px`);
        await page.done();
      }
    };
    await Promise.all(Array.from({ length: 4 }, work));
  },
};

async function run() {
  // Playwright hides scrollbars in Chromium. Many readers have ones that take up space.
  browser = await playwright[engine].launch(engine === "chromium" ? { ignoreDefaultArgs: ["--hide-scrollbars"] } : {});
  const empty = collection("empty", () => {});
  const [small, large, invalid, nothing] = await Promise.all([
    serve(collection("small", fillSmall)),
    serve(collection("large", fillLarge)),
    serve(collection("invalid", (directory) => { fillSmall(directory); fs.writeFileSync(path.join(directory, "broken.md"), '+++\nschema_version = 1\ntitle = "Broken\n+++\n'); })),
    serve(empty, { cwd: path.dirname(empty) }),
  ]);
  const only = process.argv[2]?.toLowerCase() || "";
  const waiting = Object.entries(checks).filter(([name]) => name.toLowerCase().includes(only));
  assert.ok(waiting.length, `No check matches "${only}"`);
  let failed = 0;
  // Each check has its own pages, so a few can run side by side.
  const work = async () => {
    for (let next = waiting.shift(); next; next = waiting.shift()) {
      const [name, check] = next;
      const start = Date.now();
      try {
        await check({ small, large, invalid, empty: nothing });
        console.log(`ok   ${engine}: ${name} (${Date.now() - start} ms)`);
      } catch (error) {
        failed++;
        console.log(`FAIL ${engine}: ${name}\n${error.stack}`);
      }
    }
  };
  await Promise.all([work(), work(), work()]);
  if (failed) throw new Error(`${failed} checks failed`);
}
/** Start one process per browser, so that both have their own files and servers. */
async function runAll() {
  assert.ok(fs.existsSync(binary), `Build vrdx first: ${binary} does not exist`);
  const codes = await Promise.all(engines.map((name) => new Promise((resolve, reject) => {
    const child = spawn(process.execPath, process.argv.slice(1), { env: { ...process.env, VRDX_TEST_ENGINE: name }, stdio: "inherit" });
    processes.push(child);
    child.once("error", reject);
    child.once("exit", (code) => resolve(code));
  })));
  if (codes.some((code) => code !== 0)) throw new Error("Dashboard checks failed.");
  console.log(`All dashboard checks passed in ${engines.join(" and ")}.`);
}

(engine ? run() : runAll()).catch((error) => {
  console.error(engine ? `${engine}: ${error.message}` : error.message);
  process.exitCode = 1;
}).finally(async () => {
  await browser?.close();
  cleanUp(); // Running servers would keep this process alive.
});
