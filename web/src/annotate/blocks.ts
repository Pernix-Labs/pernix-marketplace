export type Block = { from: number; to: number; html: string };
export type Unit = { from: number; to: number };
/** `whole`: the block is its own single unit (no line units inside). */
export type DocBlock = Block & { first: number; count: number; whole: boolean };
export type Doc = { blocks: DocBlock[]; units: Unit[] };

/** The slice of `Element` `parseBlocks` reads, so tests need no DOM; without `querySelectorAll` `parseDoc` keeps block units. */
export type El = {
  tagName: string;
  getAttribute(name: string): string | null;
  innerHTML: string;
  querySelectorAll?(selectors: string): Iterable<Element>;
};
export type Parse = (html: string) => Iterable<El>;

// DOMParser documents are inert: scripts never run, nothing loads.
export const domParse: Parse = (html) =>
  new DOMParser().parseFromString(html, "text/html").body.children;

export function parseBlocks(html: string, parse: Parse = domParse): Block[] {
  const out: Block[] = [];
  for (const el of parse(html)) {
    if (el.tagName.toLowerCase() !== "div") continue;
    const m = /^(\d+)-(\d+)$/.exec(el.getAttribute("data-l") ?? "");
    if (!m) continue;
    out.push({ from: Number(m[1]), to: Number(m[2]), html: el.innerHTML });
  }
  return out;
}

const span = (v: string | null): Unit | null => {
  const m = /^(\d+)-(\d+)$/.exec(v ?? "");
  return m ? { from: Number(m[1]), to: Number(m[2]) } : null;
};

export function parseDoc(html: string, parse: Parse = domParse): Doc {
  const blocks: DocBlock[] = [];
  const all: Unit[] = [];
  // Snapshot: paragraph rewrites invalidate a live HTMLCollection, making each step rescan.
  for (const el of [...parse(html)]) {
    if (el.tagName.toLowerCase() !== "div") continue;
    const b = span(el.getAttribute("data-l"));
    if (!b) continue;
    // `holds`: a marked element with a marked descendant, a container unless it is an <li>.
    type Entry = { u: Unit; els: Element[]; li?: boolean; holds?: boolean };
    const entries: Entry[] = [];
    const add = (u: Unit, els: Element[]) => entries.push({ u, els });
    const para = (p: Element, r: Unit, marked: boolean) => {
      const texts: Text[] = [];
      const collect = (n: Node) => {
        if (n.nodeType === 3) texts.push(n as Text);
        else for (const c of n.childNodes) collect(c);
      };
      collect(p);
      let line = 0;
      const seen = new Set<number>();
      for (const t of texts)
        t.data.split("\n").forEach((s, k) => {
          if (k) line++;
          if (s) seen.add(line);
        });
      if (line !== r.to - r.from || seen.size !== line + 1) {
        if (marked) add(r, [p]);
        return;
      }
      const lines: Element[][] = Array.from({ length: line + 1 }, () => []);
      line = 0;
      for (const t of texts) {
        const parts = t.data.split("\n");
        const afterBr = (t.previousSibling as Element | null)?.tagName === "BR";
        const out: (Node | string)[] = [];
        parts.forEach((s, k) => {
          if (k) {
            line++;
            if (!(k === 1 && !parts[0] && afterBr)) out.push(p.ownerDocument.createElement("br"));
          }
          if (!s) return;
          const e = p.ownerDocument.createElement("span");
          e.textContent = s;
          lines[line].push(e);
          out.push(e);
        });
        t.replaceWith(...out);
      }
      for (const [k, els] of lines.entries()) add({ from: r.from + k, to: r.from + k }, els);
    };
    const open: (Entry & { el: Element })[] = [];
    let inPara: Element | null = null;
    for (const e of el.querySelectorAll?.("[data-sl], p") ?? []) {
      if (inPara?.contains(e)) continue;
      while (open.length && !open[open.length - 1].el.contains(e)) open.pop();
      const s = span(e.getAttribute("data-sl"));
      const own = s && s.from <= s.to && s.from >= b.from && s.to <= b.to ? s : null;
      const tag = e.tagName.toLowerCase();
      if (own) for (const o of open) o.holds = true;
      if (tag === "p" && (own || e.parentElement === el)) {
        inPara = e;
        para(e, own ?? b, !!own);
      } else if (own) {
        const x = { u: own, els: [e], el: e, li: tag === "li" };
        entries.push(x);
        open.push(x);
      }
    }
    const kept = entries.filter((x) => x.li || !x.holds);
    const units = kept.map((x) => x.u);
    const first = all.length;
    for (const [k, x] of kept.entries())
      for (const e of x.els) e.setAttribute("data-row", String(first + k));
    const whole = !units.length;
    const blk = { ...b, html: el.innerHTML, first, count: Math.max(units.length, 1), whole };
    if (whole) all.push(blk);
    else for (const u of units) all.push(u);
    blocks.push(blk);
  }
  return { blocks, units: all };
}
