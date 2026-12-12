const names = (s: string) => new Set(s.split(/\s+/));

const SVG = names(
  `a animateMotion animateTransform circle clipPath defs desc ellipse feDropShadow filter foreignObject g line
  linearGradient marker path polygon polyline rect stop svg switch symbol text title tspan use`,
);
const HTML = names("b br code div em i p span strong");
const MATH = names(
  `annotation math menclose mfrac mi mn mo mover mpadded mphantom mroot mrow mspace msqrt mstyle msub msubsup msup
  mtable mtd mtext mtr munder munderover semantics`,
);
const ELEMENTS: Record<string, Set<string>> = {
  "http://www.w3.org/2000/svg": SVG,
  "http://www.w3.org/1999/xhtml": HTML,
  "http://www.w3.org/1998/Math/MathML": MATH,
};

const ATTRS = names(
  `accent accentunder alignment-baseline aria-describedby aria-hidden aria-label aria-labelledby aria-roledescription
  attributeName attributeType begin class clip-path clip-rule columnalign columnlines columnspacing cursor cx cy d
  data-color-id data-edge data-et data-id data-look depth display displaystyle dominant-baseline dur dx dy encoding
  fence fill fill-opacity fill-rule filter flood-color flood-opacity font-family font-size font-style font-weight from
  gradientUnits height href id largeop linebreak linethickness lspace marker-end marker-mid marker-start markerHeight
  markerUnits markerWidth mathbackground mathcolor mathsize mathvariant maxsize minsize notation offset opacity orient
  overflow path pointer-events points preserveAspectRatio r refX refY repeatCount role rowlines rowspacing rspace rx ry
  scriptlevel separator stdDeviation stop-color stop-opacity stretchy stroke stroke-dasharray stroke-dashoffset
  stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width target text-anchor to transform
  transform-origin type valign values viewBox visibility voffset width x x1 x2 xlink:href xml:space xmlns xmlns:xlink
  y y1 y2`,
);

const PROPS = names(
  `-webkit-box-orient -webkit-line-clamp align-items alignment-baseline animation-delay animation-direction
  animation-duration animation-fill-mode animation-iteration-count animation-name animation-play-state
  animation-timing-function background-color border-bottom-color border-bottom-left-radius border-bottom-right-radius
  border-bottom-style border-bottom-width border-left-color border-left-style border-left-width border-right-color
  border-right-style border-right-width border-top-color border-top-left-radius border-top-right-radius
  border-top-style border-top-width box-shadow clip-path color cursor display dominant-baseline fill fill-opacity filter
  flood-color flood-opacity font-family font-size font-style font-weight height justify-content letter-spacing
  line-height margin-bottom margin-left margin-right margin-top marker-end marker-mid marker-start max-width
  mix-blend-mode opacity overflow-wrap overflow-x overflow-y padding-bottom padding-left padding-right padding-top
  paint-order pointer-events rx ry scale shape-rendering stop-color stop-opacity stroke stroke-dasharray
  stroke-dashoffset stroke-linecap stroke-linejoin stroke-miterlimit stroke-opacity stroke-width text-align text-anchor
  text-decoration-color text-decoration-line text-decoration-style text-decoration-thickness text-overflow
  text-wrap-mode transform transform-origin transition-duration vertical-align visibility white-space
  white-space-collapse width word-break`,
);

const REFS = names("clip-path fill filter marker-end marker-mid marker-start stroke");

/** The SVG ids of the drawing, or null inside mermaid's frame, where the drawing is not complete yet. */
type Ids = ReadonlySet<string> | null;

/** True when a CSS value can load something. An escape can hide a function name. */
const loads = (css: string) => /\\|(?:url|src|image|image-set|cross-fade)\(|@import/i.test(css);

/** Only a reference to an element of the same drawing stays: the browser fetches the page for others. */
export function safeValue(name: string, value: string, ids: Ids): boolean {
  if (!REFS.has(name)) return !loads(value);
  const rest = value.replace(/url\(\s*(["']?)#([^"'()\\\s]+)\1\s*\)/gi, (all, _, id) =>
    !ids || ids.has(id) ? "" : all,
  );
  return !loads(rest);
}

export const keepElement = (ns: string | null, name: string) =>
  ELEMENTS[ns ?? ""]?.has(name) ?? false;

export const keepProperty = (name: string, value: string, ids: Ids) =>
  (PROPS.has(name) || name.startsWith("--mermaid-")) && safeValue(name, value, ids);

export function keepAttribute(element: string, name: string, value: string, ids: Ids): boolean {
  if (!ATTRS.has(name)) return false;
  if (name === "attributeName") return value === "transform";
  if (name !== "href" && name !== "xlink:href") return safeValue(name, value, ids);
  if (element === "use") return value.startsWith("#") && (!ids || ids.has(value.slice(1)));
  return element === "a" && /^(?:https?:|mailto:|[/#]|[^:]*$)/i.test(value);
}

/** Built from the allowed longhands. A shorthand with var() reads as "" there, so it is dropped. */
export function cleanStyle(from: CSSStyleDeclaration, ids: Ids): string {
  return [...from]
    .map((name) => [name, from.getPropertyValue(name), from.getPropertyPriority(name)])
    .filter(([name, value]) => value && keepProperty(name, value, ids))
    .map(([name, value, priority]) => `${name}:${value}${priority && " !important"};`)
    .join("");
}

/** Keeps mermaid's own rules, which all start with the drawing's id, and its keyframes. */
export function cleanCss(text: string, svgId: string, ids: Ids): string {
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(text);
  return [...sheet.cssRules]
    .map((r) => {
      if (r instanceof CSSStyleRule)
        return r.selectorText.startsWith(`#${svgId}`) && !r.selectorText.includes(":host")
          ? `${r.selectorText}{${cleanStyle(r.style, ids)}}`
          : "";
      if (r instanceof CSSKeyframesRule && /^[\w-]+$/.test(r.name))
        return `@keyframes ${r.name}{${[...r.cssRules]
          .map(
            (k) =>
              `${(k as CSSKeyframeRule).keyText}{${cleanStyle((k as CSSKeyframeRule).style, ids)}}`,
          )
          .join("")}}`;
      return "";
    })
    .join("\n");
}

/** Call it while `root` is in a document that loads nothing. Returns the ids that references may use. */
export function cleanTree(root: Element, part = false): Ids {
  for (const e of root.querySelectorAll("*"))
    if (!keepElement(e.namespaceURI, e.localName)) e.remove();
  const ids = part
    ? null
    : new Set(
        [...root.querySelectorAll<SVGElement>("[id]")]
          .filter((e) => "ownerSVGElement" in e)
          .map((e) => e.id),
      );
  for (const e of root.querySelectorAll<SVGElement>("*"))
    for (const { name, value } of [...e.attributes]) {
      if (name !== "style") {
        if (!keepAttribute(e.localName, name, value, ids)) e.removeAttribute(name);
        continue;
      }
      e.removeAttribute(name);
      const { style } = root.ownerDocument.createElement("i");
      style.cssText = value;
      e.style.cssText = cleanStyle(style, ids);
    }
  return ids;
}
