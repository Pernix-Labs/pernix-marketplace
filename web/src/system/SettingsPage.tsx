import "./system.css";
import "./settings.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { InProgressView } from "../api";
import { openMessage, prefetchForm } from "../form/lazy";
import { useLive } from "../live";
import { loader, takeSkeletonFocus } from "../pages/lazy";
import { ROLE_NAMES } from "../text/roles";
import { useNow } from "../time";
import { Button } from "../ui/Button";
import { IconButton } from "../ui/IconButton";
import { useMobile } from "../ui/media";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { AutoApproveDefault, AutoMergeDefault } from "./AutoMergeDefault";
import { CardsPerColumn } from "./CardsPerColumn";
import { ForemanCard } from "./ForemanCard";
import { FOREMAN_HASH, follow } from "./foreman";
import { LIMIT_NAME, Limit } from "./Limit";
import { ago } from "./model";
import { Network } from "./Network";
import { inName } from "./NumberSetting";
import { type Got, usePoll } from "./poll";
import { Group, Line } from "./Row";
import { Shortcuts } from "./Shortcuts";

const defaults = loader(() => import("./RoleDefaults"));
const expertsPart = loader(() => import("./Experts"));
const modelsPart = loader(() => import("./OwnModels"));

function ModelsPart({ mobile }: { mobile: boolean }) {
  const [mod, setMod] = useState<typeof import("./OwnModels") | null>(null);
  useEffect(() => {
    modelsPart.load().then(setMod, () => {});
  }, []);
  return mod ? <mod.OwnModels mobile={mobile} /> : null;
}

function ExpertsPart({ mobile }: { mobile: boolean }) {
  const [m, setM] = useState<{ mod: typeof import("./Experts") } | "failed" | null>(null);
  const load = () => {
    setM(null);
    expertsPart.load().then(
      (mod) => setM({ mod }),
      () => setM("failed"),
    );
  };
  useEffect(() => {
    load();
  }, []);
  if (m && m !== "failed") return <m.mod.Experts mobile={mobile} />;
  return (
    <Group id="px-set-experts" title="Experts" busy={m === null}>
      {m === "failed" ? (
        <Line
          tone="error"
          alert
          actions={
            <Button size={mobile ? "touch" : "sm"} aria-label="Retry experts" onClick={load}>
              Retry
            </Button>
          }
        >
          Can't load the experts.
        </Line>
      ) : (
        <ul class="px-set__list" aria-hidden="true">
          <li class="px-set__row">
            <Skeleton />
          </li>
          <li class="px-set__row">
            <Skeleton />
          </li>
        </ul>
      )}
    </Group>
  );
}

function Agents({ mobile }: { mobile: boolean }) {
  const { writable } = useLive();
  const [m, setM] = useState<
    { mod: typeof import("./RoleDefaults"); head: boolean } | "failed" | null
  >(null);
  const load = (head: boolean) => {
    setM(null);
    defaults.load().then(
      (mod) => setM({ mod, head }),
      () => setM("failed"),
    );
  };
  useEffect(() => {
    load(false);
  }, []);
  if (m && m !== "failed")
    return (
      <m.mod.RoleDefaults
        mobile={mobile}
        Group={Group}
        Line={Line}
        grey={greyRows(mobile)}
        focusHead={m.head}
      />
    );
  return (
    <Group
      id="px-set-agents"
      title="Default agents"
      help="What each role starts with."
      side={
        <Select
          label="Applies to"
          size={mobile ? "touch" : "md"}
          disabled
          options={[{ value: "", label: "All of Pernix" }]}
          value=""
          onChange={() => {}}
        />
      }
      busy={m === null}
    >
      {m === "failed" && writable ? (
        <Line
          tone="error"
          alert
          actions={
            <Button
              size={mobile ? "touch" : "sm"}
              aria-label="Retry default agents"
              onClick={() => load(true)}
            >
              Retry
            </Button>
          }
        >
          Can't load the default agents.
        </Line>
      ) : (
        greyRows(mobile)
      )}
    </Group>
  );
}

function greyRows(mobile: boolean) {
  return (
    <ul class="px-set__list">
      {Object.values(ROLE_NAMES).map((name) => (
        <li key={name} class="px-set__role">
          <span class="px-set__rname">{name}</span>
          <span class="px-set__grey">
            <Skeleton />
          </span>
          <Button size={mobile ? "touch" : "sm"} disabled>
            Change
          </Button>
        </li>
      ))}
    </ul>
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
    if (takeSkeletonFocus()) h1.current?.focus({ preventScroll: true });
  }, []);
  // The card is the last section: follow it down until the user scrolls, types or clicks. Parts above it load late and in any order (status, network, default agents, Form help, experts).
  const rootRef = useRef<HTMLDivElement>(null);
  const cardRef = useRef<HTMLElement>(null);
  // The card's own skeleton is shorter than the loaded card: reserved space lets its top reach the viewport top from the start, so filling it moves nothing.
  const [toCard] = useState(
    () => typeof location !== "undefined" && location.hash === FOREMAN_HASH,
  );
  useLayoutEffect(() => {
    const card = cardRef.current;
    const root = rootRef.current;
    if (location.hash !== FOREMAN_HASH || !card || !root) return;
    return follow(card, root);
  }, []);
  useNow();
  const now = Date.now();
  // The answer of a save stands until the next read lands.
  const inProgress = limit && limit.from === got ? limit.v : got?.s.inProgress;

  return (
    <div class={toCard ? "px-set px-set--to-card" : "px-set"} ref={rootRef}>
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
      {/* Phone: no keyboard to press them. Unmounting ends an open recording (Shortcuts cleanup). */}
      {!mobile && <Shortcuts />}
      <Agents mobile={mobile} />
      <ExpertsPart mobile={mobile} />
      <ModelsPart mobile={mobile} />
      <Network mobile={mobile} tick={got} />
      <ForemanCard cardRef={cardRef} host={got?.s.daemon.host || null} />
    </div>
  );
}
