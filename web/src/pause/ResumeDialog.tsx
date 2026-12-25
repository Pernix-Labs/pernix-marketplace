import { useState } from "preact/hooks";
import { refusal } from "../client/http";
import { newKey } from "../client/key";
import { resume } from "../client/pause";
import { useLive } from "../live";
import { pausedHelper, stoppingHelper } from "../text/pause";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Select } from "../ui/Select";
import { LOST, mount, projectsText, stopping } from "./lazy";
import "./pause.css";

export function ResumeDialog({ onClose }: { onClose(): void }) {
  const { board, writable } = useLive();
  const size = useMobile() ? "touch" : "md";
  const stop = stopping(board);
  const rows = (board?.pauses ?? []).map((p) => ({ p, n: stop.get(p.project) ?? 0 }));
  // A project still stopping is listed but not chosen; a stopped one never waits for it (R9.8).
  const [chosen, setChosen] = useState(() => rows.filter((r) => r.n === 0).map((r) => r.p.project));
  const [key] = useState(newKey);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const n = chosen.length;
  const send = async () => {
    setBusy(true);
    setErr(null);
    const res = await resume({ projects: chosen }, key);
    if (res.ok) return onClose();
    setBusy(false);
    setErr(refusal(res.fail)?.message ?? LOST);
  };
  return (
    <Overlay
      size="sm"
      title="Resume agents"
      summary="Agents in the chosen projects get a message to carry on where they stopped."
      onClose={() => !busy && onClose()}
      footer={[
        <Button key="c" size={size} disabled={busy} onClick={onClose}>
          Cancel
        </Button>,
        <Button
          key="r"
          variant="primary"
          size={size}
          disabled={!n || busy || !writable}
          aria-busy={busy || undefined}
          onClick={() => void send()}
        >
          {projectsText("Resume", n)}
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
          helper="Paused projects you leave out stay paused."
          options={rows.map(({ p, n }) => ({
            value: p.project,
            label: p.name,
            disabled: n > 0,
            helper: n > 0 ? stoppingHelper(p, n) : pausedHelper(p),
          }))}
        />
        {err && (
          <p class="px-pause__error" role="alert">
            {err}
          </p>
        )}
      </div>
    </Overlay>
  );
}

export const openResumeDialog = () => mount(ResumeDialog);
