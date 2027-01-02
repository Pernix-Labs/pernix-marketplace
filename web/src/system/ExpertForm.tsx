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
import { Icon } from "../ui/Icon";
import { grow } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Textarea } from "../ui/Textarea";
import { type Mark, TextField } from "../ui/TextField";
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
  written,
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
  setUp,
} from "./Place";
import { Line } from "./Row";
import "./experts.css";

const UNSAVED = "Your changes to this expert are not saved.";
const ABOUT_HELP = "Agents read the name and this line to pick whom to ask.";
const INSTRUCTIONS_HELP =
  "Expert's system prompt or persona. Used to initialise the agent. No other agent sees this.";
const NOTHING = "Nothing changed. What you entered stays.";
const LOST = "Lost the connection to Pernix. Try again.";
const NO_EXPERT_AGENT =
  "No expert agent is installed on this computer. Install Claude, Codex, OpenCode or Antigravity.";
const FILL_FAILED = "Couldn't fill in the form. Try again or fill it in yourself.";
// Each text names the agent the reply line carries, which is the agent that ran (assist-agent D11).
const REPLY_ERRORS: Record<string, (agent: string) => string> = {
  "signed-out": (a) => `${a} is signed out on this computer. Sign in and try again.`,
  "bad-reply": (a) => `${a}'s reply didn't fit the form. Try again or fill it in yourself.`,
  failed: (a) => `${a} couldn't fill in the form. Try again or check Form help in Settings.`,
  "too-old": (a) => `${a} is too old for Form help. Update ${a} and try again.`,
};
const unavailable = (d: ErrorDetail) =>
  "unavailable" in d ? agentLabel(d.unavailable.reason) : "";

const EDIT_ERRORS: typeof REPLY_ERRORS = {
  ...REPLY_ERRORS,
  "bad-reply": (a) => `${a}'s reply didn't fit the form. Try again or change it yourself.`,
  failed: (a) => `${a} couldn't change the form. Try again or check Form help in Settings.`,
  "timed-out": (a) =>
    `${a} took longer than 5 minutes. Ask for a smaller change, or edit the fields yourself.`,
};
const LABELS: Record<Key, string> = {
  name: "Name",
  description: "Ask it about",
  instructions: "Instructions",
  agent: "Agent",
  model: "Model",
  effort: "Effort",
};

type Phase = "work" | "done" | "undone" | "stopped" | "same" | "failed";
const SHAPES = {
  sparkle:
    "M8 1.5 C8.6 5.4 10.6 7.4 14.5 8 C10.6 8.6 8.6 10.6 8 14.5 C7.4 10.6 5.4 8.6 1.5 8 C5.4 7.4 7.4 5.4 8 1.5 Z",
  stop: "M4 4 L12 4 L12 12 L4 12 Z",
};
const Shape = ({ name }: { name: keyof typeof SHAPES }) => (
  <svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    <path d={SHAPES[name]} fill="currentColor" />
  </svg>
);
const ICON: Record<Phase, ComponentChildren> = {
  work: <Shape name="sparkle" />,
  done: <Shape name="sparkle" />,
  undone: <Icon name="history" />,
  stopped: <Shape name="stop" />,
  same: <Icon name="info" />,
  failed: <Icon name="alert" />,
};

type Reply = { draft: ExpertDraft; changed?: Key[] } | { error: string; agent: string } | undefined;

export function fillFailed(
  r: { ok: true; value: Reply } | { ok: false; fail: Fail },
  isNew = true,
): ComponentChildren {
  if (r.ok) {
    const v = r.value;
    return (
      (v && "error" in v && (isNew ? REPLY_ERRORS : EDIT_ERRORS)[v.error]?.(agentLabel(v.agent))) ||
      LOST
    );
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
    return `Form help no longer works with ${unavailable(f.error.detail)}. Choose another agent in Settings.`;
  if (
    f.type === "api" &&
    "unavailable" in f.error.detail &&
    f.error.detail.unavailable.reason === "expert-agents"
  )
    return NO_EXPERT_AGENT;
  if (f.type === "api" && f.error.kind === "draft-busy")
    return "Another fill-in is running. Try again when it ends.";
  if (f.type !== "api") return LOST;
  if ("bad-request" in f.error.detail && f.error.detail["bad-request"].field === "instructions")
    return f.error.detail["bad-request"].reason ?? FILL_FAILED;
  return isNew ? FILL_FAILED : "Couldn't change the form. Try again or change it yourself.";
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
/** D6: `f` and `own` are what Undo puts back, `f` follows the newest text; `before` and `after` tell what the run wrote. */
type Wrote = { f: Fields; own: Own; before: Fields; after: Fields };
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
  JSON.stringify([KEYS.map((k) => f[k]), [...own].sort(([a], [b]) => (a < b ? -1 : 1))]);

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
  // Source of truth for an AI run and Save: both read the form as it is when an answer arrives (D8).
  const live = useRef(st);
  const last = useRef<Try | null>(null);
  const set = (next: Partial<State>) => {
    const was = live.current;
    const now = { ...was, ...next };
    live.current = now;
    setSt(now);
    // An error goes when its field changes; agent, model and effort are one field, as in the request.
    const edited = fieldsOf(changedFields(now.f, was.f));
    const at = (s: State, p: string) =>
      JSON.stringify(choiceOf(s.base.saved, s.own, p, all.defaultGit));
    setErr((e) =>
      (e?.key && e.key in edited) ||
      (e?.projects && known.current.some((p) => at(was, p) !== at(now, p)))
        ? null
        : e,
    );
  };
  const update = (fn: (x: Fields) => Fields) => set({ f: fn(live.current.f) });
  // No change by the person: a try made from this input stays the same, and the projects it sent keep what the form shows.
  const rebase = (next: Base, text = live.current.f, sent: string[] = []) => {
    const now = live.current;
    const same = last.current?.at === inputOf(now);
    const shown = (own: Own): Own =>
      new Map([
        ...own,
        ...sent.map((p): [string, Choice] => [p, choiceOf(now.base.saved, own, p, all.defaultGit)]),
      ]);
    // Undo's copy too: a project saved after the run goes back to what the form showed before it.
    const w = wroteRef.current;
    if (w) setWrote({ ...w, own: shown(w.own) });
    set({ base: next, f: text, own: prune(next.saved, shown(now.own)) });
    if (last.current && same) last.current.at = inputOf(live.current);
  };
  const [prompt, setPrompt] = useState("");
  const [run, setRun] = useState<AbortController | null>(null);
  const runRef = useRef<AbortController | null>(null);
  const [phase, setPhase] = useState<Phase | null>(null);
  const [failure, setFailure] = useState<ComponentChildren>(null);
  const [ran, setRan] = useState<string | null>(null);
  const wroteRef = useRef<Wrote | null>(null);
  const [wrote, setWroteState] = useState<Wrote | null>(null);
  const setWrote = (w: Wrote | null) => {
    wroteRef.current = w;
    setWroteState(w);
  };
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
      update((x) => (x.agent !== "claude" || x.model || x.effort ? x : { ...x, ...p }));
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
    const named = lost ? keysOf(lost) : [];
    const text = follow(now.f, now.base.text, next.text, offers, named);
    const w = wroteRef.current;
    if (w) setWrote({ ...w, f: follow(w.f, now.base.text, next.text, offers, named) });
    rebase(next, text, lost ? projectsOf(lost) : []);
  }, [all]);
  const [helpAgent, setHelpAgent] = useState<string | null>(null);
  useEffect(() => {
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
    box.current?.querySelector<HTMLElement>('[data-field="prompt"] textarea')?.focus();
  }, []);

  useEffect(() => () => runRef.current?.abort(), []);
  // The start button is disabled while the connection is down: the bar takes the focus then.
  const focusBar = () =>
    (runRow.current?.querySelector<HTMLElement>("[data-run]:enabled") ?? runRow.current)?.focus();
  useEffect(() => {
    if (run || refocus.current) focusBar();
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
    setPhase("stopped");
  };

  // D9: the form keeps its height; a field opens to its full text once the person enters it.
  const hold = () => {
    const areas = box.current?.querySelectorAll<HTMLTextAreaElement>(
      mobile ? '[data-field="instructions"] textarea' : "[data-field] textarea",
    );
    for (const el of areas ?? []) {
      const h = `${el.offsetHeight}px`;
      el.style.minHeight = h;
      el.style.maxHeight = h;
      el.onfocus = () => {
        el.style.minHeight = "";
        el.style.maxHeight = "";
        el.onfocus = null;
        grow(el);
      };
    }
  };

  const fill = async () => {
    const ctl = new AbortController();
    runRef.current = ctl;
    setRun(ctl);
    setWrote(null);
    setPhase("work");
    setRan(helpAgent);
    hold();
    const before = live.current;
    const r = await call<Reply>("POST", "/api/experts/draft", {
      json: {
        prompt,
        form: form.current,
        ...(!isNew && {
          expert: { ...payload(before.f), ...payload(before.f).agent },
        }),
      },
      signal: ctl.signal,
    });
    // Stopped, closed or replaced: a late reply is dropped.
    if (runRef.current !== ctl) return;
    end();
    if (r.ok && r.value && "draft" in r.value) {
      const { draft, changed: keys = [] } = r.value;
      const offered = (agent: string, model: string) =>
        m
          ? (m.agents.find((a) => a.name === agent)?.models.find((x) => x.id === model)?.efforts ??
            [])
          : [draft.effort ?? ""];
      const { f: was, own: places } = live.current;
      const after = apply(was, draft, offered, isNew ? undefined : keys);
      if (!dirty(after, was)) return setPhase("same");
      set({ f: after });
      setWrote({ f: was, own: places, before: was, after });
      return setPhase("done");
    }
    setFailure(fillFailed(r, isNew));
    setPhase("failed");
  };

  const undo = () => {
    const w = wroteRef.current;
    if (!w) return;
    set({ f: w.f, own: prune(live.current.base.saved, w.own) });
    setWrote(null);
    setPhase("undone");
    focusBar();
  };

  const close = () => (changed ? setAsking(true) : onClose());

  const known = useRef<string[]>([]);
  for (const p of [...all.projects.filter(setUp).map((x) => x.project), ...base.saved.keys()])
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
    if (!r) return setErr(refused(fail, live.current.f.agent));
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
      if (!req) {
        if (prompt.trim() === "") return onClose();
        // Every earlier try has its answer by now.
        last.current = null;
        setBusy(false);
        return setAsking(true);
      }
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
  const ai = ran ? agentLabel(ran) : "AI";
  const helper = helpAgent ? agentLabel(helpAgent) : "AI";
  const wroteKeys = wrote ? written(wrote.after, wrote.before, wrote.after) : [];
  const marked = wrote ? written(f, wrote.before, wrote.after) : [];
  const count = wroteKeys.length === 1 ? "1 field" : `${wroteKeys.length} fields`;
  const hint = isNew
    ? `${helper} fills in the form. You can change anything before you save.`
    : `${helper} gets the texts of this form and changes only what you ask for.`;
  const say: Record<Exclude<Phase, "failed">, string> = {
    work: isNew ? `${ai} is filling in the form.` : `${ai} is working on your change.`,
    done: `${ai} ${isNew ? "wrote" : "changed"} ${count}. Nothing is saved yet.`,
    undone: `Undone. The form is as it was before ${ai} ${isNew ? "wrote in" : "changed"} it.`,
    stopped: `Stopped. ${ai} changed nothing.`,
    same: isNew
      ? NOTHING
      : `${ai} changed nothing. Say it in other words, or change the fields yourself.`,
  };
  const markOf = (k: Key): Mark | undefined => {
    if (!marked.includes(k)) return undefined;
    const full = isNew ? "AI wrote this" : "AI changed this";
    const narrow = mobile && (k === "model" || k === "effort");
    const pickKey = k === "agent" || k === "model" || k === "effort";
    return { full, short: isNew ? (narrow ? "AI" : full) : pickKey ? "Changed" : full };
  };
  const wroteAttrs = (k: Key) => ({
    "data-field": k,
    "data-ai": markOf(k) && "wrote",
    style: { "--i": Math.max(0, wroteKeys.indexOf(k)) },
  });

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
          disabled={!writable || busy || !!run}
          onClick={() => void save()}
        >
          {expert ? "Save" : "Create expert"}
        </Button>,
      ]}
    >
      <div class="px-exp-form" ref={box}>
        <fieldset class="px-exp-form__lock" disabled={!!run} data-field="prompt">
          <Textarea
            label={isNew ? "Describe the expert you need" : "What should change?"}
            placeholder={isNew ? undefined : "For example: answer shorter, and also cover MySQL"}
            rows={isNew ? undefined : 2}
            size={size}
            value={prompt}
            readOnly={!writable}
            onInput={(e) => setPrompt(e.currentTarget.value)}
          />
        </fieldset>
        <div class={`px-ai-bar px-ai-bar--${phase ?? "idle"}`} ref={runRow} tabIndex={-1}>
          {phase && ICON[phase]}
          {phase === null && <p>{hint}</p>}
          {/* Always there, so a screen reader hears each change of its text. */}
          <p role="status">
            {phase && phase !== "failed" && say[phase]}
            {phase === "work" && <span class="px-sr-only"> The form is locked until it ends.</span>}
            {phase === "done" && (
              <span class="px-sr-only"> {wroteKeys.map((k) => LABELS[k]).join(", ")}</span>
            )}
          </p>
          {phase === "failed" && <p role="alert">{failure}</p>}
          <div class="px-ai-bar__act">
            {phase === "done" && (
              <Button size={mobile ? "touch" : "sm"} onClick={undo}>
                Undo
              </Button>
            )}
            {run ? (
              <Button size={mobile ? "touch" : "sm"} data-run onClick={stop}>
                Stop
              </Button>
            ) : (
              <Button
                size={mobile ? "touch" : "sm"}
                data-run
                disabled={!writable || prompt.trim() === ""}
                onClick={() => void fill()}
              >
                <Shape name="sparkle" />
                {isNew
                  ? phase === "done"
                    ? "Fill in again"
                    : "Fill in"
                  : phase === "done"
                    ? "Change again"
                    : "Change with AI"}
              </Button>
            )}
          </div>
        </div>
        <fieldset class="px-exp-form__lock" disabled={!!run}>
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
          <div {...wroteAttrs("name")}>
            <TextField
              label="Name"
              size={size}
              value={f.name}
              error={fieldErr("name")}
              mark={markOf("name")}
              {...inputs}
              onInput={(e) => update((x) => ({ ...x, name: e.currentTarget.value }))}
            />
          </div>
          <div {...wroteAttrs("description")}>
            <Textarea
              label="Ask it about"
              helper={ABOUT_HELP}
              size={size}
              rows={1}
              value={f.description}
              error={fieldErr("description")}
              mark={markOf("description")}
              {...inputs}
              onInput={(e) =>
                update((x) => ({ ...x, description: e.currentTarget.value.replace(/\r?\n/g, " ") }))
              }
            />
          </div>
          <div {...wroteAttrs("instructions")}>
            <Textarea
              label="Instructions"
              helper={INSTRUCTIONS_HELP}
              size={size}
              value={f.instructions}
              error={fieldErr("instructions")}
              mark={markOf("instructions")}
              {...inputs}
              onInput={(e) => update((x) => ({ ...x, instructions: e.currentTarget.value }))}
            />
          </div>
          <div
            class="px-exp-form__picks"
            data-agent={markOf("agent") && "wrote"}
            data-model={markOf("model") && "wrote"}
            data-effort={markOf("effort") && "wrote"}
          >
            {m && sourceText(m, f.agent) && (
              <p class="px-exp-form__source">{sourceText(m, f.agent)}</p>
            )}
            <MatrixPickers
              noSourceNotice
              marks={{ agent: markOf("agent"), model: markOf("model"), effort: markOf("effort") }}
              values={{ agent: f.agent, model: f.model, effort: f.effort }}
              saved={{
                agent: isNew ? "" : base.text.agent,
                model: isNew ? "" : base.text.model,
                effort: isNew ? "" : base.text.effort,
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
        </fieldset>
      </div>
      {asking && <Discard body={UNSAVED} onKeep={() => setAsking(false)} onDiscard={onClose} />}
      {guard.dialog}
    </Overlay>
  );
}
