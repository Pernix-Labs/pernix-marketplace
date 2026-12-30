import type { ComponentChildren } from "preact";
import { useEffect, useLayoutEffect, useRef } from "preact/hooks";

export const scrollerOf = (el: Element): HTMLElement =>
  el.closest<HTMLElement>(".px-dialog__body, .px-sheet__body") ?? document.documentElement;

/** Keeps the line the reader reads in place where the browser does not (Safari); both together move it twice. */
export function keepLine(sc: HTMLElement, by: number): void {
  if (by && sc.scrollTop > 0 && !CSS.supports("overflow-anchor", "auto"))
    sc.scrollBy({ top: by, behavior: "instant" });
}

const isText = (n: EventTarget | null) =>
  n instanceof HTMLTextAreaElement ||
  (n instanceof HTMLInputElement &&
    !/^(checkbox|radio|button|submit|reset|file|range|color)$/.test(n.type));

/** Header and tabs, fixed above the content. A component: `ItemPage` shows a skeleton first, so a hook there never sees the box. */
export function ItemTop({
  id,
  tab,
  children,
}: {
  id: string;
  tab: string;
  children: ComponentChildren;
}) {
  const box = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = box.current;
    if (!el) return;
    const sc = scrollerOf(el);
    // The app bar over the page; it grows by the offline banner. In a dialog nothing lies over the top.
    const bar =
      sc === document.documentElement ? document.querySelector<HTMLElement>(".px-header") : null;
    const height = () => el.offsetHeight + (bar?.offsetHeight ?? 0);
    let was = height();
    const publish = () => {
      sc.style.setProperty("--px-item-top", `${el.offsetHeight}px`);
      if (bar) sc.style.setProperty("--px-head", `${bar.offsetHeight}px`);
    };
    publish();
    const ro = new ResizeObserver(() => {
      const by = height() - was;
      publish();
      if (!by) return;
      was += by;
      keepLine(sc, by);
    });
    ro.observe(el);
    if (bar) ro.observe(bar);
    return () => {
      ro.disconnect();
      sc.style.removeProperty("--px-item-top");
      sc.style.removeProperty("--px-head");
    };
  }, [id]);
  useLayoutEffect(() => {
    const sc = box.current && scrollerOf(box.current);
    if (sc && sc !== document.documentElement) sc.scrollTop = 0;
  }, [tab]);
  // R5.3: on touch the top lets go while someone types. Back by a click, not by blur: it would come between press and click and take the tap from "Reply".
  useEffect(() => {
    const item = box.current?.closest<HTMLElement>(".px-item");
    if (!item) return;
    const focus = (e: FocusEvent) => {
      const el = e.target as Element;
      const top = box.current;
      // Text in a dialog over the item scrolls there, not here.
      if (top && isText(el) && !top.contains(el) && scrollerOf(el) === scrollerOf(top))
        item.dataset.typing = "";
    };
    const click = () => {
      if (!isText(document.activeElement)) delete item.dataset.typing;
    };
    item.addEventListener("focusin", focus);
    document.addEventListener("click", click);
    return () => {
      item.removeEventListener("focusin", focus);
      document.removeEventListener("click", click);
    };
  }, []);
  return (
    <div class="px-item__top" ref={box}>
      {children}
    </div>
  );
}
