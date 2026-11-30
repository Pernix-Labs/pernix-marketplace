import "./system.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { InProgressView, SystemStatus } from "../api";
import { Keys } from "../client/assign";
import type { Result } from "../client/http";
import * as client from "../client/routes";
import { useLive } from "../live";
import { takeSkeletonFocus } from "../pages/lazy";
import { RECONNECT } from "../threads/title";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { CountBadge } from "../ui/CountBadge";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import { AutoApproveDefault, AutoMergeDefault } from "./AutoMergeDefault";
import { Footprint } from "./FootprintFooter";
import { footprintReport } from "./footprint";
import { Limit } from "./Limit";
import {
  ago,
  ciBanners,
  POLL_MS,
  type RepoCells,
  repoCells,
  reportText,
  retryOnce,
  type Section,
  sections,
  type Word,
} from "./model";

type Got = { s: SystemStatus; at: number };

/** D9 + design gate ruling: read every 5 s only while mounted, visible and focused; never in the background. */
function usePoll(): [Got | null, boolean, () => void] {
  const [got, setGot] = useState<Got | null>(null);
  const [failed, setFailed] = useState(false);
  const now = useRef<() => void>(() => {});
  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined;
    let busy = false;
    let alive = true;
    const shown = () => document.visibilityState === "visible" && document.hasFocus();
    let active = shown();
    const stop = () => {
      clearTimeout(timer);
      timer = undefined;
    };
    const run = async () => {
      stop();
      busy = true;
      const r = await client.system();
      busy = false;
      if (!alive) return;
      if (r.ok) setGot({ s: r.value, at: Date.now() });
      setFailed(!r.ok);
      if (active) timer = setTimeout(run, POLL_MS);
    };
    const resume = () => {
      active = shown();
      if (active && !busy && timer === undefined) void run();
    };
    const pause = () => {
      active = false;
      stop();
    };
    const vis = () => (document.visibilityState === "visible" ? resume() : pause());
    now.current = () => !busy && void run();
    document.addEventListener("visibilitychange", vis);
    addEventListener("focus", resume);
    addEventListener("blur", pause);
    resume();
    return () => {
      alive = false;
      stop();
      document.removeEventListener("visibilitychange", vis);
      removeEventListener("focus", resume);
      removeEventListener("blur", pause);
    };
  }, []);
  return [got, failed, () => now.current()];
}

const State = ({ w }: { w: Word }) => (
  <span class={`px-sys__word px-sys__word--${w.tone}`}>{w.word}</span>
);

function Card({ c }: { c: Section }) {
  return (
    <section class="px-sys__card" aria-label={c.title}>
      <header class="px-sys__chead">
        <h2 class="px-sys__ctitle">{c.title}</h2>
        <State w={c} />
      </header>
      {c.caption && <p class="px-sys__caption">{c.caption}</p>}
      <dl class="px-sys__kvs">
        {c.rows.map((r) => (
          <div key={r.k} class="px-sys__kv">
            <dt>{r.k}</dt>
            <dd class={`${r.mono ? "px-sys__mono " : ""}px-sys__v--${r.tone ?? "plain"}`}>
              {r.v}
              {r.sub && <span class="px-sys__sub">{r.sub}</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

function Detail({ c }: { c: RepoCells }) {
  return (
    <>
      <State w={c.state} />
      {c.state.detail && <span class="px-sys__sub">{c.state.detail}</span>}
      {c.state.command && <code class="px-sys__mono px-sys__sub">{c.state.command}</code>}
      {c.ci && <span class="px-sys__sub">{c.ci}</span>}
    </>
  );
}

function Skeletons() {
  return (
    <div class="px-sys__cards" aria-hidden="true">
      {[0, 1, 2].map((i) => (
        <div key={i} class="px-sys__card">
          <Skeleton />
          <Skeleton />
          <Skeleton />
          <Skeleton />
        </div>
      ))}
    </div>
  );
}

export function SystemPage() {
  const { writable } = useLive();
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  const [got, failed, retry] = usePoll();
  const [limit, setLimit] = useState<{ v: InProgressView; from: Got } | null>(null);
  const keys = useRef(new Keys());
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  const s = got?.s;
  useNow(); // re-renders every minute, so ages count while the poll is paused (F5)
  const now = Date.now();
  const size = mobile ? "touch" : "sm";
  // The PUT answer stands until the next read lands.
  const inProgress = limit && limit.from === got ? limit.v : s?.inProgress;

  // R13.2: a failed write keeps its key for the next press.
  const write = async (
    id: string,
    send: (key: string) => Promise<Result<unknown>>,
    ok: string,
    bad: string,
  ) => {
    const key = keys.current.for(id);
    const r = await retryOnce(() => send(key));
    if (r.ok) keys.current.done(id);
    toast(r.ok ? "success" : "error", r.ok ? ok : bad);
  };
  const copy = () => {
    if (!s) return;
    navigator.clipboard.writeText(reportText(s, now) + footprintReport(s.footprint)).then(
      () => toast("success", "Report copied."),
      () => toast("error", "Couldn't copy the report."),
    );
  };
  const retryBtn = (label: string, onClick: () => void) => (
    <Button size={size} disabled={!writable} onClick={onClick}>
      {label}
    </Button>
  );
  const bsize = mobile ? "mobile" : "desktop";

  return (
    <div class="px-sys">
      <header class="px-sys__head">
        <div>
          <p class="px-sys__eyebrow">System</p>
          <h1 ref={h1} class="px-page__title" tabindex={-1}>
            {s?.daemon.host ? `pernixd on ${s.daemon.host}` : "pernixd"}
          </h1>
          <p class="px-sys__meta">
            {got
              ? `Checked ${ago(got.at, now)}${mobile ? "" : ` · refreshes every ${POLL_MS / 1000} s`}`
              : "Checking…"}
          </p>
        </div>
        <Button size={mobile ? "touch" : "md"} disabled={!s} onClick={copy}>
          Copy report
        </Button>
      </header>
      {failed && (
        <Banner
          tone="error"
          role="alert"
          size={bsize}
          title="Can't refresh system status"
          action={
            <Button size={size} onClick={retry}>
              Retry
            </Button>
          }
        >
          {got && `Showing the check from ${ago(got.at, now)}.`}
        </Banner>
      )}
      {!s ? (
        <Skeletons />
      ) : (
        <>
          {s.repos.map((r) =>
            typeof r.state === "object" && "push-failing" in r.state ? (
              <Banner
                key={r.repo}
                tone="warning"
                size={bsize}
                title={`Push to ${r.name} is failing`}
                action={retryBtn("Retry push", () =>
                  write(
                    r.repo,
                    (k) => client.sync({ repo: r.repo }, k),
                    `Sync started for ${r.name}.`,
                    "Couldn't start the sync. Try again.",
                  ),
                )}
              >
                {`${r.state["push-failing"].reason}. Items are saved and committed here; your other machine sees them after the next push.`}
              </Banner>
            ) : null,
          )}
          {"unavailable" in s.orca.state && (
            <Banner
              tone="warning"
              size={bsize}
              title="Orca is not answering"
              action={retryBtn("Retry", () =>
                write(
                  "orca",
                  (k) => client.readNow(k),
                  "Orca read requested.",
                  "Couldn't ask Orca now. Try again.",
                ),
              )}
            >
              The board and the CLI keep working. Liveness shows the last known state and start
              requests wait until Orca is back.
            </Banner>
          )}
          {ciBanners(s.repos).map((b) => (
            <div key={b.title} class="px-sys__ci">
              <Banner tone="warning" size={bsize} title={b.title}>
                Items keep their last CI result. To fix it:
              </Banner>
              {b.command && <CodeBlock>{b.command}</CodeBlock>}
            </div>
          ))}
          {/* The Limit card shows the hint itself; show it once. */}
          {!writable && !inProgress && <p class="px-sys__hint">{RECONNECT}</p>}
          <div class="px-sys__cards">
            {sections(s, now).map((c) => (
              <Card key={c.title} c={c} />
            ))}
            {inProgress && (
              <Limit
                view={inProgress}
                mobile={mobile}
                onSet={(v) => got && setLimit({ v, from: got })}
              />
            )}
            <AutoMergeDefault now={now} />
            <AutoApproveDefault now={now} />
          </div>
          <section class="px-sys__repos" aria-labelledby="px-sys-repos">
            <header class="px-sys__rhead">
              <h2 id="px-sys-repos" class="px-sys__ctitle">
                Repos
              </h2>
              <CountBadge tone="neutral" count={s.repos.length} />
            </header>
            {mobile ? (
              <ul class="px-sys__list">
                {s.repos.map((r) => {
                  const c = repoCells(r, s, now);
                  return (
                    <li key={r.repo}>
                      <span class="px-sys__mono">{c.name}</span>
                      <Detail c={c} />
                      <span class="px-sys__sub">{`${c.project} · ${c.items} items · data user ${c.user}`}</span>
                      <span class="px-sys__sub">{`${c.pushed} · fetched ${c.fetch}`}</span>
                    </li>
                  );
                })}
              </ul>
            ) : (
              <div class="px-sys__scroll">
                <table class="px-sys__table">
                  <thead>
                    <tr>
                      {[
                        "Repo",
                        "Orca project",
                        "Data user",
                        "Last push",
                        "Last fetch",
                        "Items",
                        "State",
                      ].map((h) => (
                        <th key={h}>{h}</th>
                      ))}
                    </tr>
                  </thead>
                  <tbody>
                    {s.repos.map((r) => {
                      const c = repoCells(r, s, now);
                      return (
                        <tr key={r.repo}>
                          <td class="px-sys__mono">{c.name}</td>
                          <td>{c.project}</td>
                          <td class="px-sys__mono">{c.user}</td>
                          <td>{c.push}</td>
                          <td>{c.fetch}</td>
                          <td>{c.items}</td>
                          <td class="px-sys__state">
                            <Detail c={c} />
                          </td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
          </section>
          <Footprint f={s.footprint} />
        </>
      )}
    </div>
  );
}
