import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type {
  AgentMatrixView,
  ErrorDetail,
  ExpertDraft,
  ExpertEverywhere,
  ExpertSave,
  ExpertSaved,
  ExpertsAll,
  ExpertView,
  ProjectCommand,
  ProjectWriteResult,
} from "../api";
import { useMatrix } from "../assign/matrix";
import { MatrixPickers } from "../assign/Pickers";
import { call, type Fail, refusal } from "../client/http";
import { newKey } from "../client/key";
import { aiHelp, roleAgents } from "../client/settings";
import { onResync } from "../live";
import { agentLabel } from "../text/labels";
import { Button } from "../ui/Button";
import { Discard, useLeaveGuard } from "../ui/guard";
import { Overlay } from "../ui/Overlay";
import { Textarea } from "../ui/Textarea";
import { TextField } from "../ui/TextField";
import {
  apply,
  type Body,
  changedFields,
  dirty,
  type Fields,
  fieldsOf,
  follow,
  fresh,
  KEYS,
  type Key,
  payload,
  pick,
  refused,
  typed,
} from "./expertFields";
import {
  type Choice,
  changes,
  choiceOf,
  conflict,
  goneText,
  HOW_TO_DELETE,
  NONE_TICKED,
  OFF_BOARD,
  type Own,
  type PlaceRow,
  Projects,
  prune,
  reasonText,
  type Saved,
  savedText,
  saveRefused,
} from "./Place";
import { Line } from "./Row";
import "./experts.css";

const UNSAVED = "Your changes to this expert are not saved.";
const ABOUT_HELP = "Agents read the name and this line to pick whom to ask.";
const INSTRUCTIONS_HELP =
  "Expert's system prompt or persona. Used to initialise the agent. No other agent sees this.";
const PROMPT_HELP = "AI fills in the form. You can change anything before you save.";
const NOTHING = "Nothing changed. What you entered stays.";
const LOST = "Lost the connection to Pernix. Try again.";
const NO_EXPERT_AGENT =
  "No expert agent is installed on this computer. Install Claude, Codex, OpenCode or Antigravity.";
const FILL_FAILED = "Couldn't fill in the form. Try again or fill it in yourself.";
// Each text names the agent the reply line carries, which is the agent that ran (assist-agent D11).
const REPLY_ERRORS: Record<string, (agent: string) => string> = {
  "signed-out": (a) => `${a} is signed out on this computer. Sign in and try again.`,
  "bad-reply": (a) => `${a}'s reply didn't fit the form. Try again or fill it in yourself.`,
  failed: (a) => `${a} couldn't fill in the form. Try again or check AI help in Settings.`,
  "too-old": (a) => `${a} is too old for AI help. Update ${a} and try again.`,
};
const unavailable = (d: ErrorDetail) =>
  "unavailable" in d ? agentLabel(d.unavailable.reason) : "";

type Reply = { draft: ExpertDraft } | { error: string; agent: string } | undefined;

export function fillFailed(
  r: { ok: true; value: Reply } | { ok: false; fail: Fail },
): ComponentChildren {
  if (r.ok) {
    const v = r.value;
    return (v && "error" in v && REPLY_ERRORS[v.error]?.(agentLabel(v.agent))) || LOST;
  }
  const f = r.fail;
  if (f.type === "api" && f.error.kind === "agent-missing")
    return (
      <>
        Pernix can't find {unavailable(f.error.detail)}. If it is installed, run{" "}
        <code>pernix daemon install</code> again.
      </>
    );
  if (f.type === "api" && f.error.kind === "ai-help-agent")
    return `AI help no longer works with ${unavailable(f.error.detail)}. Choose another agent in Settings.`;
  if (
    f.type === "api" &&
    "unavailable" in f.error.detail &&
    f.error.detail.unavailable.reason === "expert-agents"
  )
    return NO_EXPERT_AGENT;
  if (f.type === "api" && f.error.kind === "draft-busy")
    return "Another fill-in is running. Try again when it ends.";
  return f.type === "api" ? FILL_FAILED : LOST;
}

function sourceText(m: AgentMatrixView, agent: string): string | null {
  if (m.agents.length === 0)
    return "Orca has not listed any agents yet. Try again once Orca answers.";
  if (m.source !== "stale" || m.agents.find((a) => a.name === agent)?.models.length) return null;
  return `This agent list is from Orca's last answer. ${agentLabel(agent)} may have changed since.`;
}

const nothingSaved = (f: Fail) =>
  f.type === "api" &&
  "expert-save" in f.error.detail &&
  f.error.detail["expert-save"].code === "nothing-saved";

type Base = { id: string | null; global: boolean; text: Fields; saved: Saved; away: number };
type State = { f: Fields; own: Own; base: Base };
type Request = {
  path: "/api/experts/save" | "/api/experts/commands";
  json: ExpertSave | ProjectCommand;
};
type Try = { req: Request; key: string; lost: boolean; at: string };
type Err = { key?: Key; projects?: boolean; text: string };

export type Saving = {
  tone: "success" | "info";
  text: string;
  projects: string[];
  global: boolean;
};

const textOf = (e: ExpertView): Fields =>
  fresh({
    name: e.name,
    description: e.description,
    instructions: e.instructions ?? "",
    agent: e.agent,
    model: e.model ?? "",
    effort: e.effort ?? "",
  });

const baseOf = (e: ExpertEverywhere): Base => ({
  id: e.id,
  global: e.global,
  text: textOf(e),
  saved: new Map(e.copies.filter((c) => c.here).map((c) => [c.project, c.git])),
  away: e.copies.filter((c) => !c.here).length,
});

const NEW: Base = {
  id: null,
  global: false,
  text: fresh({ agent: "claude" }),
  saved: new Map(),
  away: 0,
};

const inputOf = ({ f, own }: State): string =>
  JSON.stringify([KEYS.map((k) => f[k].value), [...own].sort(([a], [b]) => (a < b ? -1 : 1))]);

/** `not-writable` and `nothing-saved` are 503 and still answers. */
const answered = (f: Fail) =>
  refusal(f) !== null || (f.type === "api" && "expert-save" in f.error.detail);

const bodyOf = (req: Request) => fieldsOf(req.json as Partial<Body>);
const keysOf = (req: Request) => Object.keys(bodyOf(req)) as Key[];
const changesOf = (req: Request) => ("projects" in req.json ? req.json.projects : []);
const projectsOf = (req: Request) => changesOf(req).map((p) => p.project);

function request({ f, own, base }: State, named: readonly Key[]): Request | null {
  const projects = changes(base.saved, own);
  const save = (expert: string | null, fields: Partial<Body>): Request => ({
    path: "/api/experts/save",
    json: { kind: "save", expert, ...fields, reason: null, projects },
  });
  if (base.id === null) return save(null, payload(f));
  const fields = changedFields(f, base.text, named);
  if (projects.length === 0 && Object.keys(fields).length === 0) return null;
  return base.global && projects.length === 0
    ? { path: "/api/experts/commands", json: { kind: "edit-expert", expert: base.id, ...fields } }
    : save(base.id, fields);
}

function settle(base: Base, req: Request, r: ExpertSaved | null): Base {
  const saved = new Map(base.saved);
  const done = r?.projects.filter((p) => p.code === "done") ?? [];
  for (const p of done) {
    if (p.git === null) saved.delete(p.project);
    else saved.set(p.project, p.git);
  }
  const text = { ...base.text };
  if (r?.editSaved !== false) {
    const sent = fresh(bodyOf(req));
    for (const k of keysOf(req)) text[k] = sent[k];
  }
  return {
    ...base,
    id: r?.expert ?? base.id,
    global: base.global && done.length === 0,
    text,
    saved,
  };
}

export function ExpertForm({
  all,
  expert,
  start,
  writable,
  mobile,
  onSaved,
  onPartial,
  onClose,
}: {
  all: ExpertsAll;
  expert: ExpertEverywhere | null;
  start: string | null;
  writable: boolean;
  mobile: boolean;
  onSaved(s: Saving): void;
  onPartial(): void;
  onClose(): void;
}) {
  const isNew = expert === null;
  const [st, setSt] = useState<State>(() => {
    const base = expert ? baseOf(expert) : NEW;
    const own: Own = new Map(start === null ? [] : [[start, { on: true, git: all.defaultGit }]]);
    return { f: base.text, own, base };
  });
  const [opened] = useState(st);
  const { f, own, base } = st;
  // Source of truth for Fill in and Save: both read the form as it is when an answer arrives (D8).
  const live = useRef(st);
  const last = useRef<Try | null>(null);
  const set = (next: Partial<State>) => {
    live.current = { ...live.current, ...next };
    setSt(live.current);
  };
  const update = (fn: (x: Fields) => Fields) => set({ f: fn(live.current.f) });
  // No change by the person: a try made from this input stays the same, and the projects it sent keep what the form shows.
  const rebase = (next: Base, text = live.current.f, sent: string[] = []) => {
    const now = live.current;
    const same = last.current?.at === inputOf(now);
    const shown = sent.map((p): [string, Choice] => [
      p,
      choiceOf(now.base.saved, now.own, p, all.defaultGit),
    ]);
    set({ base: next, f: text, own: prune(next.saved, new Map([...now.own, ...shown])) });
    if (last.current && same) last.current.at = inputOf(live.current);
  };
  const [prompt, setPrompt] = useState("");
  const [run, setRun] = useState<AbortController | null>(null);
  const runRef = useRef<AbortController | null>(null);
  const [note, setNote] = useState<{ error: boolean; text: ComponentChildren } | null>(null);
  const form = useRef(newKey());
  const runRow = useRef<HTMLDivElement>(null);
  const refocus = useRef(false);
  const matrix = useMatrix();
  const { m } = matrix;
  // The default agent must be one Orca's matrix marks `expert` (EXPERT_AGENTS in pernix-model).
  useEffect(() => {
    if (!isNew || !m || base.id !== null) return;
    void roleAgents().then((r) => {
      if (!r.ok || !m.agents.some((a) => a.name === r.value.builtIn.agent && a.expert)) return;
      const b = r.value.builtIn;
      const p = { agent: b.agent, model: b.model ?? "", effort: b.effort ?? "" };
      if (live.current.base.id !== null) return;
      set({ base: { ...live.current.base, text: fresh(p) } });
      // Presets stay untouched (not mine); a pick or fill-in made before the read wins.
      update((x) =>
        x.agent.value !== "claude" || x.model.value || x.effort.value || x.agent.mine
          ? x
          : {
              ...x,
              agent: { value: p.agent, mine: false },
              model: { value: p.model, mine: false },
              effort: { value: p.effort, mine: false },
            },
      );
    });
  }, [m]);
  const offers = (agent: string, model: string, effort?: string) => {
    if (!m) return true;
    const mo = m.agents.find((x) => x.name === agent)?.models.find((x) => x.id === model);
    return !!mo && (effort === undefined || mo.efforts.some((x) => x === effort));
  };
  useEffect(() => {
    const now = live.current;
    const e = all.experts.find((x) => x.id === now.base.id);
    if (!e) return;
    const next = baseOf(e);
    const lost = last.current?.lost ? last.current.req : null;
    const text = follow(now.f, now.base.text, next.text, offers, lost ? keysOf(lost) : []);
    rebase(next, text, lost ? projectsOf(lost) : []);
  }, [all]);
  const [helpAgent, setHelpAgent] = useState<string | null>(null);
  useEffect(() => {
    if (!isNew) return;
    const run = () =>
      void aiHelp().then((r) =>
        setHelpAgent(r.ok ? (r.value.entry ?? r.value.builtIn).agent : null),
      );
    run();
    return onResync(run);
  }, []);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Err | null>(null);
  const [asking, setAsking] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const changed =
    dirty(f, base.text) ||
    inputOf({ ...st, f: opened.f }) !== inputOf(opened) ||
    last.current !== null ||
    prompt.trim() !== "";
  const guard = useLeaveGuard(changed, busy, undefined, undefined, UNSAVED);
  const size = mobile ? "touch" : "md";

  useEffect(() => {
    box.current
      ?.querySelector<HTMLElement>(
        isNew ? '[data-field="prompt"] textarea' : '[data-field="name"] input',
      )
      ?.focus();
  }, []);

  useEffect(() => () => runRef.current?.abort(), []);
  useEffect(() => {
    if (run || refocus.current) runRow.current?.querySelector("button")?.focus();
    refocus.current = false;
  }, [run]);

  const end = () => {
    refocus.current = !!runRow.current?.contains(document.activeElement);
    runRef.current = null;
    setRun(null);
  };

  const stop = () => {
    runRef.current?.abort();
    end();
  };

  const fill = async () => {
    const ctl = new AbortController();
    runRef.current = ctl;
    setRun(ctl);
    setNote(null);
    const r = await call<Reply>("POST", "/api/experts/draft", {
      json: { prompt, form: form.current },
      signal: ctl.signal,
    });
    // Stopped, closed or replaced: a late reply is dropped.
    if (runRef.current !== ctl) return;
    end();
    if (r.ok && r.value && "draft" in r.value) {
      const draft = r.value.draft;
      const offered = (agent: string, model: string) =>
        m
          ? (m.agents.find((a) => a.name === agent)?.models.find((x) => x.id === model)?.efforts ??
            [])
          : [draft.effort ?? ""];
      const out = apply(live.current.f, draft, offered);
      update(() => out.fields);
      if (!out.changed) setNote({ error: false, text: NOTHING });
      return;
    }
    setNote({ error: true, text: fillFailed(r) });
  };

  const close = () => (changed ? setAsking(true) : onClose());

  const known = useRef<string[]>([]);
  for (const p of [...all.projects.map((x) => x.project), ...base.saved.keys()])
    if (!known.current.includes(p)) known.current.push(p);
  const rows = known.current.map((project): PlaceRow => {
    const offer = all.projects.find((x) => x.project === project);
    const why = offer ? offer.reason && reasonText(offer.reason) : OFF_BOARD;
    const locked = why !== null && !own.has(project);
    return { project, ...choiceOf(base.saved, own, project, all.defaultGit), why, locked };
  });
  const setPlaces = (to: [string, Choice][]) =>
    set({ own: prune(live.current.base.saved, new Map([...live.current.own, ...to])) });

  useEffect(() => {
    if (err)
      box.current
        ?.querySelector('.px-exp-form__error, .px-exp-at__error, [aria-invalid="true"]')
        ?.scrollIntoView({ block: "nearest" });
  }, [err]);

  const post = (t: Try) =>
    call<ExpertSaved | ProjectWriteResult>("POST", t.req.path, {
      json: t.req.json,
      key: t.key,
      mutate: true,
    });

  const refuse = (fail: Fail, t: Try) => {
    setBusy(false);
    const r = saveRefused(fail, live.current.base.id === null, changesOf(t.req));
    if (!r) return setErr(refused(fail, live.current.f.agent.value));
    setErr({
      key: r.at === "name" ? "name" : undefined,
      projects: r.at === "projects",
      text: r.text,
    });
  };

  const stored = (t: Try, v: ExpertSaved | ProjectWriteResult) =>
    rebase(
      settle(live.current.base, t.req, "editSaved" in v ? v : null),
      undefined,
      projectsOf(t.req),
    );

  const save = async () => {
    const ticked = rows.filter((r) => r.on).map((r) => r.project);
    const gone = ticked.filter(
      (p) => !base.saved.has(p) && !all.projects.some((x) => x.project === p),
    );
    if (gone.length > 0) return setErr({ projects: true, text: goneText(gone) });
    if (ticked.length === 0 && base.away === 0 && !base.global)
      return setErr({
        projects: true,
        text: base.id === null ? NONE_TICKED : `${NONE_TICKED} ${HOW_TO_DELETE}`,
      });
    let t = last.current;
    const same = t?.at === inputOf(live.current);
    let named: Key[] = [];
    setErr(null);
    setBusy(true);
    if (t?.lost && !same) {
      const r = await post(t);
      if (!r.ok && !answered(r.fail)) return refuse(r.fail, t);
      if (!r.ok && conflict(r.fail)) {
        last.current = null;
        return refuse(r.fail, t);
      }
      if (r.ok) stored(t, r.value);
      named = keysOf(t.req);
    }
    if (!t || !same) {
      const req = request(live.current, named);
      if (!req) return onClose();
      t = { req, key: newKey(), lost: true, at: inputOf(live.current) };
    }
    const before = same ? last.current : null;
    last.current = { ...t, lost: true };
    const r = await post(t);
    if (!r.ok) {
      if (r.fail.type === "offline") last.current = before && t;
      else if (answered(r.fail)) {
        const again = r.fail.type === "api" && nothingSaved(r.fail);
        last.current = again ? { ...last.current, lost: false } : null;
      }
      return refuse(r.fail, t);
    }
    stored(t, r.value);
    if (!("editSaved" in r.value))
      return onSaved({
        tone: r.value.partial ? "info" : "success",
        text: r.value.summary,
        projects: [],
        global: true,
      });
    const out = savedText(r.value, ticked);
    if (!out.partial)
      return onSaved({ tone: out.tone, text: out.text, projects: ticked, global: false });
    last.current = { ...last.current, lost: false };
    setBusy(false);
    setErr({ text: out.text });
    onPartial();
  };

  const fieldErr = (k: Key) => (err?.key === k ? err.text : undefined);
  const inputs = { readOnly: !writable };

  return (
    <Overlay
      title={expert ? "Edit expert" : "New expert"}
      size="md"
      contentHeight={mobile}
      onClose={close}
      footer={[
        <Button key="cancel" variant="secondary" size={size} onClick={close}>
          Cancel
        </Button>,
        <Button
          key="save"
          variant="primary"
          size={size}
          disabled={!writable || busy}
          onClick={() => void save()}
        >
          {expert ? "Save" : "Create expert"}
        </Button>,
      ]}
    >
      <div class="px-exp-form" ref={box}>
        {isNew && (
          <div class="px-exp-form__ask">
            <div data-field="prompt">
              <Textarea
                label="Describe the expert you need"
                helper={
                  helpAgent
                    ? `${agentLabel(helpAgent)} fills in the form. You can change anything before you save.`
                    : PROMPT_HELP
                }
                size={size}
                value={prompt}
                readOnly={!writable}
                onInput={(e) => setPrompt(e.currentTarget.value)}
              />
            </div>
            <div class="px-exp-form__run" ref={runRow}>
              {run ? (
                <>
                  <span class="px-exp-form__filling" role="status">
                    Filling in…
                  </span>
                  <Button size={mobile ? "touch" : "sm"} onClick={stop}>
                    Stop
                  </Button>
                </>
              ) : (
                <Button
                  size={mobile ? "touch" : "sm"}
                  disabled={!writable || prompt.trim() === ""}
                  onClick={() => void fill()}
                >
                  Fill in
                </Button>
              )}
            </div>
            {note?.error && (
              <Line tone="error" alert>
                {note.text}
              </Line>
            )}
            {note && !note.error && (
              <div role="status">
                <Line>{note.text}</Line>
              </div>
            )}
          </div>
        )}
        {err && !err.key && !err.projects && (
          <div class="px-exp-form__error">
            <Line tone="error" alert>
              {err.text}
            </Line>
          </div>
        )}
        <Projects
          rows={rows}
          global={base.global}
          error={err?.projects ? err.text : null}
          mobile={mobile}
          writable={writable}
          onSet={(p, c) => setPlaces([[p, c]])}
          onAll={() =>
            setPlaces(
              rows
                .filter((r) => !r.on && r.why === null)
                .map((r) => [r.project, { on: true, git: r.git }]),
            )
          }
        />
        <div data-field="name">
          <TextField
            label="Name"
            size={size}
            value={f.name.value}
            error={fieldErr("name")}
            {...inputs}
            onInput={(e) => update((x) => typed(x, "name", e.currentTarget.value))}
          />
        </div>
        <div data-field="description">
          <Textarea
            label="Ask it about"
            helper={ABOUT_HELP}
            size={size}
            rows={1}
            value={f.description.value}
            error={fieldErr("description")}
            {...inputs}
            onInput={(e) =>
              update((x) => typed(x, "description", e.currentTarget.value.replace(/\r?\n/g, " ")))
            }
          />
        </div>
        <Textarea
          label="Instructions"
          helper={INSTRUCTIONS_HELP}
          size={size}
          value={f.instructions.value}
          error={fieldErr("instructions")}
          {...inputs}
          onInput={(e) => update((x) => typed(x, "instructions", e.currentTarget.value))}
        />
        <div class="px-exp-form__picks">
          {m && sourceText(m, f.agent.value) && (
            <p class="px-exp-form__source">{sourceText(m, f.agent.value)}</p>
          )}
          <MatrixPickers
            noSourceNotice
            values={{ agent: f.agent.value, model: f.model.value, effort: f.effort.value }}
            saved={{
              agent: isNew ? "" : base.text.agent.value,
              model: isNew ? "" : base.text.model.value,
              effort: isNew ? "" : base.text.effort.value,
            }}
            state={{
              agent: { readOnly: !writable, error: fieldErr("agent") },
              model: { readOnly: !writable, error: fieldErr("model") },
              effort: { readOnly: !writable, error: fieldErr("effort") },
            }}
            size={size}
            only={m?.agents.filter((a) => a.expert).map((a) => a.name)}
            matrix={matrix}
            onChange={(patch) => update((x) => pick(x, patch))}
          />
        </div>
      </div>
      {asking && <Discard body={UNSAVED} onKeep={() => setAsking(false)} onDiscard={onClose} />}
      {guard.dialog}
    </Overlay>
  );
}
