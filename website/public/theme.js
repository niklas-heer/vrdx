// Restore the saved choice before the first stylesheet can paint.
try {
  const saved = localStorage.getItem("vrdx-site-theme");
  if (saved === "dark" || saved === "light") document.documentElement.dataset.theme = saved;
} catch {
  // Without storage the system color scheme still works.
}
