"use strict";

// Loaded before the stylesheet so a dark page never starts light.
(() => {
  const system = window.matchMedia("(prefers-color-scheme: dark)");
  let theme = "system";
  try { theme = localStorage.getItem("vrdx-theme") || "system"; } catch { /* Appearance still works without storage. */ }
  if (!["system", "light", "dark"].includes(theme)) theme = "system";
  const apply = () => {
    document.documentElement.dataset.theme = theme === "system" ? (system.matches ? "dark" : "light") : theme;
  };
  apply();
  system.addEventListener("change", apply);
  document.addEventListener("DOMContentLoaded", () => {
    const select = document.getElementById("theme");
    select.value = theme;
    select.addEventListener("change", () => {
      theme = select.value;
      try { localStorage.setItem("vrdx-theme", theme); } catch { /* Session-only preference. */ }
      apply();
    });
  });
})();
