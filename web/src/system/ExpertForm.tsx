import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type {
  ErrorDetail,
  ExpertDraft,
  ExpertView,
  ProjectCommand,
  ProjectWriteResult,
} from "../api";
import { useMatrix } from "../assign/matrix";
import { MatrixPickers } from "../assign/Pickers";
import { call, type Fail, type Result } from "../client/http";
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
  changedFields,
  dirty,
  type Fields,
  fresh,
  type Key,
  payload,
  pick,
  refused,
  typed,
} from "./expertFields";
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

export function ExpertForm({
  summary,
  write,
  expert,
  writable,
  mobile,
  onSaved,
  onClose,
}: {
  summary: string;
  write(cmd: ProjectCommand, key: string): Promise<Result<ProjectWriteResult>>;
  expert: ExpertView | null;
  writable: boolean;
  mobile: boolean;
  onSaved(result: ProjectWriteResult): void;
  onClose(): void;
}) {
  const isNew = expert === null;
  const [preset, setPreset] = useState<Partial<Record<Key, string>>>({ agent: "claude" });
  // An edit compares with the values it was opened with, also when the list is read again.
  const [opened] = useState<Fields | null>(() =>
    expert
      ? fresh({
          name: expert.name,
          description: expert.description,
          instructions: expert.instructions ?? "",
          agent: expert.agent,
          model: expert.model ?? "",
          effort: expert.effort ?? "",
        })
      : null,
  );
  const base: Fields = opened ?? fresh(preset);
  const [f, setF] = useState<Fields>(base);
  // Source of truth for Fill in: its reply reads the fields as they are when it arrives (D8).
  const live = useRef(f);
  const update = (fn: (x: Fields) => Fields) => {
    live.current = fn(live.current);
    setF(live.current);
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
    if (!isNew || !m) return;
    void roleAgents().then((r) => {
      if (!r.ok || !m.agents.some((a) => a.name === r.value.builtIn.agent && a.expert)) return;
      const b = r.value.builtIn;
      const p = { agent: b.agent, model: b.model ?? "", effort: b.effort ?? "" };
      setPreset(p);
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
  const [err, setErr] = useState<{ key?: Key; text: string } | null>(null);
  const [asking, setAsking] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const changed = dirty(f, base) || prompt.trim() !== "";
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
      const out = apply(live.current, draft, offered);
      update(() => out.fields);
      if (!out.changed) setNote({ error: false, text: NOTHING });
      return;
    }
    setNote({ error: true, text: fillFailed(r) });
  };

  const close = () => (changed ? setAsking(true) : onClose());

  const save = async () => {
    if (expert && !dirty(f, base)) return onClose();
    setBusy(true);
    setErr(null);
    const cmd: ProjectCommand = expert
      ? { kind: "edit-expert", expert: expert.id, ...changedFields(f, base) }
      : { kind: "add-expert", git: true, ...payload(f) };
    const r = await write(cmd, newKey());
    if (r.ok) return onSaved(r.value);
    setBusy(false);
    setErr(refused(r.fail, f.agent.value));
  };

  const fieldErr = (k: Key) => (err?.key === k ? err.text : undefined);
  const inputs = { readOnly: !writable };

  return (
    <Overlay
      title={expert ? "Edit expert" : "New expert"}
      summary={summary}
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
        {err && !err.key && (
          <Line tone="error" alert>
            {err.text}
          </Line>
        )}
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
          <MatrixPickers
            values={{ agent: f.agent.value, model: f.model.value, effort: f.effort.value }}
            saved={{
              agent: expert?.agent ?? "",
              model: expert?.model ?? "",
              effort: expert?.effort ?? "",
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
