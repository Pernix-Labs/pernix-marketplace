export type Block = { from: number; to: number; html: string };

/** The slice of `Element` `parseBlocks` reads, so tests need no DOM. */
export type El = { tagName: string; getAttribute(name: string): string | null; innerHTML: string };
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
