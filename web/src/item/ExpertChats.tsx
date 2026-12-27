import "./expert-chats.css";
import { useState } from "preact/hooks";
import type { ActorView, ConsultSessionView, ConsultTurnView } from "../api";
import { bytes } from "../attach/text";
import { call, refusal } from "../client/http";
import { useConsultations, useLive } from "../live";
import { LOST } from "../pause/lazy";
import { agentLabel } from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { hhmm, useNow } from "../time";
import { AgentTag, type Who, whoVisible } from "../ui/Assignee";
import { Button } from "../ui/Button";
import { copyWithTip } from "../ui/copy";
import { Icon } from "../ui/Icon";
import { Overlay } from "../ui/Overlay";
import { focusOrCopy } from "../ui/TermLink";
import type { PartProps } from "./panels";

const TITLE = "Expert chats";
const EMPTY = "No expert chats yet. They show here when an agent asks an expert.";

// A read-only viewer is never asked to act (ruling 1): "the owner" as in `flagReasonText`.
const openText = (own: boolean) => ({
  answering: "Answering…",
  waiting: own ? "Waiting for you" : "Waiting for the owner",
  stopping: "Stopping…",
});
const underExpert = (own: boolean) => ({
  answering: "Answering…",
  waiting: own ? "Waiting for you in its terminal." : "Waiting for the owner in its terminal.",
  stopping: "Stopping…",
});

function askerName(t: ConsultTurnView): string {
  if (t.askerRole) return ROLE_NAMES[t.askerRole];
  return nameOf(t.asker);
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
  const first = s.turns[0];
  const count = n === 1 ? "1 question" : `${n} questions`;
  // Review R2-8: a name only when every turn has the same asker.
  const names = new Set(s.turns.map(askerName));
  const who = first ? askerName(first) : "Pernix";
  const parts = [names.size > 1 ? count : `${who} asked ${count}`];
  if (first) parts.push(whenText(first.at, now));
  const last = s.turns[n - 1];
  if (!s.live && last?.failed) parts.push("No answer");
  return parts.join(" · ");
}

const firstLine = (s: ConsultSessionView) => (s.turns[0]?.q ?? "").replace(/\s+/g, " ").trim();

export function ExpertChats({ view }: PartProps) {
  const list = useConsultations(view.id);
  const [open, setOpen] = useState<string | null>(null);
  const now = useNow();
  const own = view.writable;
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
                  <span class="px-xc__name">{s.expertName}</span>
                  <span class="px-xc__meta">
                    {rowLine(s, now)}
                    {s.live && (
                      <>
                        {" · "}
                        <span class="px-xc__on">{openText(own)[s.live]}</span>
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
      {shown && <Session item={view.id} s={shown} own={own} onClose={() => setOpen(null)} />}
    </section>
  );
}

function Session({
  item,
  s,
  own,
  onClose,
}: {
  item: string;
  s: ConsultSessionView;
  own: boolean;
  onClose(): void;
}) {
  const { writable } = useLive();
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  // The last turn ended without an answer and its expert terminal is still open (it_4dffe2cdb3 D8).
  const noAnswer = s.turns.at(-1)?.failed === "no-answer";
  const stop = async () => {
    setBusy(true);
    setErr(null);
    const res = await call<void>("POST", `/api/items/${item}/consultations/${s.id}/stop`, {
      mutate: true,
    });
    setBusy(false);
    if (!res.ok) setErr(refusal(res.fail)?.message ?? LOST);
  };
  return (
    <Overlay
      size="lg"
      contentHeight
      initialFocus="close"
      title={s.expertName}
      heading={
        <span class="px-xc__head">
          {s.expertName}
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
        (s.live || (noAnswer && s.terminal)) && (
          <>
            {s.terminal && (
              <Button
                variant="secondary"
                onClick={(e) => s.terminal && void focusOrCopy(e.currentTarget, s.terminal)}
              >
                Open terminal
              </Button>
            )}
            {s.live && (
              <Button
                variant="secondary"
                disabled={!writable || busy || s.live === "stopping"}
                onClick={stop}
              >
                Stop
              </Button>
            )}
          </>
        )
      }
    >
      {err && (
        <p class="px-xc__error" role="alert">
          {err}
        </p>
      )}
      <ol class="px-xc__talk">
        {s.turns.map((t) => (
          <Turn key={t.turn} s={s} t={t} own={own} />
        ))}
      </ol>
    </Overlay>
  );
}

// The tag shows the agent and model; the name is left out when the tag already reads the same ("Foreman").
function From({
  name,
  who,
  rest,
  long,
}: {
  name: string;
  who?: Who;
  rest: unknown[];
  long?: boolean;
}) {
  return (
    <p class={long ? "px-xc__from px-xc__from--long" : "px-xc__from"}>
      {who && <AgentTag who={who} size="sm" />}
      {(!who || name !== whoVisible(who)) && <strong>{name}</strong>}{" "}
      <span>{rest.filter(Boolean).join(" · ")}</span>
    </p>
  );
}

function Asker({ t }: { t: ConsultTurnView }) {
  const a = typeof t.asker === "object" ? t.asker.agent : undefined;
  return <From name={askerName(t)} who={a} rest={[hhmm(t.at)]} />;
}

const ExpertFrom = ({ s, at }: { s: ConsultSessionView; at: number | null }) => (
  <From
    name={s.expertName}
    who={{ agent: s.expertAgent, model: s.expertModel }}
    long={!!s.from}
    rest={[s.from ? `Expert from ${s.from}` : "Expert", at && hhmm(at)]}
  />
);

function pernixText(s: ConsultSessionView, t: ConsultTurnView): string[] {
  if (t.failed === "no-answer")
    return [`${agentLabel(s.expertAgent)} ended without an answer. Look at its terminal.`];
  if (t.failed === "closed") return ["No answer: the expert stopped without reporting back."];
  if (t.failed === "not-sent") return ["The question did not reach the expert. Ask again."];
  if (t.failed === "stopped") {
    const who = t.stoppedBy;
    const by = who
      ? ` by ${typeof who === "object" && who.agent.foreman ? "the foreman" : nameOf(who)}`
      : "";
    return [`No answer: stopped${by} at ${hhmm(t.endedAt ?? t.at)}.`];
  }
  const out: string[] = [];
  if (t.changedWhileWorking?.length)
    out.push(`Files changed while the expert worked: ${t.changedWhileWorking.join(", ")}`);
  if (t.cut) out.push("The answer was too long and was cut.");
  return out;
}

function Turn({ s, t, own }: { s: ConsultSessionView; t: ConsultTurnView; own: boolean }) {
  const openTurn = t.endedAt === null;
  const pernix = pernixText(s, t);
  const files = t.files?.length
    ? `Files to read: ${t.files.map((f) => `${f.name} (${bytes(f.bytes)})`).join(", ")}`
    : null;
  return (
    <li class="px-xc__turn">
      <Asker t={t} />
      <p class="px-xc__msg">{t.q}</p>
      {files && <p class="px-xc__files">{files}</p>}
      {(openTurn || t.answer !== null) && (
        <>
          <ExpertFrom s={s} at={openTurn ? null : t.endedAt} />
          {openTurn ? (
            <p class="px-xc__live">{underExpert(own)[s.live ?? "answering"]}</p>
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
