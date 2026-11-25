(() => {
  try {
    const t = localStorage.getItem("pernix.theme");
    if (t === "light" || t === "dark") document.documentElement.dataset.theme = t;
  } catch {}
})();
