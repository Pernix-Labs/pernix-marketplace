import { useLayoutEffect, useRef, useState } from "preact/hooks";
import { Link } from "../router";
import { Icon } from "../ui/Icon";

const GAP = 8;
const EDGE = 8;

/** The "i" of "Blocked by" with a tooltip that holds a link; the tooltips of board/tips.ts hold only text. */
export function LinkTip({ id, text }: { id: string; text: string }) {
  const [open, setOpen] = useState(false);
  const wrap = useRef<HTMLSpanElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const box = useRef<HTMLSpanElement>(null);
  const back = useRef(false);
  const inside = (n: EventTarget | null) => !!wrap.current?.contains(n as Node | null);

  useLayoutEffect(() => {
    if (!open) return;
    // Always below: above, the app bar would cover the link.
    const place = () => {
      const b = box.current;
      const r = button.current?.getBoundingClientRect();
      if (!b || !r) return;
      const mid = r.left + r.width / 2;
      const left = Math.max(
        EDGE,
        Math.min(mid - b.offsetWidth / 2, innerWidth - b.offsetWidth - EDGE),
      );
      b.style.top = `${r.bottom + GAP}px`;
      b.style.left = `${left}px`;
      b.style.setProperty("--i", `${mid - left}px`);
    };
    place();
    const ac = new AbortController();
    const { signal } = ac;
    document.addEventListener(
      "keydown",
      (e) => {
        if (e.key !== "Escape") return;
        e.preventDefault();
        if (box.current?.contains(document.activeElement)) {
          back.current = true;
          button.current?.focus();
          back.current = false;
        }
        setOpen(false);
      },
      { capture: true, signal },
    );
    document.addEventListener("pointerdown", (e) => inside(e.target) || setOpen(false), {
      capture: true,
      signal,
    });
    document.addEventListener("scroll", place, { capture: true, passive: true, signal });
    addEventListener("resize", place, { signal });
    return () => ac.abort();
  }, [open, id, text]);

  return (
    <span
      ref={wrap}
      class="px-linktip"
      onPointerEnter={(e) => {
        if (e.pointerType !== "touch") setOpen(true);
      }}
      onPointerLeave={(e) => {
        if (e.pointerType !== "touch" && !inside(document.activeElement)) setOpen(false);
      }}
      onFocusOut={(e) => {
        if (!inside(e.relatedTarget)) setOpen(false);
      }}
    >
      <button
        ref={button}
        type="button"
        class="px-info"
        aria-expanded={open}
        aria-label={`Reason: ${id}${text}`}
        onClick={() => setOpen(true)}
        onFocus={(e) => {
          if (!back.current && e.currentTarget.matches(":focus-visible")) setOpen(true);
        }}
      >
        <Icon name="info" />
      </button>
      {open && (
        // biome-ignore lint/a11y/useSemanticElements: a fieldset is for form fields
        <span ref={box} class="px-cardtip px-linktip__box" role="group" aria-label="Reason">
          <Link href={`/items/${id}`}>{id}</Link>
          {text}
        </span>
      )}
    </span>
  );
}
