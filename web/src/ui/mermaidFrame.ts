import mermaid from "mermaid";
import { cleanCss, cleanStyle, cleanTree, safeValue } from "./localOnly";

const MAX_TEXT = 50_000;

export type Drawn = { svg: string; css: string };
export type Draw = (src: string, dark: boolean, fontFamily: string) => Promise<Drawn>;

let css = "";
let ids = 0;
let svgId = "";

// This is the hidden frame's own realm, not the app's. The CSP blocks the styles mermaid writes but allows the
// CSSOM. What loads a URL is dropped here, and the frame's policy blocks what this misses.
const inert = document.implementation.createHTMLDocument();
const { setAttribute, setAttributeNS } = Element.prototype;
Element.prototype.setAttribute = function (this: HTMLElement, name, value) {
  if (name === "style") {
    const i = inert.createElement("i");
    i.style.cssText = value;
    this.style.cssText = cleanStyle(i.style, null);
  } else if (safeValue(name, String(value), null)) setAttribute.call(this, name, value);
};
Element.prototype.setAttributeNS = function (ns, name, value) {
  if (/href$/.test(name) && this.localName !== "a" && !/^#/.test(value)) return;
  setAttributeNS.call(this, ns, name, value);
};
const { setProperty } = CSSStyleDeclaration.prototype;
CSSStyleDeclaration.prototype.setProperty = function (name, value, priority) {
  if (safeValue(name, String(value), null)) setProperty.call(this, name, value, priority);
};
Object.defineProperty(HTMLImageElement.prototype, "src", {
  set() {
    throw new Error("a diagram loads no pictures");
  },
});
const html = Object.getOwnPropertyDescriptor(Element.prototype, "innerHTML") as PropertyDescriptor;
Object.defineProperty(Element.prototype, "innerHTML", {
  ...html,
  set(this: Element, text: string) {
    const e = inert.createElementNS(this.namespaceURI, this.localName);
    html.set?.call(e, text);
    cleanTree(e, true);
    this.replaceChildren(...e.childNodes);
  },
});
const { insertBefore } = Node.prototype;
Node.prototype.insertBefore = function <T extends Node>(this: Node, node: T, ref: Node | null) {
  if (!(node instanceof HTMLStyleElement)) return insertBefore.call(this, node, ref) as T;
  if (document.body.contains(this)) {
    css = cleanCss(node.textContent ?? "", svgId, null);
    const sheet = new CSSStyleSheet();
    sheet.replaceSync(css);
    document.adoptedStyleSheets = [sheet];
  }
  return node;
};

const draw: Draw = async (src, dark, fontFamily) => {
  if (src.length > MAX_TEXT) throw new Error("diagram too long");
  mermaid.initialize({
    startOnLoad: false,
    securityLevel: "strict",
    htmlLabels: false,
    suppressErrorRendering: true,
    maxTextSize: MAX_TEXT,
    theme: dark ? "dark" : "default",
    fontFamily,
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
  css = "";
  svgId = `px-mermaid-${ids++}`;
  const stage = document.createElement("div");
  document.body.append(stage);
  try {
    const { svg } = await mermaid.render(svgId, src, stage);
    return { svg, css };
  } finally {
    document.body.replaceChildren();
  }
};
Object.assign(window, { draw });
