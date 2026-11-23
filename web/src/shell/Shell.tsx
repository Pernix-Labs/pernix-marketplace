import type { ComponentChildren } from "preact";
import { useEffect } from "preact/hooks";
import { live } from "../live";
import { type Match, useRoute, useRouteEffects } from "../router";
import { useStore } from "../store";
import type { ConnectionState } from "../ui/Connection";
import { useMobile } from "../ui/media";
import { MobileHeader, type MobileHeaderProps } from "./MobileHeader";
import { NoData } from "./NoData";
import { OfflineBanner } from "./OfflineBanner";
import { SessionEndedCard, SessionEndedOverlay } from "./SessionEnded";
import { SkipLink } from "./SkipLink";
import { TabBar } from "./TabBar";
import { Toasts } from "./Toasts";
import { TopBar } from "./TopBar";

let marked = false;

export function Shell({ children }: { children?: ComponentChildren }) {
  const m = useRoute();
  useRouteEffects(m);
  return <ShellView m={m}>{children}</ShellView>;
}

export function ShellView({ m, children }: { m: Match; children?: ComponentChildren }) {
  const s = useStore(live.state);
  const mobile = useMobile();
  const { route, params } = m;

  useEffect(() => {
    if (s.conn === "ready" && !marked) {
      marked = true;
      performance.mark("pernix:ready");
    }
  }, [s.conn]);

  const onOpen = route.key === "open";
  const ended = s.conn === "session-ended";
  const noSession = onOpen || s.conn === "starting" || (ended && s.board === null);
  const noData = !onOpen && s.conn === "no-data";
  const ready = s.conn === "ready";
  const connection: ConnectionState = ready
    ? "connected"
    : s.conn === "reconnecting"
      ? "reconnecting"
      : "offline";

  let head: MobileHeaderProps;
  if (noSession) head = { variant: "none" };
  else if (noData || route.header === "root" || route.header === "none")
    head = { variant: "root", connection, ready };
  else if (route.header === "detail") head = { variant: "detail", id: params.id };
  else
    head = { variant: "form", title: route.key === "item-new" ? "New item" : `Edit ${params.id}` };
  const tabs = mobile && head.variant === "root";

  let body: ComponentChildren = children;
  if (!onOpen && s.conn === "starting" && !route.loads) body = null;
  else if (noData) body = <NoData retryAt={s.retryAt} mobile={mobile} />;
  else if (!onOpen && ended && s.board === null) body = <SessionEndedCard />;

  return (
    <div class={tabs ? "px-shell px-shell--tabs" : "px-shell"}>
      <SkipLink />
      <header class="px-header">
        {mobile ? (
          <MobileHeader {...head} />
        ) : noSession ? (
          <TopBar bare />
        ) : (
          <TopBar
            connection={connection}
            active={route.nav}
            needsYou={s.needsYou}
            ready={ready}
            login={s.login}
          />
        )}
        {!onOpen && s.conn === "offline" && (
          <OfflineBanner lastDataAt={s.lastDataAt} mobile={mobile} />
        )}
      </header>
      <main id="main" tabindex={-1} aria-busy={body === null ? true : undefined}>
        {body}
      </main>
      {tabs && <TabBar active={route.nav} needsYou={s.needsYou} />}
      {!onOpen && ended && s.sessionDialog && <SessionEndedOverlay />}
      <Toasts />
    </div>
  );
}
