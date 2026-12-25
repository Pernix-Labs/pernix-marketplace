import { useState } from "preact/hooks";
import { refusal } from "../client/http";
import { newKey } from "../client/key";
import { pause } from "../client/pause";
import { useLive } from "../live";
import { orcaProjects } from "../text/labels";
import { pausedHelper, workingText } from "../text/pause";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import { LOST, mount, projectsText } from "./lazy";
import "./pause.css";

// One lazy chunk for both dialogs: one import() and fewer entry preloads.
export { openResumeDialog } from "./ResumeDialog";

const CHIPS = ["Orca Restart", "Machine Restart"];

export function PauseDialog({ onClose }: { onClose(): void }) {
  const { board, system, writable } = useLive();
  const size = useMobile() ? "touch" : "md";
  const paused = new Map(board?.pauses?.map((p) => [p.project, p]));
  const rows = orcaProjects(system).map((r) => ({
    name: r.name,
    working: board?.entries.filter((e) => e.project === r.name && e.liveness).length ?? 0,
    pause: paused.get(r.name),
  }));
  const [chosen, setChosen] = useState(() =>
    rows.filter((r) => r.working > 0 && !r.pause).map((r) => r.name),
  );
  const [reason, setReason] = useState("");
  const [key] = useState(newKey);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<{ reason?: string; top?: string }>({});
  const n = chosen.length;
  const send = async () => {
    setBusy(true);
    setErr({});
    const r = reason.trim();
    const res = await pause({ projects: chosen, ...(r ? { reason: r } : {}) }, key);
    if (res.ok) return onClose();
    setBusy(false);
    const e = refusal(res.fail);
    setErr(
      !e ? { top: LOST } : e.kind === "bad-request" ? { reason: e.message } : { top: e.message },
    );
  };
  return (
    <Overlay
      size="md"
      title="Pause agents"
      summary="Agents in the chosen projects get a message to pause. Their work and branches stay."
      onClose={() => !busy && onClose()}
      footer={[
        <Button key="c" size={size} disabled={busy} onClick={onClose}>
          Cancel
        </Button>,
        <Button
          key="p"
          variant="primary"
          size={size}
          disabled={!n || busy || !writable}
          aria-busy={busy || undefined}
          onClick={() => void send()}
        >
          {projectsText("Pause", n)}
        </Button>,
      ]}
    >
      <div class="px-pause">
        <Select
          multiple
          label="Projects"
          size={size}
          value={chosen}
          onChange={setChosen}
          placeholder="Choose projects"
          helper={
            n
              ? "Every agent working in these projects gets the message."
              : "Choose at least one project."
          }
          options={rows.map((r) => ({
            value: r.name,
            label: r.name,
            disabled: !!r.pause,
            helper: r.pause ? pausedHelper(r.pause) : workingText(r.working),
          }))}
        />
        <TextField
          label="Reason (optional)"
          size={size}
          value={reason}
          placeholder="Why are you pausing?"
          helper="Shared with the agents in the pause message."
          error={err.reason}
          onInput={(e) => setReason(e.currentTarget.value)}
        />
        <fieldset class="px-pause__chips" aria-label="Suggested reasons">
          {CHIPS.map((c) => (
            <button
              key={c}
              type="button"
              class={`px-fb-chip px-fb-chip--toggle${reason === c ? " px-fb-chip--applied" : ""}`}
              aria-pressed={reason === c}
              onClick={() => setReason(c)}
            >
              {c}
            </button>
          ))}
        </fieldset>
        {err.top && (
          <p class="px-pause__error" role="alert">
            {err.top}
          </p>
        )}
      </div>
    </Overlay>
  );
}

export const openPauseDialog = () => mount(PauseDialog);
