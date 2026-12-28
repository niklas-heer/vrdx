// Privacy-preserving counters: only these seven fixed names, each at most once per page load.
const counted = new Set();
export async function count(action) {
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

document.documentElement.classList.add("ready");

// Keep the version index useful when reading long release notes.
const versions = document.querySelectorAll("#versions a");
if (versions.length) {
  const updateIndex = () => {
    for (const link of versions) {
      if (link.hash === location.hash) link.setAttribute("aria-current", "location");
      else link.removeAttribute("aria-current");
    }
  };
  window.addEventListener("hashchange", updateIndex);
  updateIndex();
}
