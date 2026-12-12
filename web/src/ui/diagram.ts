import mermaid from "mermaid";

const MAX_TEXT = 50_000;
const KEPT = 50;

type Drawn = { svg: string; css: CSSStyleSheet };

const inert = document.implementation.createHTMLDocument();
let ids = 0;
let last: Promise<unknown> = Promise.resolve();
const done = new Map<string, Promise<Drawn>>();

/** A CSS value that can load something: the CSP allows the daemon's own URLs. An escape can hide one. */
const LOADS = /\\|(?:url|src|image|image-set|cross-fade)\((?!\s*["']?#)/i;
const PICTURE = /@\{[^}]*\bimg\b["']?\s*:/;

function localOnly(s: CSSStyleDeclaration): void {
  for (const name of [...s]) if (LOADS.test(s.getPropertyValue(name))) s.removeProperty(name);
}

function cleanRules(rules: CSSRuleList): string {
  return [...rules]
    .map((r) => {
      if ("style" in r) localOnly(r.style as CSSStyleDeclaration);
      if ("cssRules" in r) cleanRules(r.cssRules as CSSRuleList);
      return r.cssText;
    })
    .join("\n");
}

function setStyle(e: HTMLElement | SVGElement, text: string): void {
  const { style } = inert.createElement("i");
  style.cssText = text;
  localOnly(style);
  e.style.cssText = style.cssText;
}

// The CSP blocks the `<style>` element and `style` attributes mermaid writes, but allows the CSSOM.
async function styled<T>(stage: HTMLElement, css: CSSStyleSheet, render: () => Promise<T>) {
  const { setAttribute } = Element.prototype;
  const { insertBefore } = Node.prototype;
  const { setProperty } = CSSStyleDeclaration.prototype;
  Element.prototype.setAttribute = function (this: HTMLElement, name, value) {
    if (name === "style") setStyle(this, value);
    else if (!LOADS.test(value) || !stage.contains(this)) setAttribute.call(this, name, value);
  };
  CSSStyleDeclaration.prototype.setProperty = function (name, value, priority) {
    if (!LOADS.test(value ?? "")) setProperty.call(this, name, value, priority);
  };
  Node.prototype.insertBefore = function <N extends Node>(this: Node, node: N, ref: Node | null) {
    if (!(node instanceof HTMLStyleElement)) return insertBefore.call(this, node, ref) as N;
    if (stage.contains(this)) {
      const sheet = new CSSStyleSheet();
      sheet.replaceSync(node.textContent ?? "");
      css.replaceSync(cleanRules(sheet.cssRules));
    }
    return node;
  };
  document.adoptedStyleSheets.push(css);
  try {
    return await render();
  } finally {
    Element.prototype.setAttribute = setAttribute;
    Node.prototype.insertBefore = insertBefore;
    CSSStyleDeclaration.prototype.setProperty = setProperty;
    document.adoptedStyleSheets = document.adoptedStyleSheets.filter((s) => s !== css);
  }
}

async function render(src: string, dark: boolean): Promise<Drawn> {
  if (src.length > MAX_TEXT || PICTURE.test(src)) throw new Error("diagram not drawn");
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: "strict",
    htmlLabels: false,
    suppressErrorRendering: true,
    maxTextSize: MAX_TEXT,
    theme: dark ? "dark" : "default",
    fontFamily: getComputedStyle(document.body).fontFamily,
    secure: [
      "secure",
      "securityLevel",
      "startOnLoad",
      "maxTextSize",
      "suppressErrorRendering",
      "maxEdges",
      "htmlLabels",
      "theme",
      "themeCSS",
      "themeVariables",
      "fontFamily",
    ],
  });
  const stage = document.createElement("div");
  stage.className = "px-md__stage";
  stage.inert = true;
  document.body.append(stage);
  const css = new CSSStyleSheet();
  try {
    const { svg } = await styled(stage, css, () =>
      mermaid.render(`px-mermaid-${ids++}`, src, stage),
    );
    return { svg, css };
  } finally {
    stage.remove();
  }
}

// One at a time: mermaid's config is global.
function draw(src: string, dark: boolean): Promise<Drawn> {
  const key = `${dark}${src}`;
  const was = done.get(key);
  if (was) return was;
  const p = last.then(() => render(src, dark));
  last = p.catch(() => done.delete(key));
  if (done.size >= KEPT) done.clear();
  done.set(key, p);
  return p;
}

function svgOf(text: string): Element {
  const svg = new DOMParser().parseFromString(text, "text/html").body.firstElementChild;
  if (!svg) throw new Error("no diagram");
  for (const e of [svg, ...svg.querySelectorAll("[style]")] as SVGElement[]) {
    const s = e.getAttribute("style") ?? "";
    e.removeAttribute("style");
    setStyle(e, s);
  }
  const [, , w, h] = (svg.getAttribute("viewBox") ?? "").split(/[\s,]+/).map(Number);
  if (w > 0 && h > 0) {
    svg.setAttribute("width", String(w));
    svg.setAttribute("height", String(h));
    (svg as SVGElement).style.maxWidth = "none";
  }
  return svg;
}

export function drawDiagrams(root: Element, signal: AbortSignal): void {
  const system = matchMedia("(prefers-color-scheme: dark)");
  const isDark = () => {
    const t = document.documentElement.dataset.theme;
    return t ? t === "dark" : system.matches;
  };
  const blocks = [...root.querySelectorAll("pre > code.language-mermaid")].map((code) => ({
    pre: code.parentElement as HTMLElement,
    src: code.textContent ?? "",
    box: null as HTMLElement | null,
  }));
  const all = () => {
    const dark = isDark();
    for (const b of blocks)
      draw(b.src, dark).then(
        ({ svg, css }) => {
          if (signal.aborted || dark !== isDark()) return;
          const box = document.createElement("div");
          box.className = "px-md__diagram";
          box.tabIndex = 0;
          box.setAttribute("role", "region");
          box.setAttribute("aria-label", "Diagram, scrolls sideways");
          const shadow = box.attachShadow({ mode: "open" });
          shadow.adoptedStyleSheets = [css];
          shadow.append(svgOf(svg));
          if (b.box) b.box.replaceWith(box);
          // Annotations anchor to source lines, so there the source stays under the diagram.
          else if (b.pre.querySelector("[data-row]")) b.pre.before(box);
          else b.pre.replaceWith(box);
          b.box = box;
        },
        () => {},
      );
  };
  all();
  const theme = new MutationObserver(all);
  theme.observe(document.documentElement, { attributeFilter: ["data-theme"] });
  signal.addEventListener("abort", () => theme.disconnect());
  system.addEventListener("change", all, { signal });
}
