import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Messages, MessageView } from "../api";
import { ago } from "../assign/model";
import { call, refusal } from "../client/http";
import { newKey } from "../client/key";
import { onResync, useLive } from "../live";
import { store, useStore } from "../store";
import { ruleSegs } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { useMobile } from "../ui/media";
import { Textarea } from "../ui/Textarea";

const ASKS = "The foreman asks you";
const ANSWER = "Answer";
const RETRY = "Retry";
const SENDING = "Sending…";
const ANSWER_SENT = "Answer sent.";
const NEW_QUESTION = "New question from the foreman.";
const ANSWER_FAILED = "Couldn't send your answer to the foreman.";
const ANSWER_TOO_LONG = "An answer is at most 8192 bytes. Shorten it.";
const ANSWER_MAX = 8192;
const ANSWER_MS = 30_000;

type Answer = {
  text: string;
  sent?: { key: string; text: string };
  state: "edit" | "sending" | "failed";
  error?: string;
};
const EMPTY: Answer = { text: "", state: "edit" };
// Page-lifetime memory: an unconfirmed answer survives leaving the page.
const answers = store<Record<string, Answer>>({});
const put = (k: string, a: Partial<Answer>) =>
  answers.set({ ...answers.get(), [k]: { ...(answers.get()[k] ?? EMPTY), ...a } });
const bytes = (s: string) => new TextEncoder().encode(s).length;

// What the section's status region says. `n` makes the same text twice in a row a change.
const SILENT = { n: 0, text: "" };
const news = store(SILENT);
const say = (text: string) => news.set({ n: news.get().n + 1, text });

/** True when the answer was sent. */
async function answer(id: string, ask: number): Promise<boolean> {
  const k = `${id}/${ask}`;
  const cur = answers.get()[k] ?? EMPTY;
  if (cur.state === "sending") return false;
  const sent = cur.sent ?? { key: newKey(), text: cur.text };
  put(k, { sent, state: "sending", error: undefined });
  const r = await call<MessageView>("POST", `/api/messages/${id}/answer`, {
    json: { ask, text: sent.text },
    key: sent.key,
    mutate: true,
    signal: AbortSignal.timeout(ANSWER_MS),
  });
  if (r.ok) {
    const next = { ...answers.get() };
    delete next[k];
    answers.set(next);
    say(ANSWER_SENT);
    return true;
  }
  const no = refusal(r.fail);
  if (!no) {
    put(k, { state: "failed", error: ANSWER_FAILED });
    return false;
  }
  const x = no.detail;
  const error = "rule" in x ? flat(ruleSegs(x.rule, {}, no.message)) : no.message;
  put(k, { sent: undefined, state: "edit", error });
  return false;
}

/** Sends the answer. Focus that was in the form goes to the page heading after a sent answer, else back into the form. */
async function submit(button: HTMLButtonElement, id: string, ask: number) {
  const form = button.closest(".px-needs__answer");
  const from = document.activeElement;
  // Preact queues its render when the state is set, so the new state is in the DOM after this await.
  const sent = await answer(id, ask);
  // The disabled button or the removed form leaves focus on the body.
  const at = document.activeElement;
  const stayed = !at || at === document.body || (sent ? form?.contains(at) : at === from);
  if (!form?.contains(from) || !stayed) return;
  if (sent || !form.isConnected) document.querySelector<HTMLElement>(".px-needs h1")?.focus();
  else (button.disabled ? form.querySelector("textarea") : button)?.focus();
}

const flat = (segs: ReturnType<typeof ruleSegs>) =>
  segs.map((s) => (typeof s === "string" ? s : (s.shown ?? s.id))).join("");

/** The messages whose question waits for the human: the only ones Needs you shows. `failed`: the last read failed. */
export function useMessageQuestions() {
  const [s, set] = useState<{ data: Messages | null; failed: boolean }>({
    data: null,
    failed: false,
  });
  const reread = useRef(() => {});
  useEffect(() => {
    let last = 0;
    let known: Set<string> | undefined;
    news.set(SILENT);
    const read = async () => {
      const mine = ++last;
      const r = await call<Messages>("GET", "/api/messages");
      if (mine !== last) return;
      if (!r.ok) {
        set((x) => ({ ...x, failed: true }));
        return;
      }
      const questions = r.value.messages.filter((m) => m.state === "question");
      set({ data: { ...r.value, messages: questions }, failed: false });
      const open = questions.map((m) => `${m.id}/${m.asks.length}`);
      if (known && open.some((k) => !known?.has(k))) say(NEW_QUESTION);
      known = new Set(open);
    };
    reread.current = () => void read();
    void read();
    addEventListener("px-message", read);
    const off = onResync(() => void read());
    return () => {
      last = -1;
      removeEventListener("px-message", read);
      off();
    };
  }, []);
  return { ...s, reread: () => reread.current() };
}

function AnswerForm({ id, ask }: { id: string; ask: number }) {
  const k = `${id}/${ask}`;
  const { writable } = useLive();
  const mobile = useMobile();
  const a = useStore(answers)[k] ?? EMPTY;
  const hint = useId();
  const ro = !!a.sent;
  const sending = a.state === "sending";
  const over = bytes(a.text) > ANSWER_MAX;
  const blocked = !a.text.trim() || over;
  const err = a.error ?? (over ? ANSWER_TOO_LONG : undefined);
  const size = mobile ? "touch" : "md";
  const go = useRef<HTMLButtonElement>(null);
  return (
    <div class="px-needs__answer">
      <Textarea
        label="Answer"
        size={size}
        rows={4}
        submit={go}
        value={a.text}
        readOnly={ro}
        aria-invalid={err ? true : undefined}
        onInput={(e) => put(k, { text: e.currentTarget.value, error: undefined })}
      />
      {err && (
        <p role="alert" class="px-needs__err">
          {err}
        </p>
      )}
      <div class="px-needs__actions">
        <Button
          ref={go}
          variant="primary"
          size={size}
          disabled={!writable || sending || (!ro && blocked)}
          aria-busy={sending || undefined}
          aria-describedby={writable ? undefined : hint}
          onClick={(e) => void submit(e.currentTarget, id, ask)}
        >
          {sending ? SENDING : ro ? RETRY : ANSWER}
        </Button>
        <span role="status" class="px-sr-only">
          {sending && SENDING}
        </span>
        {!writable && (
          <p id={hint} class="px-needs__hint">
            {RECONNECT}
          </p>
        )}
      </div>
    </div>
  );
}

function Opened({ m }: { m: MessageView }) {
  return (
    <div id={`px-msg-${m.id}`} class="px-needs__mbody">
      {m.project && <p class="px-needs__hint">{`Project: ${m.project}`}</p>}
      <MarkdownHtml html={m.textHtml} />
      {m.images.length > 0 && (
        <ul class="px-needs__mimages">
          {m.images.map((i) => (
            <li key={i.n}>
              <img src={`/api/messages/${m.id}/images/${i.n}`} alt={i.name} loading="lazy" />
            </li>
          ))}
        </ul>
      )}
      {m.asks.map((q, i) => (
        <div key={i} class="px-needs__ask">
          <p class="px-needs__label">Question</p>
          <MarkdownHtml html={q.html} />
          {q.answer && (
            <>
              <p class="px-needs__label">Your answer</p>
              <p class="px-needs__pre">{q.answer.text}</p>
            </>
          )}
        </div>
      ))}
      <AnswerForm id={m.id} ask={m.asks.length} />
    </div>
  );
}

/** The section's announcements; on the page, since the section comes and goes with its questions. */
export function News() {
  const now = useStore(news);
  const [said, setSaid] = useState(SILENT);
  // The first question mounts the section: the region must be there before its text.
  useEffect(() => setSaid(now), [now]);
  return (
    <p role="status" class="px-sr-only">
      <span key={said.n}>{said.text}</span>
    </p>
  );
}

export function MessagesSection({ data, now }: { data: Messages; now: number }) {
  const ref = useRef<HTMLElement>(null);
  const [toggled, setToggled] = useState<Record<string, boolean>>({});
  const isOpen = (m: MessageView) => toggled[m.id] ?? true;
  // Without Element.moveBefore (Safari) a row that moves in the list drops its focus to the body.
  const held = document.activeElement as HTMLElement | null;
  useLayoutEffect(() => {
    if (document.activeElement === document.body && ref.current?.contains(held)) held?.focus();
  });
  return (
    <section ref={ref} class="px-needs__group" aria-labelledby="px-needs-messages">
      <div class="px-needs__gh">
        <div>
          <h2 id="px-needs-messages" class="px-needs__gtitle">
            Messages to the foreman <span class="px-needs__count">{data.messages.length}</span>
          </h2>
          <p class="px-needs__gdesc">The foreman needs your answer before it goes on.</p>
        </div>
      </div>
      <ul class="px-needs__list">
        {data.messages.map((m) => {
          const open = isOpen(m);
          return (
            <li key={m.id} class="px-needs__msg">
              <button
                type="button"
                class="px-needs__mhead"
                aria-expanded={open}
                aria-controls={open ? `px-msg-${m.id}` : undefined}
                onClick={() => setToggled({ ...toggled, [m.id]: !open })}
              >
                <span class="px-needs__mtext">{m.text}</span>
                <span class="px-needs__meta">
                  <span>{ASKS}</span>
                  <span>{ago(m.at, now)}</span>
                </span>
              </button>
              {open && <Opened m={m} />}
            </li>
          );
        })}
      </ul>
    </section>
  );
}
