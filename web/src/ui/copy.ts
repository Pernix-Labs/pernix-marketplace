import "./link.css";

export const COPIED = "Copied";
export const COPY_FAILED = "Copy failed";
const SHOW_MS = 1500;
const GAP = 6;

let tip: HTMLDivElement | null = null;
let live: HTMLDivElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;

function nodes() {
  if (!tip || !live) {
    tip = document.createElement("div");
    tip.className = "px-tip";
    tip.setAttribute("aria-hidden", "true");
    live = document.createElement("div");
    live.className = "px-sr-only";
    live.setAttribute("role", "status");
    live.setAttribute("aria-live", "polite");
    document.body.append(tip, live);
  }
  return { tip, live };
}

/** R2.3-R2.8: copy `text`, then one fixed tooltip above `anchor` (below when no room); a repeat restarts it. */
export async function copyWithTip(anchor: HTMLElement, text: string): Promise<void> {
  let msg = COPIED;
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    msg = COPY_FAILED;
  }
  const { tip, live } = nodes();
  tip.textContent = msg;
  live.textContent = msg;
  tip.classList.remove("px-tip--on");
  void tip.offsetWidth; // reflow so the fade restarts
  tip.classList.add("px-tip--on");
  const r = anchor.getBoundingClientRect();
  const above = r.top - tip.offsetHeight - GAP;
  tip.style.top = `${above >= 0 ? above : r.bottom + GAP}px`;
  tip.style.left = `${r.left + r.width / 2}px`;
  clearTimeout(timer);
  timer = setTimeout(() => {
    tip.classList.remove("px-tip--on");
    live.textContent = "";
  }, SHOW_MS);
}
