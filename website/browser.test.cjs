// Run after 'mise run site'. Pass --live to check the deployed site, or
// --shots DIR to save screenshots of the local one.
const assert = require("node:assert/strict");
const fs = require("node:fs");
const path = require("node:path");
const { chromium, webkit } = require("playwright");

const origin = "https://vrdx.nheer.io";
const root = path.join(__dirname, "../dist/website");
const live = process.argv.includes("--live");
const shots = process.argv.includes("--shots") ? process.argv[process.argv.indexOf("--shots") + 1] : null;
const types = {
  ".html": "text/html; charset=utf-8",
  ".css": "text/css; charset=utf-8",
  ".js": "text/javascript; charset=utf-8",
  ".woff2": "font/woff2",
  ".webp": "image/webp",
  ".svg": "image/svg+xml",
  ".png": "image/png",
  ".mp4": "video/mp4",
};

async function open(browser, options = {}, address = "/") {
  const context = await browser.newContext({ reducedMotion: "reduce", ...options });
  const page = await context.newPage();
  page.errors = [];
  page.on("pageerror", (e) => page.errors.push(e.message));
  page.on("console", (m) => m.type() === "error" && page.errors.push(m.text()));
  page.on("request", (r) => {
    const url = new URL(r.url());
    assert.equal(url.origin, origin, `Unexpected external request: ${r.url()}`);
    assert.ok(!url.pathname.startsWith("/_events/"), "Browser tests must never send live counts");
  });

  if (!live) {
    const policy = fs.readFileSync(path.join(root, "_headers"), "utf8").match(/Content-Security-Policy: (.*)/)[1];
    await page.route(origin + "/**", (route) => {
      const name = new URL(route.request().url()).pathname;
      const file = path.join(root, name === "/" ? "index.html" : name === "/changelog" ? "changelog.html" : name);
      if (!fs.existsSync(file)) {
        return route.fulfill({
          status: 404,
          body: fs.readFileSync(path.join(root, "404.html")),
          headers: { "content-type": types[".html"], "content-security-policy": policy },
        });
      }
      const data = fs.readFileSync(file);
      const ext = path.extname(file);
      const range = route.request().headers()["range"];
      if (ext === ".mp4" && range) {
        const match = /^bytes=(\d+)-(\d*)$/.exec(range);
        if (match) {
          const start = Number(match[1]);
          const end = match[2] ? Math.min(Number(match[2]), data.length - 1) : data.length - 1;
          return route.fulfill({
            status: 206,
            body: data.subarray(start, end + 1),
            headers: {
              "content-type": types[ext],
              "content-range": `bytes ${start}-${end}/${data.length}`,
              "accept-ranges": "bytes",
              "content-security-policy": policy,
            },
          });
        }
      }
      return route.fulfill({
        status: 200,
        body: data,
        headers: {
          "content-type": types[ext] || "application/octet-stream",
          "accept-ranges": "bytes",
          "content-security-policy": policy,
        },
      });
    });
  }

  if (options.before) await page.addInitScript(options.before, options.argument);
  const response = await page.goto(origin + address);
  assert.equal(response.status(), 200);
  if (!address.startsWith("/changelog") && options.javaScriptEnabled !== false)
    await page.waitForSelector("#graph .graph-node");
  await page.evaluate(() => document.fonts.ready);
  return page;
}

async function close(page) {
  assert.deepEqual(page.errors, []);
  await page.context().close();
}

const shot = async (page, name, options) =>
  shots && !name.startsWith("safari") && page.screenshot({ path: path.join(shots, name + ".png"), ...options });

async function desktop(browser) {
  const page = await open(browser, { viewport: { width: 1440, height: 900 } }, "/#demo");

  // Starts on the superseded 2025 Redis decision.
  assert.equal(await page.textContent("#inspector-title"), "Store sessions in Redis");
  await page.focus("#follow-next");
  for (const key of ["Escape", "ArrowDown", "ArrowRight", "j", "k"])
    await page.keyboard.press(key);
  assert.equal(await page.evaluate(() => document.activeElement.id), "follow-next");
  assert.equal(await page.textContent("#inspector-title"), "Store sessions in Redis");
  assert.equal(await page.locator("#graph .graph-node").count(), 7);
  assert.equal(await page.locator("#chain-steps li").count(), 3);
  await shot(page, "desktop-1");

  // Follow the 3-step replacement chain to the current accepted policy.
  await page.click("#follow-next");
  assert.equal(await page.textContent("#inspector-title"), "Sign sessions into cookies");
  await page.click("#follow-next");
  assert.equal(
    await page.textContent("#inspector-title"),
    "Split short-lived tokens and revocable sessions",
  );
  assert.match(await page.textContent("#chain-actions"), /Current accepted policy/);
  await shot(page, "desktop-2");

  // Inspect actual source Markdown for the current accepted decision.
  await page.click("#tab-source");
  assert.equal(await page.isVisible("#panel-source"), true);
  const raw = await page.textContent("#source-code");
  assert.match(raw, /\+\+\+/);
  assert.match(raw, /id = "01KP8N2M407VWC6RBY9FJ3K8XD"/);
  assert.match(raw, /supersedes = \["01K9W4B8T0Q7ZH4NDM8XK2TR6V"\]/);
  assert.match(raw, /depends_on = \["01JY1NHEY08PZC4TQN6HWJ2RKY"\]/);
  await shot(page, "desktop-3");

  // Keyboard shortcuts: toggle source, step back in chain, move in graph, search and clear.
  await page.focus("#map-canvas");
  await page.keyboard.press("s");
  assert.equal(await page.isVisible("#panel-decision"), true);
  // Focus inside the panel that disappears moves to the tab of the new one.
  await page.locator("#panel-decision button:visible").first().focus();
  await page.keyboard.press("s");
  assert.equal(await page.evaluate(() => document.activeElement.id), "tab-source");
  await page.keyboard.press("s");
  assert.equal(await page.evaluate(() => document.activeElement.id), "tab-source");
  await page.focus("#map-canvas");
  await page.keyboard.press("f");
  assert.equal(await page.textContent("#inspector-title"), "Sign sessions into cookies");
  await page.keyboard.press("j");
  const movedTitle = await page.textContent("#inspector-title");
  assert.notEqual(movedTitle, "Sign sessions into cookies");

  await page.keyboard.press("/");
  assert.equal(await page.evaluate(() => document.activeElement.id), "search");
  await page.keyboard.type("postgres");
  assert.ok((await page.locator("#graph .graph-node").count()) >= 1);
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  assert.equal(await page.locator("#graph .graph-node").count(), 7);

  await page.click("#filters-toggle");
  // Filter by status and topic tags, check outside-filter context badge.
  await page.focus('[data-status-filter="rejected"]');
  await page.keyboard.press("ArrowDown");
  assert.equal(await page.evaluate(() => document.activeElement.dataset.statusFilter), "rejected");
  assert.equal(await page.textContent("#inspector-title"), movedTitle);
  await page.click('[data-status-filter="rejected"]');
  assert.equal(await page.locator("#branches li").evaluate((li) => getComputedStyle(li).marginLeft), "0px");
  assert.equal(await page.locator("#graph .graph-node").count(), 1);
  assert.equal(await page.textContent("#graph .graph-node strong"), "Rewrite the API in Go");
  await page.click('#graph .graph-node[data-id="01K44WRBC05MTF9QXZ3VJ7NP2W"]');
  assert.match(await page.textContent("#inspector-relations"), /Outside filters/);

  await page.click("#clear-filters");
  await page.click('[data-tag-filter="sessions"]');
  await page.click('[data-tag-filter="security"]');
  assert.equal(await page.locator("#graph .graph-node").count(), 2);

  await page.click("#reset-demo");
  assert.equal(await page.locator("#graph .graph-node").count(), 7);
  assert.equal(await page.textContent("#inspector-title"), "Store sessions in Redis");
  await close(page);
}

async function phoneKeyboard(browser) {
  // Safari reaches buttons with Option and Tab.
  const tab = browser.browserType().name() === "webkit" ? "Alt+Tab" : "Tab";
  const page = await open(browser, { viewport: { width: 390, height: 800 } });
  await page.focus(".tokens");
  const order = [];
  for (let i = 0; i < 8; i++) {
    await page.keyboard.press(tab);
    order.push(await page.evaluate(() => document.activeElement.id || document.activeElement.className));
  }
  assert.deepEqual(order, ["tab-decision", "follow-next", "relation", "to-map",
    "filters-toggle", "reset-demo", "map-canvas", "graph-node"]);
  await page.locator(".to-map").press("Enter");
  assert.equal(new URL(page.url()).hash, "#map");
  await page.keyboard.press(tab);
  assert.ok(await page.evaluate(() => document.activeElement.closest("#map") !== null));
  // A wider window puts the map first again and keeps the focus.
  await page.focus("#tab-source");
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.waitForFunction(() => document.querySelector("#map + .inspector"));
  assert.equal(await page.evaluate(() => document.activeElement.id), "tab-source");
  await close(page);
}

async function mobile(browser, name, options) {
  const page = await open(browser, { hasTouch: true, ...options }, "/#demo");
  const width = page.viewportSize().width;
  assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width);

  await page.locator("#follow-next").tap();
  assert.equal(await page.textContent("#inspector-title"), "Sign sessions into cookies");
  await page.locator("#tab-source").tap();
  assert.equal(await page.isVisible("#panel-source"), true);
  assert.match(await page.textContent("#source-code"), /01K9W4B8T0Q7ZH4NDM8XK2TR6V/);
  await shot(page, name + "-1");

  await page.locator("#filters-toggle").tap();
  await page.locator('[data-status-filter="proposed"]').tap();
  assert.equal(await page.locator("#graph .graph-node").count(), 1);
  await page.locator("#reset-demo").tap();
  assert.equal(await page.locator("#graph .graph-node").count(), 7);

  for (const selector of ["#follow-next", "#tab-source", "#tab-decision", "#reset-demo"]) {
    const box = await page.locator(selector).boundingBox();
    assert.ok(box && box.height >= 40, `Touch target ${selector} should be >= 40px tall`);
  }
  await shot(page, name + "-2", { fullPage: true });
  await page.locator("#chain-steps button").nth(1).tap();
  assert.equal(await page.evaluate(() => document.activeElement.id), "inspector-title");
  assert.equal(await page.textContent("#inspector-title"), "Sign sessions into cookies");
  await close(page);
}

async function expandInstall(page) {
  for (const summary of await page.locator("#install details summary").all())
    if (!await summary.evaluate((s) => s.parentElement.open)) await summary.click();
}

async function layoutAndLinks(browser) {
  const page = await open(browser, { permissions: ["clipboard-read", "clipboard-write"] });
  for (const width of [320, 360, 390, 640, 768, 960, 1024, 1280, 1440, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))));
    assert.equal(
      await page.evaluate(() => document.documentElement.scrollWidth),
      width,
      `No horizontal overflow at ${width}px`,
    );
  }

  // Self-hosted video and poster checks.
  const video = page.locator("#video video#promo-video");
  assert.equal(await video.count(), 1);
  assert.equal(await video.getAttribute("poster"), "/promo-poster.webp");
  assert.equal(await video.locator("source").getAttribute("src"), "/promo.mp4");
  assert.notEqual(await video.getAttribute("controls"), null);
  await video.evaluate(async (media) => {
    media.muted = true;
    await media.play();
  });
  await page.waitForFunction(() => document.getElementById("promo-video").currentTime > 0);
  await video.evaluate((media) => media.pause());

  await expandInstall(page);
  assert.ok(await page.isVisible('a[href="https://github.com/niklas-heer/vrdx#install"]'));
  assert.match(await page.textContent("#install"), /mise install rust/);
  assert.match(await page.textContent("#install"), /x86_64 only/);
  // Copyable install commands.
  const copyButtons = await page.locator("[data-copy]").all();
  assert.ok(copyButtons.length >= 7);
  for (const button of copyButtons) {
    await button.click();
    const expected = (await button.locator("xpath=preceding-sibling::pre").textContent()).trim();
    assert.equal(await page.evaluate(() => navigator.clipboard.readText()), expected);
  }

  // Links and canonical URL.
  const links = await page.locator("a").evaluateAll((all) => all.map((a) => a.href));
  for (const required of [
    "https://nheer.io/?v=1",
    "https://github.com/niklas-heer/vrdx",
    "https://github.com/niklas-heer/vrdx/blob/main/docs/format.md",
    "https://github.com/niklas-heer/vrdx/blob/main/docs/ai-guide.md",
  ]) {
    assert.ok(links.includes(required), `Missing required link: ${required}`);
  }
  assert.ok(links.some((link) => /\/releases\/tag\/v\d+\.\d+\.\d+$/.test(link)));
  assert.equal(await page.locator("link[rel=canonical]").getAttribute("href"), origin + "/");

  await close(page);
}

async function reading(browser) {
  const page = await open(browser);
  const title = page.locator("#inspector-title");
  for (const [stop, label] of ["Store sessions in Redis", "Sign sessions into cookies",
    "Split short-lived tokens and revocable sessions"].entries()) {
    await page.locator(`[data-stop="${stop}"]`).click();
    assert.equal(new URL(page.url()).hash, "#demo");
    assert.equal(await title.textContent(), label);
    await page.locator("#tab-decision").press("ArrowRight");
    assert.equal(await page.isVisible("#panel-source"), true);
    const file = await page.textContent("#source-path");
    assert.equal(await page.textContent("#source-code"), fs.readFileSync(path.join(__dirname, file), "utf8"));
    await page.locator("#tab-source").press("ArrowLeft");
    assert.equal(await page.isVisible("#panel-decision"), true);
  }
  await page.selectOption("#theme", "dark");
  await page.click(".mast .version");
  const version = "v" + await page.getAttribute("body", "data-version");
  assert.equal(page.url(), origin + "/changelog#" + version);
  assert.equal(await page.getAttribute("html", "data-theme"), "dark");
  assert.equal(await page.locator("article:target h2").textContent(), version);
  assert.equal(await page.locator("link[rel=canonical]").getAttribute("href"), origin + "/changelog");
  const versions = [...fs.readFileSync(path.join(__dirname, "../CHANGELOG.md"), "utf8")
    .matchAll(/^## ([\d.]+) - (\d{4}-\d{2}-\d{2})$/gm)];
  assert.equal(await page.locator("article time").count(), versions.length);
  for (const [, number, date] of versions) {
    const id = "v" + number;
    await page.locator(`#versions a[href="#${id}"]`).click();
    const article = page.locator("article:target");
    assert.equal(await article.getAttribute("id"), id);
    assert.equal(await article.locator("time").getAttribute("datetime"), date);
    assert.equal(await article.locator("h2 a").getAttribute("href"), "#" + id);
    assert.equal(await article.locator(".download").getAttribute("href"),
      "https://github.com/niklas-heer/vrdx/releases/tag/" + id);
    assert.ok(await article.locator("p").textContent());
    assert.ok(await article.locator("section li").count());
  }
  await page.click('.mast a[href="/#demo"]');
  await title.filter({ hasText: "Store sessions in Redis" }).waitFor();
  await close(page);

  for (const address of ["/", "/changelog"]) {
    const staticPage = await open(browser, { javaScriptEnabled: false }, address);
    if (address === "/") {
      await staticPage.locator("#demo summary").first().click();
      assert.match(await staticPage.locator("#demo pre").first().textContent(), /Store sessions in Redis/);
      assert.ok(await staticPage.locator("#demo summary").first()
        .evaluate((summary) => parseFloat(getComputedStyle(summary).paddingTop) > 0));
      assert.equal(await staticPage.isVisible("#install pre"), true);
    } else {
      assert.equal(await staticPage.locator("article time").count(), versions.length);
      assert.equal(await staticPage.isVisible("article h2"), true);
    }
    await close(staticPage);
  }
}

async function searchEscape(browser) {
  const page = await open(browser, { viewport: { width: 1280, height: 800 } }, "/#demo");
  await page.focus("#follow-next");
  await page.keyboard.press("/");
  await page.keyboard.type("postgres");
  const shown = await page.locator("#graph .graph-node").count();
  assert.ok(shown < 7);
  await page.keyboard.press("Escape");
  assert.equal(await page.inputValue("#search"), "postgres");
  assert.equal(await page.locator("#graph .graph-node").count(), shown);
  await page.keyboard.press("Escape");
  assert.equal(await page.inputValue("#search"), "");
  assert.equal(await page.locator("#graph .graph-node").count(), 7);
  await close(page);
}

async function smoothVersionIndex(browser) {
  const page = await open(browser,
    { viewport: { width: 1280, height: 900 }, reducedMotion: "no-preference" }, "/changelog");
  for (const position of [-2, -1]) {
    const link = page.locator("#versions a").nth(position);
    const hash = await link.getAttribute("href");
    await link.click();
    await page.waitForFunction((id) =>
      document.querySelector("#versions a[aria-current]")?.hash === id, hash, { timeout: 5000 });
  }
  await close(page);
}

async function versionIndex(browser) {
  const page = await open(browser, { viewport: { width: 390, height: 800 } }, "/changelog");
  assert.ok(await page.locator("#versions").evaluate((nav) =>
    nav.scrollWidth > nav.clientWidth && nav.clientHeight < 70));
  for (const width of [390, 1280]) {
    await page.setViewportSize({ width, height: 800 });
    for (const position of [2, -1, 0]) {
      const article = page.locator("article").nth(position);
      const hash = "#" + await article.getAttribute("id");
      await article.evaluate((item) => item.scrollIntoView());
      await page.waitForFunction((id) =>
        document.querySelector("#versions a[aria-current]")?.hash === id, hash, { timeout: 3000 });
      assert.ok(await page.locator("#versions a[aria-current]").evaluate((link) => {
        const nav = link.parentElement.getBoundingClientRect();
        const item = link.getBoundingClientRect();
        return item.left >= nav.left && item.right <= nav.right;
      }));
    }
  }
  await close(page);
}

async function missingPage(browser) {
  const page = await open(browser, { colorScheme: "light" });
  await page.selectOption("#theme", "dark");
  // Hold back the module. The blocking script must restore dark mode on its own.
  await page.route(origin + "/site.js", (route) => route.fulfill({ contentType: "text/javascript", body: "" }));
  const response = await page.goto(origin + "/missing-check/");
  assert.equal(response.status(), 404);
  assert.equal(await page.getAttribute("html", "data-theme"), "dark");
  assert.ok(await page.isVisible('main a[href="/changelog"]'));
  await page.unroute(origin + "/site.js");
  // Chromium reports a failed resource for the deliberate 404 above.
  page.errors = page.errors.filter((message) => !message.startsWith("Failed to load resource: the server responded with a status of 404"));
  await page.goto(origin + "/404.html");
  assert.equal(await page.inputValue("#theme"), "dark");
  await shot(page, "404-1280-dark", { fullPage: true });
  await page.setViewportSize({ width: 390, height: 800 });
  await page.selectOption("#theme", "light");
  await shot(page, "404-390-light", { fullPage: true });
  await close(page);
}

async function pagesAndThemes(browser) {
  const axe = fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
  for (const colorScheme of ["light", "dark"]) {
    for (const address of ["/", "/changelog"]) {
      const page = await open(browser, { colorScheme }, address);
      const name = address === "/" ? "home" : "changelog";
      if (address === "/") await page.locator(".terrain img").evaluate((image) => image.decode());
      for (const width of [320, 360, 390, 640, 768, 960, 1024, 1280, 1440, 1920]) {
        await page.setViewportSize({ width, height: 900 });
        assert.equal(await page.evaluate(() => document.documentElement.scrollWidth), width, name + " " + width);
        assert.deepEqual(await page.locator("pre").evaluateAll((blocks) =>
          blocks.filter((pre) => pre.scrollWidth > pre.clientWidth).map((pre) => pre.textContent)), []);
        if (shots && [390, 768, 1280, 1920].includes(width))
          await shot(page, `${name}-${width}-${colorScheme}`, { fullPage: true });
      }
      await page.evaluate(axe);
      if (address === "/") {
        await page.click("#filters-toggle");
        await shot(page, `filters-${colorScheme}`, { fullPage: true });
        await expandInstall(page);
      }
      for (const width of [390, 1440]) {
        await page.setViewportSize({ width, height: 900 });
        const { violations } = await page.evaluate(() => window.axe.run());
        assert.deepEqual(violations.flatMap((v) =>
          v.nodes.map((n) => `${name} ${width} ${v.id}: ${n.target} ${n.failureSummary}`)), []);
      }
      await close(page);
    }
  }
}

async function accessibility(browser) {
  const axe = fs.readFileSync(require.resolve("axe-core/axe.min.js"), "utf8");
  for (const colorScheme of ["light", "dark"]) {
    for (const width of [390, 1440]) {
      const page = await open(browser, { colorScheme, viewport: { width, height: 900 } });
      await page.evaluate(axe);
      for (const tab of ["decision", "source"]) {
        await page.click(`#tab-${tab}`);
        const { violations } = await page.evaluate(() => window.axe.run());
        assert.deepEqual(
          violations.flatMap((v) =>
            v.nodes.map((n) => `${colorScheme} ${width}px ${tab} ${v.id}: ${n.target} ${n.failureSummary}`),
          ),
          [],
        );
      }
      await close(page);
    }
  }
}

async function privacyCounters(browser) {
  for (const mode of ["normal", "dnt", "gpc", "automated"]) {
    const page = await open(browser, {
      argument: mode,
      before: (mode) => {
        Object.defineProperties(navigator, {
          webdriver: { value: mode === "automated" },
          doNotTrack: { value: mode === "dnt" ? "1" : null },
          globalPrivacyControl: { value: mode === "gpc" },
        });
        window.events = [];
        window.fetch = async (url, init) => {
          window.events.push([url, init]);
          throw Error("offline");
        };
        navigator.clipboard.writeText = async () => {
          throw Error("blocked");
        };
        document.addEventListener("click", (e) => {
          if (e.target.closest('a[href^="https:"]')) e.preventDefault();
        });
      },
    });

    const paths = () => page.evaluate(() => window.events.map(([url]) => url));
    const expected = (list) => (mode === "normal" ? list.map((name) => "/_events/" + name) : []);

    // Initial visible load counts only view.
    assert.deepEqual(await paths(), expected(["view"]));

    await page.click("#filters-toggle");
    await expandInstall(page);
    // Trigger every action twice to verify once-per-load deduplication and offline resilience.
    for (let n = 0; n < 2; n++) {
      await page.click('[data-status-filter="accepted"]');
      await page.click("#clear-filters");
      await page.click('#graph .graph-node[data-id="01JNGADM503XR7Q2WKH9TB5FMV"]');
      await page.click("#follow-next");
      await page.click("#tab-source");
      await page.click("#tab-decision");
    }
    for (const button of await page.locator("[data-copy]").all()) await button.click();
    for (const kind of ["install", "github"]) {
      for (const link of await page.locator(`[data-count="${kind}"]`).all()) await link.click();
    }
    await page.evaluate(() => {
      const video = document.getElementById("promo-video");
      video.dispatchEvent(new Event("play"));
      video.dispatchEvent(new Event("play"));
    });

    const all = ["view", "explore", "follow", "source", "install", "github", "video"];
    assert.deepEqual(await paths(), expected(all));

    for (const [, init] of await page.evaluate(() => window.events)) {
      assert.deepEqual(init, {
        method: "POST",
        headers: { "X-Site-Event": "1" },
        credentials: "omit",
        referrerPolicy: "no-referrer",
        redirect: "error",
        keepalive: true,
      });
    }
    await page.click('.mast nav a[href="/changelog"]');
    await page.waitForSelector('html.ready body[data-page="changelog"]');
    assert.deepEqual(await paths(), expected(["view"]));
    for (const link of await page.locator('a[data-count="github"]').all()) await link.click();
    assert.deepEqual(await paths(), expected(["view", "github"]));
    await close(page);
  }
}

const phone = (browser) =>
  mobile(browser, "phone", { viewport: { width: 390, height: 740 }, isMobile: true });

async function liveMissingPage(browser) {
  const page = await open(browser);
  assert.equal((await page.request.get(origin + "/missing-check/")).status(), 404);
  await close(page);
}

async function lanes(browser, groups) {
  const results = await Promise.allSettled(groups.map(async (checks) => {
    for (const check of checks) await check(browser);
  }));
  for (const { status, reason } of results) if (status === "rejected") throw reason;
}

async function inChromium() {
  const browser = await chromium.launch();
  try {
    // Each check has its own browser context, so these lanes can run side by side.
    await lanes(browser, [
      [desktop, phoneKeyboard, phone, searchEscape, versionIndex, smoothVersionIndex],
      [layoutAndLinks, reading, live ? liveMissingPage : missingPage],
      [pagesAndThemes, accessibility],
      live ? [] : [privacyCounters],
    ]);
  } finally {
    await browser.close();
  }
}

async function inWebKit() {
  if (fs.existsSync(webkit.executablePath())) {
    const safari = await webkit.launch();
    try {
      await phoneKeyboard(safari);
      await searchEscape(safari);
      await smoothVersionIndex(safari);
      await mobile(safari, "safari", { viewport: { width: 390, height: 740 }, isMobile: true });
    } finally {
      await safari.close();
    }
  } else {
    console.log("Skipped WebKit: it is not installed.");
  }
}

(async () => {
  if (shots) fs.mkdirSync(shots, { recursive: true });
  const results = await Promise.allSettled([inChromium(), inWebKit()]);
  for (const { status, reason } of results) if (status === "rejected") throw reason;

  console.log("Desktop, phone, layout, video, changelog, no-JS and accessibility passed", live ? origin : "locally");
  console.log(live ? "Live 404 passed. No counts sent." : "Privacy counter checks passed.");
})().catch((e) => {
  console.error(e);
  process.exitCode = 1;
});
