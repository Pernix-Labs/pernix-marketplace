/** Runs in the page: every interactive element inside another one. A label may hold the one control it labels. */
export function nestedControls(): string[] {
  const CONTROL =
    "a, button, summary, label, input, select, textarea, [role=option], [role=button], [role=link], [role^=menuitem]";
  const name = (el: Element) =>
    `<${el.tagName.toLowerCase()} class="${el.getAttribute("class") ?? ""}"> ${el.getAttribute("aria-label") ?? el.textContent}`.slice(
      0,
      120,
    );
  return [...document.querySelectorAll(CONTROL)].flatMap((outer) =>
    [...outer.querySelectorAll(CONTROL)]
      .filter((inner) => !(outer instanceof HTMLLabelElement && inner === outer.control))
      .map((inner) => `${name(inner)} inside ${name(outer)}`),
  );
}

/** Runs before the page's own scripts: reports nested controls at any moment as console errors, once each. */
export function watchNested(found: () => string[]) {
  const seen = new Set<string>();
  new MutationObserver(() => {
    for (const x of found())
      if (!seen.has(x)) {
        seen.add(x);
        console.error(`Nested control: ${x}`);
      }
  }).observe(document, { childList: true, subtree: true });
}
