import "./system.css";
import { useLayoutEffect, useRef } from "preact/hooks";
import type { RepoRow } from "../api";
import { Keys } from "../client/assign";
import type { Result } from "../client/http";
import * as client from "../client/routes";
import { useLive } from "../live";
import { takeSkeletonFocus } from "../pages/lazy";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { CountBadge } from "../ui/CountBadge";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import { Footprint } from "./FootprintFooter";
import { ForemanCard } from "./ForemanCard";
import { footprintReport } from "./footprint";
import { FOREMAN_HASH, follow } from "./foreman";
import {
  ago,
  ciBanners,
  POLL_MS,
  repoCells,
  reportText,
  retryOnce,
  type Section,
  sections,
} from "./model";
import { STATE_TEXT } from "./net";
import { usePoll } from "./poll";
import { RepoState, State } from "./RepoState";

export { SettingsPage } from "./SettingsPage";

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
  const [got, failed, retry, reread] = usePoll();
  const keys = useRef(new Keys());
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  const s = got?.s;
  const loaded = !!s;
  const cardRef = useRef<HTMLElement>(null);
  const rootRef = useRef<HTMLDivElement>(null);
  const stopFollow = useRef<(() => void) | null>(null);
  useLayoutEffect(() => {
    const card = cardRef.current;
    const root = rootRef.current;
    if (location.hash !== FOREMAN_HASH || !card || !root) return;
    stopFollow.current = follow(card, root, () => {
      stopFollow.current = null;
    });
    return () => stopFollow.current?.();
  }, []);
  useLayoutEffect(() => {
    if (!loaded || !stopFollow.current) return;
    cardRef.current?.scrollIntoView({ block: "start" });
    stopFollow.current();
    stopFollow.current = null;
  }, [loaded]);
  useNow(); // re-renders every minute, so ages count while the poll is paused (F5)
  const now = Date.now();
  const size = mobile ? "touch" : "sm";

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
    Promise.resolve()
      .then(() => navigator.clipboard.writeText(reportText(s, now) + footprintReport(s.footprint)))
      .then(
        () => toast("success", "Report copied."),
        () => toast("error", "Couldn't copy the report."),
      );
  };
  const retryBtn = (label: string, onClick: () => void) => (
    <Button size={size} disabled={!writable} onClick={onClick}>
      {label}
    </Button>
  );
  const reopen = (r: RepoRow) =>
    write(
      r.repo,
      (k) => client.sync({ repo: r.repo }, k),
      `Pernix tries to open ${r.name} again.`,
      "Couldn't start a new try. Try again.",
    );
  const bsize = mobile ? "mobile" : "desktop";

  return (
    <div class="px-sys" ref={rootRef}>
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
          <div class="px-sys__cards">
            {sections(s, now).map((c) => (
              <Card key={c.title} c={c} />
            ))}
          </div>
          {!!s.daemon.listen?.length && (
            <section class="px-sys__repos" aria-labelledby="px-sys-listen">
              <h2 id="px-sys-listen" class="px-sys__ctitle">
                Listening on
              </h2>
              <ul class="px-sys__list">
                {s.daemon.listen.map((e) => (
                  <li key={e.addr}>
                    <span class="px-sys__mono">{e.url.replace(/^http:\/\//, "")}</span>
                    <span class="px-sys__sub">
                      {[e.iface, STATE_TEXT[e.state]].filter(Boolean).join(" · ")}
                    </span>
                  </li>
                ))}
              </ul>
            </section>
          )}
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
                      <RepoState
                        r={r}
                        c={c}
                        logins={s.sync.ownLogins}
                        onDone={reread}
                        onRetry={() => reopen(r)}
                      />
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
                            <RepoState
                              r={r}
                              c={c}
                              logins={s.sync.ownLogins}
                              onDone={reread}
                              onRetry={() => reopen(r)}
                            />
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
      <ForemanCard cardRef={cardRef} host={s?.daemon.host || null} />
    </div>
  );
}
