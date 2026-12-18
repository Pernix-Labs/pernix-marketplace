/** DOM range of `quote` in the text under `root`, white space folded; the first match `near` accepts wins, else the first. */
export function findQuote(root: Node, quote: string, near?: (n: Node) => boolean): Range | null {
  const want = quote.replace(/\s+/g, " ").trim();
  if (!want) return null;
  const walk = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  let text = "";
  const at: [Text, number][] = [];
  let space = true;
  for (let n = walk.nextNode() as Text | null; n; n = walk.nextNode() as Text | null) {
    if (n.parentElement?.closest("button")) continue;
    for (let i = 0; i < n.data.length; i++) {
      const blank = /\s/.test(n.data[i]);
      if (blank && space) continue;
      space = blank;
      text += blank ? " " : n.data[i];
      at.push([n, i]);
    }
  }
  let hit = -1;
  for (let k = text.indexOf(want); k >= 0; k = text.indexOf(want, k + 1)) {
    if (hit < 0) hit = k;
    if (near?.(at[k][0])) {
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
