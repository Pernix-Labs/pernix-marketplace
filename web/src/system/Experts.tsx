import "./experts.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type { ExpertAvailability, ExpertView } from "../api";
import { logoFor } from "../board/Card";
import { call } from "../client/http";
import { newKey } from "../client/key";
import { Confirm } from "../item/ConfirmDialog";
import { useLive } from "../live";
import { loader } from "../pages/lazy";
import { send } from "../project/api";
import { refusal } from "../project/text";
import { useProject } from "../project/useProject";
import { agentLabel, modelLabel, type Seg } from "../text/labels";
import { Avatar } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import { Group, Line } from "./Row";

export type Availability = Partial<Record<string, ExpertAvailability>>;

export function markText(state: ExpertAvailability | undefined, agent: string): string | null {
  if (state === "signed-out")
    return `Can't run: ${agentLabel(agent)} is signed out on this computer`;
  if (state === "not-installed")
    return `Can't run: ${agentLabel(agent)} is not installed on this computer`;
  return null;
}

export function addedText(e: ExpertView): string {
  const who = e.added.by === "human" ? "Added by you" : "Added by the foreman";
  return e.added.reason ? `${who}: ${e.added.reason}` : who;
}

export function ExpertRow({
  e,
  state,
  writable,
  mobile,
  onEdit,
  onRemove,
}: {
  e: ExpertView;
  state: ExpertAvailability | undefined;
  writable: boolean;
  mobile: boolean;
  onEdit(e: ExpertView): void;
  onRemove(e: ExpertView): void;
}) {
  const mark = markText(state, e.agent);
  const size = mobile ? "touch" : "sm";
  return (
    <li class="px-exp__row">
      <div class="px-exp__text">
        <p class="px-exp__name">
          <strong>{e.name}</strong>
          <span class="px-exp__agent">
            <Avatar name={agentLabel(e.agent)} agent={logoFor(e.agent)} size="sm" />
            {modelLabel(e.agent, e.model)}
          </span>
        </p>
        <p class="px-exp__added">{e.description}</p>
        <p class="px-exp__added">{addedText(e)}</p>
        {mark && <p class="px-exp__mark">{mark}</p>}
      </div>
      <div class="px-exp__act">
        <Button size={size} disabled={!writable} onClick={() => onEdit(e)}>
          Edit
        </Button>
        <Button variant="ghost" size={size} disabled={!writable} onClick={() => onRemove(e)}>
          Remove
        </Button>
      </div>
    </li>
  );
}

const formPart = loader(() => import("./ExpertForm"));

type Gone = { e: ExpertView; key: string };

export function Experts({ mobile }: { mobile: boolean }) {
  const { system, writable } = useLive();
  const projects = [...(system?.projects ?? [])].sort((a, b) => a.name.localeCompare(b.name));
  const [pick, setPick] = useState<string | null>(null);
  const name = projects.find((p) => p.name === pick)?.name ?? projects[0]?.name ?? "";
  const pd = useProject(name);
  const experts = pd.view?.experts ?? [];
  const has = experts.length > 0;

  const [avail, setAvail] = useState<Availability | null>(null);
  const gen = useRef(0);
  const read = () => {
    const at = ++gen.current;
    void call<Availability>("GET", "/api/experts/availability").then((r) => {
      if (at === gen.current) setAvail(r.ok ? r.value : null);
    });
  };
  const hasRef = useRef(has);
  hasRef.current = has;
  useEffect(() => {
    const back = () => {
      if (document.visibilityState === "visible" && hasRef.current) read();
    };
    document.addEventListener("visibilitychange", back);
    return () => document.removeEventListener("visibilitychange", back);
  }, []);
  useEffect(() => {
    if (has) read();
  }, [has]);

  const [editing, setEditing] = useState<{
    mod: typeof import("./ExpertForm");
    expert: ExpertView | null;
  } | null>(null);
  const openForm = (expert: ExpertView | null) =>
    formPart.load().then(
      (mod) => setEditing({ mod, expert }),
      () => toast("error", "Can't open the form. Try again."),
    );

  const [gone, setGone] = useState<Gone | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Seg[] | null>(null);
  const remove = async (g: Gone) => {
    setBusy(true);
    setErr(null);
    const r = await send(name, { kind: "rm-expert", expert: g.e.id }, g.key);
    setBusy(false);
    if (r.ok) {
      setGone(null);
      toast("success", r.value.summary);
      void pd.reread();
      return;
    }
    setErr(refusal(r.fail).text);
  };
  const retry = () => {
    void pd.reread();
    read();
  };

  const loading = !system || (!!name && pd.loading && !pd.view);
  const body = !system ? null : !name ? (
    <p class="px-exp__empty">No experts yet. Add one so agents can ask it for advice.</p>
  ) : pd.error && !pd.view ? (
    <Line
      tone="error"
      alert
      actions={
        <Button size={mobile ? "touch" : "sm"} aria-label="Retry experts" onClick={retry}>
          Retry
        </Button>
      }
    >
      Can't load the experts.
    </Line>
  ) : (
    <>
      {has ? (
        <ul class="px-exp__list">
          {experts.map((e) => (
            <ExpertRow
              key={e.id}
              e={e}
              state={avail?.[e.agent]}
              writable={writable}
              mobile={mobile}
              onEdit={(x) => openForm(x)}
              onRemove={(x) => setGone({ e: x, key: newKey() })}
            />
          ))}
        </ul>
      ) : (
        <p class="px-exp__empty">No experts yet. Add one so agents can ask it for advice.</p>
      )}
      <div class="px-exp__add">
        <Button size={mobile ? "touch" : "sm"} disabled={!writable} onClick={() => openForm(null)}>
          New expert
        </Button>
        {!writable && <p class="px-exp__why">Reconnect to save.</p>}
      </div>
      {gone && (
        <Confirm
          title={`Remove ${gone.e.name}?`}
          body="Past chats stay on their items."
          confirm="Remove"
          busyLabel="Removing…"
          tone="danger"
          busy={busy}
          error={err}
          onConfirm={() => void remove(gone)}
          onClose={() => setGone(null)}
        />
      )}
      {editing && (
        <editing.mod.ExpertForm
          project={name}
          expert={editing.expert}
          writable={writable}
          mobile={mobile}
          onClose={() => setEditing(null)}
          onSaved={(summary) => {
            setEditing(null);
            toast("success", summary);
            void pd.reread();
          }}
        />
      )}
    </>
  );

  return (
    <Group
      id="px-set-experts"
      title="Experts"
      help="Agents that other agents ask for advice. Their answers are advice, not orders."
      side={
        <Select
          label="Applies to"
          size={mobile ? "touch" : "md"}
          value={name}
          options={projects.map((p) => ({ value: p.name, label: p.name }))}
          onChange={setPick}
        />
      }
      busy={loading}
    >
      {loading ? (
        <ul class="px-exp__list" aria-hidden="true">
          <li class="px-exp__row">
            <Skeleton />
          </li>
          <li class="px-exp__row">
            <Skeleton />
          </li>
        </ul>
      ) : (
        body
      )}
    </Group>
  );
}
