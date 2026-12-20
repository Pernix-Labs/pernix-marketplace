import "./system.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { InProgressView } from "../api";
import { openMessage, prefetchForm } from "../form/lazy";
import { useLive } from "../live";
import { loader, takeSkeletonFocus } from "../pages/lazy";
import { RECONNECT } from "../threads/title";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { AutoApproveDefault, AutoMergeDefault } from "./AutoMergeDefault";
import { CardsPerColumn } from "./CardsPerColumn";
import { Limit } from "./Limit";
import { ago } from "./model";
import { Network } from "./Network";
import { type Got, usePoll } from "./poll";

const defaults = loader(() => import("./RoleDefaults"));

function Roles({ mobile }: { mobile: boolean }) {
  const [m, setM] = useState<typeof import("./RoleDefaults") | "failed" | null>(null);
  const load = () => {
    setM(null);
    defaults.load().then(setM, () => setM("failed"));
  };
  useEffect(load, []);
  if (m && m !== "failed") return <m.RoleDefaults mobile={mobile} />;
  return (
    <div class="px-sys__card px-sys__card--wide">
      {m ? (
        <div role="alert" class="px-sys__limitact">
          <p class="px-sys__hint">Can't load the default agents</p>
          <Button size={mobile ? "touch" : "sm"} onClick={load}>
            Retry
          </Button>
        </div>
      ) : (
        <Skeleton />
      )}
    </div>
  );
}

export function SettingsPage() {
  const { writable } = useLive();
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  const [got, failed, retry] = usePoll();
  const [limit, setLimit] = useState<{ v: InProgressView; from: Got } | null>(null);
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  useNow();
  const now = Date.now();
  // The PUT answer stands until the next read lands.
  const inProgress = limit && limit.from === got ? limit.v : got?.s.inProgress;

  return (
    <div class="px-sys">
      <header class="px-sys__head">
        <h1 ref={h1} class="px-page__title" tabindex={-1}>
          Settings
        </h1>
        <IconButton
          icon="send"
          label="Ask the foreman to change settings"
          variant="secondary"
          size={mobile ? "touch" : "md"}
          disabled={!writable}
          onClick={() => openMessage("settings")}
          onPointerEnter={prefetchForm}
          onFocus={prefetchForm}
        />
      </header>
      {failed && (
        <Banner
          tone="error"
          role="alert"
          size={mobile ? "mobile" : "desktop"}
          title={got ? "Can't refresh the settings" : "Can't load the settings"}
          action={
            <Button size={mobile ? "touch" : "sm"} onClick={retry}>
              Retry
            </Button>
          }
        >
          {got && `Showing the check from ${ago(got.at, now)}.`}
        </Banner>
      )}
      {/* The Limit card shows the hint itself; show it once. */}
      {!writable && !inProgress && <p class="px-sys__hint">{RECONNECT}</p>}
      <div class="px-sys__cards">
        {inProgress ? (
          <Limit
            view={inProgress}
            mobile={mobile}
            onSet={(v) => got && setLimit({ v, from: got })}
          />
        ) : (
          !got &&
          !failed && (
            <div class="px-sys__card" aria-hidden="true">
              <Skeleton />
              <Skeleton />
            </div>
          )
        )}
        <CardsPerColumn mobile={mobile} />
        <AutoMergeDefault now={now} />
        <AutoApproveDefault now={now} />
        <Roles mobile={mobile} />
        <Network mobile={mobile} tick={got} />
      </div>
    </div>
  );
}
