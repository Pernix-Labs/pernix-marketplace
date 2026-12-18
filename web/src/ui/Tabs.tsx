import "./tabs.css";
import type { ComponentChildren } from "preact";
import { useEffect, useRef } from "preact/hooks";
import { Link } from "../router";

export type Tab = {
  href: string;
  label: string;
  count?: number;
  active?: boolean;
  pips?: ComponentChildren;
};

export function Tabs({
  label,
  tabs,
  size = "md",
}: {
  label: string;
  tabs: Tab[];
  size?: "md" | "touch";
}) {
  const nav = useRef<HTMLElement>(null);
  const active = tabs.findIndex((t) => t.active);
  // The tab the page opened on (Open assignments, a deep link) may sit past the strip's edge: bring it in.
  useEffect(() => {
    const box = nav.current;
    const cur = box?.querySelector<HTMLElement>('[aria-current="page"]');
    if (!box || !cur) return;
    const a = cur.getBoundingClientRect();
    const b = box.getBoundingClientRect();
    if (a.left < b.left || a.right > b.right)
      box.scrollLeft += a.left - b.left - (b.width - a.width) / 2;
  }, [active]);
  return (
    <nav ref={nav} class={`px-tabs px-tabs--${size}`} aria-label={label}>
      {tabs.map((t) => {
        const link = (
          <Link
            key={t.href}
            class="px-tabs__tab"
            href={t.href}
            aria-current={t.active ? "page" : undefined}
          >
            <span class="px-tabs__label">
              {t.label}
              {t.count !== undefined && <span class="px-tabs__count">{t.count}</span>}
            </span>
          </Link>
        );
        return t.pips ? (
          <span key={t.href} class="px-tabs__group">
            {link}
            {t.pips}
          </span>
        ) : (
          link
        );
      })}
    </nav>
  );
}
