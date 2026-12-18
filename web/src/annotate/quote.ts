const BLOCK = "p,li,td,th,tr,div,pre,blockquote,h1,h2,h3,h4,h5,h6";

/** Text under `root`, white space folded; a `<br>` and a cell or block edge count as white space. */
function read(root: Node, part?: Range) {
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT);
  let text = "";
  const at: [Text, number][] = [];
  let [from, to] = [-1, 0];
  let space = true;
  let br = false;
  let block: Element | null | undefined = null;
  for (let n = walk.nextNode(); n; n = walk.nextNode()) {
    if (n.nodeType !== 3) {
      br ||= n.nodeName === "BR";
      continue;
    }
    const t = n as Text;
    if (t.parentElement?.closest("button:not([data-term])")) continue;
    const b = t.parentElement?.closest(BLOCK);
    if ((br || b !== block) && !space) {
      space = true;
      text += " ";
      at.push([t, 0]);
    }
    br = false;
    block = b;
    const on = part?.intersectsNode(t);
    const lo = t === part?.startContainer ? part.startOffset : 0;
    const hi = t === part?.endContainer ? part.endOffset : t.data.length;
    for (let i = 0; i < t.data.length; i++) {
      const blank = /\s/.test(t.data[i]);
      if (blank && space) continue;
      space = blank;
      text += blank ? " " : t.data[i];
      at.push([t, i]);
      if (!on || blank || i < lo || i >= hi) continue;
      if (from < 0) from = text.length - 1;
      to = text.length;
    }
  }
  return { text, at, from, to };
}

export function quoteIn(root: Node, part: Range) {
  const { text, at, from, to } = read(root, part);
  if (from < 0) return null;
  return { quote: text.slice(from, to), k: from, first: at[from][0], last: at[to - 1][0] };
}

/** DOM range of `quote` in the text under `root`; the first match `near` accepts wins, else the first. */
export function findQuote(
  root: Node,
  quote: string,
  near?: (n: Node, k: number) => boolean,
): Range | null {
  const want = quote.replace(/\s+/g, " ").trim();
  if (!want) return null;
  const { text, at } = read(root);
  let hit = -1;
  for (let k = text.indexOf(want); k >= 0; k = text.indexOf(want, k + 1)) {
    if (hit < 0) hit = k;
    if (near?.(at[k][0], k)) {
      hit = k;
      break;
    }
  }
  if (hit < 0) return null;
  const r = document.createRange();
  const [a, b] = [at[hit], at[hit + want.length - 1]];
  r.setStart(a[0], a[1]);
  r.setEnd(b[0], b[1] + 1);
  return r;
}
