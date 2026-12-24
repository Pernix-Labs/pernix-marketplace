import { Link } from "../router";
import { type Nav, PREFETCH } from "../routes";
import { CountBadge } from "../ui/CountBadge";
import { Icon } from "../ui/Icon";
import type { IconName } from "../ui/icons";
import { useKeys } from "./keys";

type Dest = { nav: Nav; href: string; label: string; icon: IconName };

export const DESTS: Dest[] = [
  { nav: "board", href: "/board", label: "Board", icon: "board" },
  { nav: "needs-you", href: "/needs-you", label: "Needs you", icon: "inbox" },
  { nav: "projects", href: "/projects", label: "Projects", icon: "folder" },
  { nav: "system", href: "/system", label: "System", icon: "pulse" },
  { nav: "settings", href: "/settings", label: "Settings", icon: "sliders" },
];

export function TabBar({ active, needsYou }: { active: Nav | null; needsYou: number }) {
  const k = useKeys();
  return (
    <nav class="px-tabbar" aria-label="Main">
      {DESTS.map((d) => {
        const on = d.nav === active;
        const count = d.nav === "needs-you" && needsYou > 0 ? needsYou : 0;
        return (
          <Link
            key={d.nav}
            href={d.href}
            onPointerEnter={PREFETCH[d.nav]}
            onFocus={PREFETCH[d.nav]}
            class={on ? "px-tab px-tab--active" : "px-tab"}
            aria-current={on ? "page" : undefined}
            aria-label={count > 0 ? `${d.label}, ${count} waiting` : undefined}
            {...k(d.nav)}
          >
            {/* Label first in the DOM so the visible text reads in the order of the name (WCAG 2.5.3); CSS order keeps the icon on top. */}
            <span>{d.label}</span>{" "}
            <span class="px-tab__icon">
              <Icon name={d.icon} />
              {count > 0 && (
                <span class="px-tab__badge" aria-hidden="true">
                  <CountBadge count={count} tone="alert" />
                </span>
              )}
            </span>
          </Link>
        );
      })}
    </nav>
  );
}
