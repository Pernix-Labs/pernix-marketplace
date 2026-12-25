import "./expert-chats.css";
import { useEffect, useLayoutEffect, useState } from "preact/hooks";
import type { ActorView, ConsultSessionView, ConsultTurnView } from "../api";
import { bytes } from "../attach/text";
import { call } from "../client/http";
import { focusTerminal } from "../client/terminal";
import { subscribe } from "../live";
import { agentLabel, modelLabel } from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { hhmm, useNow } from "../time";
import { Avatar } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { copyWithTip } from "../ui/copy";
import { Icon } from "../ui/Icon";
import { Overlay } from "../ui/Overlay";
import type { PartProps } from "./panels";

const TITLE = "Expert chats";
const EMPTY = "No expert chats yet. They show here when an agent asks an expert.";

const OPEN_TEXT = { answering: "Answering…", waiting: "Waiting for you", stopping: "Stopping…" };
const UNDER_EXPERT = {
  answering: "Answering…",
  waiting: "Waiting for you in its terminal.",
  stopping: "Stopping…",
};

function askerName(s: ConsultSessionView): string {
  if (s.askerRole) return ROLE_NAMES[s.askerRole];
  return nameOf(s.asker);
}

function nameOf(a: ActorView): string {
  if (typeof a === "object") return a.agent.foreman ? "Foreman" : agentLabel(a.agent.agent);
  return a === "human" ? "You" : "Pernix";
}

const sameDay = (a: number, b: number) => new Date(a).toDateString() === new Date(b).toDateString();

const whenText = (ms: number, now: number) =>
  sameDay(ms, now)
    ? `Today ${hhmm(ms)}`
    : `${new Date(ms).toLocaleDateString("en-GB", { day: "numeric", month: "short" })} ${hhmm(ms)}`;

function rowLine(s: ConsultSessionView, now: number): string {
  const n = s.turns.length;
  const parts = [`${askerName(s)} asked ${n === 1 ? "1 question" : `${n} questions`}`];
  if (s.turns[0]) parts.push(whenText(s.turns[0].at, now));
  const last = s.turns[n - 1];
  if (!s.live && last?.failed) parts.push("No answer");
  return parts.join(" · ");
}

const firstLine = (s: ConsultSessionView) => (s.turns[0]?.q ?? "").replace(/\s+/g, " ").trim();

const sessionsUrl = (id: string) => `/api/items/${id}/consultations`;

export function ExpertChats({ view }: PartProps) {
  const [list, setList] = useState<ConsultSessionView[] | null>(null);
  const [open, setOpen] = useState<string | null>(null);
  const now = useNow();
  useEffect(() => {
    let alive = true;
    const load = () =>
      call<ConsultSessionView[]>("GET", sessionsUrl(view.id)).then(
        (r) => alive && r.ok && setList(r.value),
      );
    void load();
    const off = subscribe((e) => e.id.item === view.id && void load(), ["consultation"]);
    return () => {
      alive = false;
      off();
    };
  }, [view.id]);
  const shown = list?.find((s) => s.id === open);
  return (
    <section class="px-panel px-xc" aria-label={TITLE}>
      <header class="px-panel__head">
        <h2 class="px-panel__title">{TITLE}</h2>
      </header>
      {list && list.length === 0 && <p class="px-xc__empty">{EMPTY}</p>}
      {!!list?.length && (
        <ul class="px-xc__list">
          {list.map((s) => (
            <li key={s.id}>
              <button
                type="button"
                class="px-xc__row"
                data-session={s.id}
                onClick={() => setOpen(s.id)}
              >
                <span class="px-xc__text">
                  <span class="px-xc__name">{s.expert}</span>
                  <span class="px-xc__meta">
                    {rowLine(s, now)}
                    {s.live && (
                      <>
                        {" · "}
                        <span class="px-xc__on">{OPEN_TEXT[s.live]}</span>
                      </>
                    )}
                  </span>
                  <span class="px-xc__q">{firstLine(s)}</span>
                </span>
                <Icon name="chevron-right" />
              </button>
            </li>
          ))}
        </ul>
      )}
      {shown && <Session item={view.id} s={shown} onClose={() => setOpen(null)} />}
    </section>
  );
}

function Session({ item, s, onClose }: { item: string; s: ConsultSessionView; onClose(): void }) {
  const [busy, setBusy] = useState(false);
  // The copy button heads the dialog: start on X instead, so Enter does not overwrite the clipboard.
  useLayoutEffect(
    () => document.querySelector<HTMLElement>('[role="dialog"] [aria-label="Close"]')?.focus(),
    [],
  );
  const stop = async () => {
    setBusy(true);
    await call<void>("POST", `${sessionsUrl(item)}/${s.id}/stop`, { mutate: true });
    setBusy(false);
  };
  return (
    <Overlay
      size="lg"
      title={s.expert}
      heading={
        <span class="px-xc__head">
          {s.expert}
          <Button
            variant="ghost"
            size="sm"
            onClick={(e) => void copyWithTip(e.currentTarget, s.id)}
          >
            Copy id
          </Button>
        </span>
      }
      onClose={onClose}
      closeOnOutside
      footer={
        s.live && (
          <>
            {s.terminal && (
              <Button variant="secondary" onClick={() => s.terminal && focusTerminal(s.terminal)}>
                Open terminal
              </Button>
            )}
            <Button variant="secondary" disabled={busy || s.live === "stopping"} onClick={stop}>
              Stop
            </Button>
          </>
        )
      }
    >
      <ol class="px-xc__talk">
        {s.turns.map((t) => (
          <Turn key={t.turn} s={s} t={t} />
        ))}
      </ol>
    </Overlay>
  );
}

function From({ name, agent, rest }: { name: string; agent?: string; rest: unknown[] }) {
  return (
    <p class="px-xc__from">
      {agent && <Avatar name={agent} agent={agent} size="sm" />}
      <strong>{name}</strong> <span>{rest.filter(Boolean).join(" · ")}</span>
    </p>
  );
}

function Asker({ s, t }: { s: ConsultSessionView; t: ConsultTurnView }) {
  const a = typeof s.asker === "object" ? s.asker.agent : null;
  const model = a?.model && modelLabel(a.agent, a.model);
  return <From name={askerName(s)} agent={a?.agent} rest={[model, hhmm(t.at)]} />;
}

// Experts run on claude only in this Spec (other agents: it_4dffe2cdb3).
const ExpertFrom = ({ s, at }: { s: ConsultSessionView; at: number | null }) => (
  <From
    name={s.expert}
    agent="claude"
    rest={["Expert", s.expertModel && modelLabel("claude", s.expertModel), at && hhmm(at)]}
  />
);

function pernixText(t: ConsultTurnView): string[] {
  if (t.failed === "closed") return ["No answer: the expert stopped without reporting back."];
  if (t.failed === "stopped") {
    const by = t.stoppedBy ? ` by ${nameOf(t.stoppedBy)}` : "";
    return [`No answer: stopped${by} at ${hhmm(t.endedAt ?? t.at)}.`];
  }
  const out: string[] = [];
  if (t.changedWhileWorking?.length)
    out.push(`Files changed while the expert worked: ${t.changedWhileWorking.join(", ")}`);
  if (t.cut) out.push("The answer was too long and was cut.");
  return out;
}

function Turn({ s, t }: { s: ConsultSessionView; t: ConsultTurnView }) {
  const openTurn = t.endedAt === null;
  const pernix = pernixText(t);
  const files = t.files?.length
    ? `Files to read: ${t.files.map((f) => `${f.name} (${bytes(f.bytes)})`).join(", ")}`
    : null;
  return (
    <li class="px-xc__turn">
      <Asker s={s} t={t} />
      <p class="px-xc__msg">{t.q}</p>
      {files && <p class="px-xc__files">{files}</p>}
      {(openTurn || t.answer !== null) && (
        <>
          <ExpertFrom s={s} at={openTurn ? null : t.endedAt} />
          {openTurn ? (
            <p class="px-xc__live">{UNDER_EXPERT[s.live ?? "answering"]}</p>
          ) : (
            <p class="px-xc__msg">{t.answer}</p>
          )}
        </>
      )}
      {pernix.length > 0 && (
        <>
          <From name="Pernix" rest={[hhmm(t.endedAt ?? t.at)]} />
          {pernix.map((x) => (
            <p key={x} class="px-xc__muted">
              {x}
            </p>
          ))}
        </>
      )}
    </li>
  );
}
