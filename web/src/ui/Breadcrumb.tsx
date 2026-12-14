import type { ComponentChildren } from "preact";
import "./crumbs.css";
import { Link } from "../router";
import { Icon } from "./Icon";

export type Crumb = { label: ComponentChildren; href?: string };

export function Breadcrumb({ items }: { items: Crumb[] }) {
  const last = items.length - 1;
  return (
    <nav class="px-crumbs" aria-label="Breadcrumb">
      {items.map((c, i) =>
        i === last ? (
          <span key={i} class="px-crumbs__current" aria-current="page">
            {c.label}
          </span>
        ) : (
          <span key={i} class="px-crumbs__step">
            {c.href === undefined ? c.label : <Link href={c.href}>{c.label}</Link>}
            <Icon name="chevron-right" />
          </span>
        ),
      )}
    </nav>
  );
}
