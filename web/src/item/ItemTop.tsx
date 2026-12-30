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
    let was = el.offsetHeight;
    const publish = () => sc.style.setProperty("--px-item-top", `${was}px`);
    publish();
    const ro = new ResizeObserver(() => {
      const by = el.offsetHeight - was;
      if (!by) return;
      was += by;
      publish();
      keepLine(sc, by);
    });
    ro.observe(el);
    return () => {
      ro.disconnect();
      sc.style.removeProperty("--px-item-top");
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
      if (isText(e.target) && !box.current?.contains(e.target as Node)) item.dataset.typing = "";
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
