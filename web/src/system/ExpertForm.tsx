import { useEffect, useRef, useState } from "preact/hooks";
import type { ExpertView, ProjectCommand } from "../api";
import { MatrixPickers } from "../assign/Pickers";
import type { Fail } from "../client/http";
import { newKey } from "../client/key";
import { send } from "../project/api";
import { refusal } from "../project/text";
import { segsText } from "../text/labels";
import { Button } from "../ui/Button";
import { Discard, useLeaveGuard } from "../ui/guard";
import { Overlay } from "../ui/Overlay";
import { Textarea } from "../ui/Textarea";
import { TextField } from "../ui/TextField";
import { dirty, type Fields, fresh, KEYS, type Key, payload, pick, typed } from "./expertFields";
import { Line } from "./Row";
import "./experts.css";

// Mirrors EXPERT_AGENTS in crates/pernix-model/src/expert.rs.
const EXPERT_AGENTS = ["claude"];
const UNSAVED = "Your changes to this expert are not saved.";
const ABOUT_HELP = "Agents read the name and this line to pick whom to ask.";
const INSTRUCTIONS_HELP =
  "Expert's system prompt or persona. Used to initialise the agent. No other agent sees this.";

export function refused(f: Fail): { key?: Key; text: string } {
  if (f.type === "api" && "bad-request" in f.error.detail) {
    const b = f.error.detail["bad-request"];
    const key = KEYS.find((k) => k === b.field);
    if (key) return { key, text: b.reason ?? segsText(refusal(f).text) };
  }
  if (
    f.type === "api" &&
    "not-found" in f.error.detail &&
    f.error.detail["not-found"].id === "expert"
  )
    return { text: "Already gone." };
  return { text: segsText(refusal(f).text) };
}

export function ExpertForm({
  project,
  expert,
  writable,
  mobile,
  onSaved,
  onClose,
}: {
  project: string;
  expert: ExpertView | null;
  writable: boolean;
  mobile: boolean;
  onSaved(summary: string): void;
  onClose(): void;
}) {
  const isNew = expert === null;
  const base: Fields = fresh(
    expert
      ? {
          name: expert.name,
          description: expert.description,
          instructions: expert.instructions ?? "",
          agent: expert.agent,
          model: expert.model ?? "",
          effort: expert.effort ?? "",
        }
      : { agent: "claude" },
  );
  const [f, setF] = useState<Fields>(base);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<{ key?: Key; text: string } | null>(null);
  const [asking, setAsking] = useState(false);
  const box = useRef<HTMLDivElement>(null);
  const changed = dirty(f, base);
  const guard = useLeaveGuard(changed, busy, undefined, undefined, UNSAVED);
  const size = mobile ? "touch" : "md";

  useEffect(() => {
    box.current
      ?.querySelector<HTMLElement>(
        isNew ? '[data-field="description"] textarea' : '[data-field="name"] input',
      )
      ?.focus();
  }, []);

  const close = () => (changed ? setAsking(true) : onClose());

  const save = async () => {
    setBusy(true);
    setErr(null);
    const body = payload(f);
    const cmd: ProjectCommand = expert
      ? { kind: "edit-expert", expert: expert.id, ...body }
      : { kind: "add-expert", ...body };
    const r = await send(project, cmd, newKey());
    if (r.ok) return onSaved(r.value.summary);
    setBusy(false);
    setErr(refused(r.fail));
  };

  const fieldErr = (k: Key) => (err?.key === k ? err.text : undefined);
  const inputs = { readOnly: !writable };

  return (
    <Overlay
      title={expert ? "Edit expert" : "New expert"}
      summary={`For ${project}.`}
      size="md"
      contentHeight={mobile}
      onClose={close}
      footer={[
        <Button key="cancel" variant="secondary" size={size} onClick={close}>
          Cancel
        </Button>,
        <Button key="save" size={size} disabled={!writable || busy} onClick={() => void save()}>
          {expert ? "Save" : "Create expert"}
        </Button>,
      ]}
    >
      <div ref={box}>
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
            onInput={(e) => setF((x) => typed(x, "name", e.currentTarget.value))}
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
              setF((x) => typed(x, "description", e.currentTarget.value.replace(/\r?\n/g, " ")))
            }
          />
        </div>
        <Textarea
          label="Instructions"
          helper={INSTRUCTIONS_HELP}
          size={mobile ? "touch-tall" : "tall"}
          value={f.instructions.value}
          error={fieldErr("instructions")}
          {...inputs}
          onInput={(e) => setF((x) => typed(x, "instructions", e.currentTarget.value))}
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
            only={EXPERT_AGENTS}
            onChange={(patch) => setF((x) => pick(x, patch))}
          />
        </div>
      </div>
      {asking && <Discard body={UNSAVED} onKeep={() => setAsking(false)} onDiscard={onClose} />}
      {guard.dialog}
    </Overlay>
  );
}
