/** True when a CSS value can load something. Only `url(#id)` stays; an escape can hide a function name. */
export const loads = (css: string) =>
  /\\|(?:url|src|image|image-set|cross-fade)\(|@import/i.test(
    css.replace(/url\(\s*(["']?)#[^"'()\\]*\1\s*\)/gi, ""),
  );

export function localOnly(s: CSSStyleDeclaration): void {
  for (const name of [...s]) if (loads(s.getPropertyValue(name))) s.removeProperty(name);
  // The longhands of a shorthand with var() read as "".
  if (loads(s.cssText)) s.cssText = "";
}

export function cleanRules(rules: CSSRuleList): string {
  return [...rules]
    .map((r) => {
      if ("style" in r) localOnly(r.style as CSSStyleDeclaration);
      const text = r.cssText;
      if (!loads(text)) return text;
      return "cssRules" in r && "conditionText" in r
        ? `${text.slice(0, text.indexOf("{"))}{${cleanRules(r.cssRules as CSSRuleList)}}`
        : "";
    })
    .join("\n");
}

const LOADERS = "script, style, link, meta, base, iframe, object, embed, animate, set";
const LOADING = /^(?:on.*|src|srcset|srcdoc|poster|background|data|action|formaction|ping)$/;

/** Call it while `root` is in a document that loads nothing. */
export function cleanTree(root: Element): void {
  for (const e of root.querySelectorAll(LOADERS)) e.remove();
  for (const e of root.querySelectorAll<SVGElement>("*")) {
    for (const { name, localName, value } of [...e.attributes]) {
      const link = localName === "href" || name === "xlink:href";
      if (name === "style") {
        e.removeAttribute(name);
        e.style.cssText = value;
        localOnly(e.style);
      } else if (
        link ? e.localName !== "a" && !value.startsWith("#") : LOADING.test(name) || loads(value)
      )
        e.removeAttribute(name);
    }
  }
}
