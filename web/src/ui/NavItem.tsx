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
  onIntent?: () => void;
};

export function NavItem({
  href,
  onClick,
  icon,
  label,
  active = false,
  count,
  onIntent,
}: NavItemProps) {
  return (
    <a
      href={href}
      onClick={onClick}
      onPointerEnter={onIntent}
      onFocus={onIntent}
      class={active ? "px-nav px-nav--active" : "px-nav"}
      aria-current={active ? "page" : undefined}
      aria-label={count !== undefined ? `${label}, ${count} waiting` : undefined}
    >
      <Icon name={icon} />
      <span>{label}</span>
      {count !== undefined && " "}
      {count !== undefined && (
        <span aria-hidden="true">
          <CountBadge count={count} tone="alert" />
        </span>
      )}
    </a>
  );
}
