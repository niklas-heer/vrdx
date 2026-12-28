// Privacy-preserving counters: only these seven fixed names, each at most once per page load.
const counted = new Set();
export async function count(action) {
  if (
    location.origin !== "https://vrdx.nheer.io" ||
    document.body.dataset.page === "404" ||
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
// Theme selector (System, Light, Dark) matching the local dashboard.
el("theme").value = document.documentElement.dataset.theme || "system";
el("theme").addEventListener("change", (event) => {
  const theme = event.target.value;
  if (theme === "system") delete document.documentElement.dataset.theme;
  else document.documentElement.dataset.theme = theme;
  try {
    localStorage.setItem("vrdx-site-theme", theme);
  } catch {
    // Session-only preference.
  }
});

document.documentElement.classList.add("ready");

// Keep the version index useful when reading long release notes.
const versions = el("versions");
if (versions && "IntersectionObserver" in window) {
  const articles = [...document.querySelectorAll(".release")];
  const links = [...versions.querySelectorAll("a")];
  // Keep the reading line below the sticky phone index and near the top
  // of even a short patch entry after following a permalink.
  const readingLine = () => Math.min(110, Math.floor(innerHeight / 3));
  let current;
  const update = () => {
    // Follow the release at the top of the reading area. The last entry
    // may be too short to reach that line before the page ends.
    const bottom = scrollY + innerHeight >= document.documentElement.scrollHeight - 1;
    const index = bottom ? articles.length - 1 :
      Math.max(0, articles.findLastIndex((item) => item.getBoundingClientRect().top <= readingLine()));
    const link = links[index];
    if (link === current) return;
    current?.removeAttribute("aria-current");
    current = link;
    link.setAttribute("aria-current", "location");
    if (!versions.contains(document.activeElement)) {
      // Scroll only the index, never move the reader's page or keyboard focus.
      const box = versions.getBoundingClientRect();
      const item = link.getBoundingClientRect();
      if (item.left < box.left || item.right > box.right)
        versions.scrollLeft += item.left - box.left - (box.width - item.width) / 2;
      if (item.top < box.top || item.bottom > box.bottom)
        versions.scrollTop += item.top - box.top - (box.height - item.height) / 2;
    }
  };
  let observer;
  function observeReadingLine() {
    observer?.disconnect();
    const top = readingLine();
    observer = new IntersectionObserver(update, {
      rootMargin: `-${top}px 0px -${innerHeight - top - 1}px 0px`,
    });
    for (const article of articles) observer.observe(article);
  }
  observeReadingLine();
  new IntersectionObserver(update, { threshold: 1 }).observe(document.querySelector("footer"));
  window.addEventListener("resize", observeReadingLine);
  window.addEventListener("hashchange", update);
  update();
}
