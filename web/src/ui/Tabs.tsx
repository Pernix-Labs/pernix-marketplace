import "./tabs.css";
import type { ComponentChildren } from "preact";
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
  return (
    <nav class={`px-tabs px-tabs--${size}`} aria-label={label}>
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
