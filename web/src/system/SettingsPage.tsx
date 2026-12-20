import "./system.css";
import "./settings.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { InProgressView } from "../api";
import { openMessage, prefetchForm } from "../form/lazy";
import { useLive } from "../live";
import { loader, takeSkeletonFocus } from "../pages/lazy";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { AutoApproveDefault, AutoMergeDefault } from "./AutoMergeDefault";
import { CardsPerColumn } from "./CardsPerColumn";
import { LIMIT_NAME, Limit } from "./Limit";
import { ago } from "./model";
import { Network } from "./Network";
import { inName } from "./NumberSetting";
import { type Got, usePoll } from "./poll";
import { Group, Line } from "./Row";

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
  const { board, conn, writable } = useLive();
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  const [got, failed, retry, changed] = usePoll();
  const [limit, setLimit] = useState<{ v: InProgressView; from: Got | null } | null>(null);
  const latest = useRef(got);
  latest.current = got;
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  useNow();
  const now = Date.now();
  // The answer of a save stands until the next read lands.
  const inProgress = limit && limit.from === got ? limit.v : got?.s.inProgress;

  return (
    <div class="px-set">
      <header class="px-set__head">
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
        {!writable && conn !== "offline" && <p class="px-set__help">Reconnect to save.</p>}
      </header>
      <Group
        id="px-set-items"
        title="Items"
        help="Auto Approve and Auto Merge are defaults: an item can have its own."
        busy={!got && !failed}
      >
        <ul class="px-set__list">
          {(!got || inProgress) && (
            <Limit
              view={inProgress}
              mobile={mobile}
              loading={!got && !failed}
              onSet={(v) => {
                setLimit({ v, from: latest.current });
                // A read that began before the save would bring the old number back.
                changed();
              }}
            >
              {failed && writable && (
                <Line
                  tone="error"
                  actions={
                    <Button
                      size={mobile ? "touch" : "sm"}
                      aria-label={`Retry ${inName(LIMIT_NAME)}`}
                      onClick={retry}
                    >
                      Retry
                    </Button>
                  }
                >
                  <span role="alert">
                    {got ? "Can't refresh the limit." : "Can't load the in-progress limit."}
                  </span>
                  {/* Outside the alert, or each new age is read out again. */}
                  {got && ` Showing the check from ${ago(got.at, now)}.`}
                </Line>
              )}
            </Limit>
          )}
          <AutoApproveDefault mobile={mobile} tick={got} />
          <AutoMergeDefault mobile={mobile} tick={got} />
        </ul>
      </Group>
      <Group id="px-set-board" title="Board" busy={board === null && conn === "starting"}>
        <ul class="px-set__list">
          <CardsPerColumn mobile={mobile} />
        </ul>
      </Group>
      <Roles mobile={mobile} />
      <Network mobile={mobile} tick={got} />
    </div>
  );
}
