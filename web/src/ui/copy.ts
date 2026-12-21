import "./link.css";

export const COPIED = "Copied";
export const COPY_FAILED = "Copy failed";
const SHOW_MS = 1500;
export const HOLD_MS = 3000;
/** Marks the one live region, which a dialog leaves reachable (see `inertOutside`). */
export const LIVE_ATTR = "data-copy-live";
const GAP = 6;

let tip: HTMLDivElement | null = null;
let live: HTMLDivElement | null = null;
let timer: ReturnType<typeof setTimeout> | undefined;
let seq = 0;
// Buttons whose copy is in flight or inside its 3 s hold: a press there does nothing.
const held = new WeakSet<HTMLElement>();

function nodes() {
  if (!tip || !live) {
    tip = document.createElement("div");
    tip.className = "px-tip";
    tip.setAttribute("aria-hidden", "true");
    live = document.createElement("div");
    live.className = "px-sr-only";
    live.setAttribute("role", "status");
    live.setAttribute("aria-live", "polite");
    live.setAttribute(LIVE_ATTR, "");
    document.body.append(tip, live);
  }
  return { tip, live };
}

/** Copies through a hidden, selected field: browsers offer `navigator.clipboard` only on a secure page. */
function copyField(text: string): boolean {
  const had = document.activeElement as HTMLElement | null;
  const sel = getSelection();
  const { anchorNode, anchorOffset = 0, focusNode, focusOffset = 0 } = sel ?? {};
  const field = document.createElement("textarea");
  field.value = text;
  field.readOnly = true; // no phone keyboard
  field.className = "px-sr-only";
  field.style.position = "fixed";
  field.style.top = "0";
  field.style.whiteSpace = "pre"; // px-sr-only's nowrap drops indentation from the copied text
  field.style.fontSize = "16px"; // iPhones zoom in on a focused field with smaller text
  document.body.append(field);
  try {
    field.focus({ preventScroll: true });
    field.setSelectionRange(0, text.length);
    return document.execCommand("copy");
  } finally {
    field.remove();
    if (anchorNode && focusNode)
      sel?.setBaseAndExtent(anchorNode, anchorOffset, focusNode, focusOffset);
    else sel?.removeAllRanges();
    had?.focus({ preventScroll: true });
  }
}

/** The one clipboard write of the app; false when both ways fail. Call it inside the click. */
export async function copyText(text: string): Promise<boolean> {
  try {
    // No await before the field when the API is missing: the browser allows it only inside the click.
    if (navigator.clipboard) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // refused: try the field
  }
  try {
    return copyField(text);
  } catch {
    return false;
  }
}

export function announce(msg: string) {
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
  const ok = await copyText(text);
  if (n !== seq) return; // a newer activation owns the tip
  announce(ok ? COPIED : COPY_FAILED);
  showTip(anchor, ok ? COPIED : COPY_FAILED);
}

export async function copyFrom(btn: HTMLButtonElement, text: string): Promise<void> {
  if (held.has(btn)) return;
  held.add(btn);
  const ok = await copyText(text);
  announce(ok ? COPIED : COPY_FAILED);
  if (!ok) {
    held.delete(btn);
    return showTip(btn, COPY_FAILED);
  }
  // aria-disabled, not disabled: a disabled button drops focus to the body.
  btn.classList.add("px-copy--done");
  btn.setAttribute("aria-disabled", "true");
  setTimeout(() => {
    btn.classList.remove("px-copy--done");
    btn.removeAttribute("aria-disabled");
    held.delete(btn);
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
