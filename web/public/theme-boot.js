// Classic blocking script: applies the saved theme before first paint (DS5). Mirrors getTheme in src/theme.ts.
(() => {
  try {
    const t = localStorage.getItem("pernix.theme");
    if (t === "light" || t === "dark") document.documentElement.dataset.theme = t;
  } catch {}
})();
