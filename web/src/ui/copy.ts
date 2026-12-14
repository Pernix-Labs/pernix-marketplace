import "./link.css";

export const COPIED = "Copied";
export const COPY_FAILED = "Copy failed";
const SHOW_MS = 1500;
export const HOLD_MS = 3000;
const GAP = 6;

let tip: HTMLDivElement | null = null;
let live: HTMLDivElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;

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

async function write(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

function announce(msg: string) {
  const { live } = nodes();
  // cleared, then set next tick, so a repeat of the same text is announced again
  live.textContent = "";
  setTimeout(() => {
    live.textContent = msg;
  });
}

function showTip(anchor: HTMLElement, msg: string): void {
  const { tip, live } = nodes();
  tip.textContent = msg;
  tip.classList.remove("px-tip--on");
  void tip.offsetWidth; // reflow so the fade restarts
  tip.classList.add("px-tip--on");
  const r = anchor.getBoundingClientRect();
  const above = r.top - tip.offsetHeight - GAP;
  tip.style.top = `${above >= 0 ? above : r.bottom + GAP}px`;
  const half = tip.offsetWidth / 2;
  tip.style.left = `${Math.min(Math.max(r.left + r.width / 2, half + 4), innerWidth - half - 4)}px`;
  clearTimeout(timer);
  timer = setTimeout(() => {
    tip.classList.remove("px-tip--on");
    live.textContent = "";
  }, SHOW_MS);
}

/** R2.3-R2.8: copy `text`, then the tooltip above `anchor` (below when no room); a repeat restarts it. */
export async function copyWithTip(anchor: HTMLElement, text: string): Promise<void> {
  const n = ++seq;
  const ok = await write(text);
  if (n !== seq) return; // a newer activation owns the tip
  announce(ok ? COPIED : COPY_FAILED);
  showTip(anchor, ok ? COPIED : COPY_FAILED);
}

export async function copyFrom(btn: HTMLButtonElement, text: string): Promise<void> {
  const ok = await write(text);
  announce(ok ? COPIED : COPY_FAILED);
  if (!ok) return showTip(btn, COPY_FAILED);
  btn.classList.add("px-copy--done");
  btn.disabled = true;
  setTimeout(() => {
    btn.classList.remove("px-copy--done");
    btn.disabled = false;
  }, HOLD_MS);
}

export function copyButtonEl(text: string): HTMLButtonElement {
  const b = document.createElement("button");
  b.type = "button";
  b.className = "px-copy";
  b.setAttribute("aria-label", `Copy ${text}`);
  b.dataset.copy = text;
  return b;
}
