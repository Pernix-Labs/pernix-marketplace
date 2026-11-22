import { CountBadge } from "./CountBadge";
import { Icon } from "./Icon";
import type { IconName } from "./icons";

export type NavItemProps = {
  href: string;
  onClick?: (e: MouseEvent) => void;
  icon: IconName;
  label: string;
  active?: boolean;
  count?: number;
};

export function NavItem({ href, onClick, icon, label, active = false, count }: NavItemProps) {
  return (
    <a
      href={href}
      onClick={onClick}
      class={active ? "px-nav px-nav--active" : "px-nav"}
      aria-current={active ? "page" : undefined}
    >
      <Icon name={icon} />
      <span>{label}</span>
      {count !== undefined && (
        <>
          <span aria-hidden="true">
            <CountBadge count={count} tone="alert" />
          </span>
          <span class="px-sr-only">, {count} waiting</span>
        </>
      )}
    </a>
  );
}
