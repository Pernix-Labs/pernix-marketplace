import { cleanCss, cleanTree } from "./localOnly";
import type { Draw, Drawn } from "./mermaidFrame";
import frameUrl from "./mermaidFrame?worker&url";

const KEPT = 50;

let frame: Promise<Draw> | undefined;
let last: Promise<unknown> = Promise.resolve();
const done = new Map<string, Promise<Drawn>>();

// Doc text must not make the browser request anything, and the app's CSP allows the daemon's own URLs.
// So mermaid runs in a frame whose own policy allows scripts only. It also inherits the app's policy, which keeps
// `http:` to the app's origin. Firefox rejects 'self' here, and no browser takes an IPv6 host.
function openFrame(): Promise<Draw> {
  return new Promise((resolve, reject) => {
    const el = document.createElement("iframe");
    el.className = "px-md__stage";
    el.inert = true;
    el.setAttribute("aria-hidden", "true");
    el.srcdoc = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src http:; style-src 'unsafe-inline'"><script type="module" src="${frameUrl}"></script>`;
    el.onload = () => {
      const { draw, document: doc } = el.contentWindow as Window & { draw?: Draw };
      if (draw) {
        doc.body.style.margin = "0";
        resolve(draw);
        return;
      }
      el.remove();
      frame = undefined;
      reject(new Error("mermaid did not load"));
    };
    document.body.append(el);
  });
}

function show(shadow: ShadowRoot, text: string, css: string): void {
  const { body } = new DOMParser().parseFromString(text, "text/html");
  const ids = cleanTree(body);
  const svg = body.firstElementChild as SVGElement | null;
  if (!svg) throw new Error("no diagram");
  const [, , w, h] = (svg.getAttribute("viewBox") ?? "").split(/[\s,]+/).map(Number);
  if (w > 0 && h > 0) {
    svg.setAttribute("width", String(w));
    svg.setAttribute("height", String(h));
    svg.style.maxWidth = "none";
  }
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(cleanCss(css, svg.id, ids));
  shadow.adoptedStyleSheets = [sheet];
  shadow.append(svg);
}

async function render(src: string, dark: boolean): Promise<Drawn> {
  frame ??= openFrame();
  return (await frame)(src, dark, getComputedStyle(document.body).fontFamily);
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

export function drawDiagrams(root: Element, signal: AbortSignal): Promise<unknown> {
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
    return Promise.all(
      blocks.map((b) =>
        draw(b.src, dark).then(
          ({ svg, css }) => {
            if (signal.aborted || dark !== isDark()) return;
            const box = document.createElement("div");
            box.className = "px-md__diagram";
            box.tabIndex = 0;
            box.setAttribute("role", "region");
            box.setAttribute("aria-label", "Diagram, scrolls sideways");
            show(box.attachShadow({ mode: "open" }), svg, css);
            if (b.box) b.box.replaceWith(box);
            // Annotations anchor to source lines, so there the source stays under the diagram.
            else if (b.pre.querySelector("[data-row]")) b.pre.before(box);
            else b.pre.replaceWith(box);
            b.box = box;
          },
          () => {},
        ),
      ),
    );
  };
  const drawn = all();
  const theme = new MutationObserver(all);
  theme.observe(document.documentElement, { attributeFilter: ["data-theme"] });
  signal.addEventListener("abort", () => theme.disconnect());
  system.addEventListener("change", all, { signal });
  return drawn;
}
