import "./tabs.css";
import { Link } from "../router";

export type Tab = { href: string; label: string; count?: number; active?: boolean };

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
      {tabs.map((t) => (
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
      ))}
    </nav>
  );
}
