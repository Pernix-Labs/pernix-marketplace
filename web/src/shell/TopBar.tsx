import { openMessage, prefetchForm } from "../form/lazy";
import { useLive } from "../live";
import { barControl, shownProjects } from "../pause/lazy";
import { navigate, useRoute } from "../router";
import { type Nav, PREFETCH } from "../routes";
import { Button } from "../ui/Button";
import { Connection, type ConnectionState } from "../ui/Connection";
import { IconButton } from "../ui/IconButton";
import { LogoMark } from "../ui/LogoMark";
import { NavItem } from "../ui/NavItem";
import { AvatarMenu } from "./AvatarMenu";
import { useKeys } from "./keys";
import { DESTS } from "./TabBar";

export function Brand({ sub = true }: { sub?: boolean }) {
  return (
    <div class="px-brand">
      <LogoMark class="px-brand__mark" />
      <span class="px-brand__name">Pernix</span>
      {sub && <span class="px-brand__sub">Mission Control</span>}
    </div>
  );
}

function follow(e: MouseEvent) {
  if (e.button !== 0 || e.metaKey || e.ctrlKey || e.shiftKey || e.altKey) return;
  e.preventDefault();
  navigate((e.currentTarget as HTMLAnchorElement).getAttribute("href") ?? "/board");
}

export type TopBarProps = {
  connection: ConnectionState;
  active: Nav | null;
  needsYou: number;
  ready: boolean;
  login: string | null;
};

export function TopBar(props: TopBarProps | { bare: true }) {
  const k = useKeys();
  const { board, system } = useLive();
  const m = useRoute();
  if ("bare" in props) {
    return (
      <div class="px-topbar">
        <Brand />
      </div>
    );
  }
  const { connection, active, needsYou, ready, login } = props;
  const { open, ...bar } = barControl(board, system, shownProjects(m, board, system));
  return (
    <div class="px-topbar">
      <Brand />
      <nav class="px-topbar__nav" aria-label="Main">
        {DESTS.map((d) => (
          <NavItem
            key={d.nav}
            href={d.href}
            onClick={follow}
            onIntent={PREFETCH[d.nav]}
            keys={k(d.nav)}
            icon={d.icon}
            label={d.label}
            active={d.nav === active}
            count={d.nav === "needs-you" && needsYou > 0 ? needsYou : undefined}
          />
        ))}
      </nav>
      <div class="px-topbar__end">
        <Connection state={connection} />
        <IconButton {...bar} variant="secondary" disabled={!ready} onClick={open} />
        <Button
          disabled={!ready}
          {...k("new-item")}
          onClick={() => openMessage("new-item")}
          onPointerEnter={prefetchForm}
          onFocus={prefetchForm}
        >
          New item
        </Button>
        <AvatarMenu login={login} />
      </div>
    </div>
  );
}
