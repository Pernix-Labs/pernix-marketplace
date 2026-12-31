import { createPortal, type RefObject, type VNode } from "preact";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { ItemType } from "../api";
import { LineIcon } from "../board/glyphs";
import { typeLabel } from "../text/labels";
import { Icon } from "../ui/Icon";
import { Popover } from "../ui/Popover";

const GAP = 6;
const ICON = 16;
const MORE = 66;

export type RowChip = { key: string; text: string; el: VNode };

/** Holds a popup below its button, outside the top: the top lies under the app bar. */
export function Over({
  anchor,
  children,
}: {
  anchor: RefObject<HTMLElement | null>;
  children: VNode;
}) {
  const box = useRef<HTMLDivElement>(null);
  // Set in render too: the popup reads its place before an effect here runs.
  const at = () => {
    const r = anchor.current?.getBoundingClientRect();
    return (
      r && {
        top: `${r.top}px`,
        left: `${r.left}px`,
        width: `${r.width}px`,
        height: `${r.height}px`,
      }
    );
  };
  useLayoutEffect(() => {
    const top = anchor.current?.closest(".px-item__top");
    const place = () => {
      if (box.current) Object.assign(box.current.style, at());
    };
    // Capture: before the popup reads its place.
    addEventListener("resize", place, true);
    const size = new ResizeObserver(place);
    if (top) size.observe(top);
    return () => {
      removeEventListener("resize", place, true);
      size.disconnect();
    };
  }, []);
  return (
    <div ref={box} class="px-over" style={at()}>
      {children}
    </div>
  );
}

/** What stands in the row: `lead` 2 is type icon and status, 1 the status, 0 none of them; `n` is the number of chips. */
function split(room: number, more: number, status: number, chips: readonly number[]) {
  const fits = (lead: number, n: number) => {
    const parts = [
      ...(lead === 2 ? [ICON] : []),
      ...(lead ? [status] : []),
      ...chips.slice(0, n),
      ...(n < chips.length || !lead ? [more] : []),
    ];
    return parts.reduce((a, b) => a + b, GAP * (parts.length - 1)) <= room;
  };
  let n = chips.length;
  if (fits(2, n)) return { lead: 2, n };
  const first = Math.min(1, n);
  const lead = fits(2, first) ? 2 : fits(1, first) ? 1 : 0;
  while (n > first && !fits(lead, n)) n--;
  return { lead, n };
}

export function ChipRow({
  type,
  status,
  chips,
}: {
  type: ItemType;
  status: RowChip;
  chips: RowChip[];
}) {
  const row = useRef<HTMLDivElement>(null);
  const more = useRef<HTMLButtonElement>(null);
  const list = useRef<HTMLDivElement>(null);
  const widths = useRef(new Map<string, number>());
  const last = useRef({ lead: 2, n: 0 });
  const reserve = useRef(MORE);
  const focused = useRef<Element | null>(null);
  const [room, setRoom] = useState(0);
  const [open, setOpen] = useState(false);
  const [, again] = useState({});

  const sizes = chips.map((c) => widths.current.get(c.text));
  const first = widths.current.get(status.text);
  const known = room > 0 && first !== undefined && sizes.every((w) => w !== undefined);
  if (known) last.current = split(room, reserve.current, first, sizes as number[]);
  // An unknown width while the popup is open: all stay where they are and are read there.
  const { lead, n } = known || open ? last.current : { lead: 2, n: chips.length };
  const rest = [...(lead ? [] : [status]), ...chips.slice(n)];
  const button = rest.length > 0 || (open && !known);

  const holds = (el: Element | null) =>
    !!el && (!!row.current?.contains(el) || !!list.current?.contains(el));
  const title = () => row.current?.closest(".px-ihead")?.querySelector<HTMLElement>("h1");

  useLayoutEffect(() => {
    const width = row.current?.clientWidth ?? 0;
    if (!known && width > 0) {
      for (const box of [row.current, list.current])
        for (const el of box?.querySelectorAll<HTMLElement>("[data-chip]") ?? [])
          widths.current.set(el.dataset.chip ?? "", el.getBoundingClientRect().width);
      setRoom(width);
      again({});
    }
    // A wide font needs more than the usual room for "x More".
    const wide = Math.ceil(more.current?.getBoundingClientRect().width ?? 0);
    if (wide > reserve.current) {
      reserve.current = wide;
      again({});
    }
    if (open && !button) setOpen(false);
    const at = document.activeElement;
    if (focused.current && !focused.current.isConnected && (!at || at === document.body))
      (more.current ?? title())?.focus({ preventScroll: true });
    focused.current = holds(document.activeElement) ? document.activeElement : null;
  });
  useLayoutEffect(
    () => () => {
      if (holds(document.activeElement)) title()?.focus({ preventScroll: true });
    },
    [],
  );
  useEffect(() => {
    const ac = new AbortController();
    const size = new ResizeObserver(() => setRoom(row.current?.clientWidth ?? 0));
    if (row.current) size.observe(row.current);
    void document.fonts.ready.then(() => {
      if (ac.signal.aborted) return;
      widths.current.clear();
      again({});
    });
    const on = (e: Event) => {
      const t = e.type === "focusin" ? (e.target as Element) : null;
      focused.current = holds(t) ? t : null;
    };
    // A press on nothing takes the focus away by intent, so it is not brought back.
    for (const name of ["focusin", "pointerdown"])
      document.addEventListener(name, on, { capture: true, signal: ac.signal });
    return () => {
      ac.abort();
      size.disconnect();
    };
  }, []);

  const chip = (c: RowChip) => (
    <span key={c.key} class="px-chips__chip" data-chip={c.text}>
      {c.el}
    </span>
  );
  const layer = row.current?.closest(".px-item");
  return (
    <div ref={row} class={`px-ihead__meta px-chips${known || open ? "" : " px-chips--measure"}`}>
      {lead === 2 ? (
        <span class="px-chips__type" role="img" aria-label={typeLabel(type)}>
          <LineIcon name={type} />
        </span>
      ) : (
        <span class="px-sr-only">{typeLabel(type)}</span>
      )}
      {lead > 0 && chip(status)}
      {chips.slice(0, n).map(chip)}
      {button && (
        <button
          ref={more}
          type="button"
          class="px-chips__more"
          aria-label={`${rest.length} More ${rest.length === 1 ? "chip" : "chips"}`}
          aria-haspopup="dialog"
          aria-expanded={open}
          onClick={() => setOpen(!open)}
        >
          {rest.length} More
          <Icon name="chevron-down" />
        </button>
      )}
      {open &&
        button &&
        layer &&
        createPortal(
          <Over anchor={row}>
            <Popover label="More chips" opener={more} onClose={() => setOpen(false)}>
              {/* biome-ignore lint/a11y/useKeyWithClickEvents lint/a11y/noStaticElementInteractions: hears the clicks of the links in it, Enter on a link is a click too */}
              <div
                ref={list}
                class="px-chips__list"
                // Link prevents the default only when it goes to its target here, not in a new tab.
                onClick={(e) => e.defaultPrevented && setOpen(false)}
              >
                {rest.map(chip)}
              </div>
            </Popover>
          </Over>,
          layer,
        )}
    </div>
  );
}
