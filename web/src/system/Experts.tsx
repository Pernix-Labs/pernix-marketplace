import "./experts.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type {
  ExpertAvailability,
  ExpertEverywhere,
  ExpertSaved,
  ExpertsAll,
  ExpertView,
  ProjectCommand,
  ProjectWriteResult,
} from "../api";
import { call, type Result } from "../client/http";
import { newKey } from "../client/key";
import { Confirm } from "../item/ConfirmDialog";
import { onResync, useLive } from "../live";
import { loader } from "../pages/lazy";
import { send } from "../project/api";
import { refusal } from "../project/useProject";
import { LOAD_FAILED_HEADING, NO_EXPERTS } from "../text/experts";
import { agentLabel, type Seg } from "../text/labels";
import { AgentTag } from "../ui/Assignee";
import { Button } from "../ui/Button";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import {
  Behind,
  cantRemoveText,
  EVERYWHERE,
  Places,
  removedText,
  removeRefused,
  removeText,
} from "./Place";
import { Group, Line } from "./Row";

export type Availability = Partial<Record<string, ExpertAvailability>>;

// Project keys never hold "*" (letters, digits and . _ : / -), so it names the global experts.
const GLOBAL = "*";
const ALL_LINE = "For all projects on this computer.";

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
  e: ExpertEverywhere;
  state: ExpertAvailability | undefined;
  writable: boolean;
  mobile: boolean;
  onEdit(e: ExpertEverywhere): void;
  onRemove(e: ExpertEverywhere): void;
}) {
  const mark = markText(state, e.agent);
  const size = mobile ? "touch" : "sm";
  return (
    <li class="px-exp__row">
      <div class="px-exp__text">
        <p class="px-exp__name">
          <strong>{e.name}</strong>
          <span class="px-exp__agent">
            <AgentTag who={{ agent: e.agent, model: e.model }} size="sm" />
          </span>
        </p>
        <Places e={e} />
        <p class="px-exp__added">{e.description}</p>
        <p class="px-exp__added">{addedText(e)}</p>
        {mark && <p class="px-exp__mark">{mark}</p>}
        <Behind e={e} />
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

export function resultToast(r: ProjectWriteResult): void {
  toast(r.partial ? "info" : "success", r.summary);
}

const post = <T,>(path: string, json: unknown, key: string): Promise<Result<T>> =>
  call<T>("POST", path, { json, key, mutate: true });

const writeTo = (project: string | null, cmd: ProjectCommand, key: string) =>
  project === null
    ? post<ProjectWriteResult>("/api/experts/commands", cmd, key)
    : send(project, cmd, key);

/** Null: removed. Else what the removal left open. An expert that is both goes by the save route. */
async function removeExpert(e: ExpertEverywhere, key: string): Promise<Result<string | null>> {
  if (e.copies.length === 0) {
    const r = await writeTo(null, { kind: "rm-expert", expert: e.id }, key);
    return r.ok ? { ...r, value: null } : r;
  }
  const cmd = { kind: "remove", expert: e.id, project: null, reason: null };
  const r = await post<ExpertSaved>("/api/experts/save", cmd, key);
  return r.ok ? { ...r, value: removedText(r.value) } : r;
}

function useExpertsAll(on: boolean) {
  const [s, set] = useState<{ all: ExpertsAll | null; failed: boolean }>({
    all: null,
    failed: false,
  });
  const gen = useRef(0);
  const read = () => {
    const at = ++gen.current;
    void call<ExpertsAll>("GET", "/api/experts/all").then((r) => {
      if (at !== gen.current) return;
      set((x) => (r.ok ? { all: r.value, failed: false } : { all: x.all, failed: true }));
    });
  };
  useEffect(() => {
    if (!on) return;
    read();
    addEventListener("px-project", read);
    const off = onResync(read);
    return () => {
      gen.current++;
      removeEventListener("px-project", read);
      off();
    };
  }, [on]);
  return { ...s, read };
}

const formPart = loader(() => import("./ExpertForm"));

type Gone = { e: ExpertEverywhere; key: string };
type Editing = {
  mod: typeof import("./ExpertForm");
  expert: ExpertView | null;
  project: string | null;
};

export function Experts({ mobile }: { mobile: boolean }) {
  const { system, writable } = useLive();
  const { all, failed, read: reread } = useExpertsAll(!!system);
  const experts = all?.experts ?? [];
  const projects = all?.projects ?? [];
  const unread = [...new Set(all?.unreadable.map((u) => u.project))];
  const has = experts.length > 0;

  const [picked, setPicked] = useState<string | null>(null);
  const filters: { key: string | null; label: string }[] = [
    { key: null, label: "All" },
    ...projects.map((p) => ({ key: p.project, label: p.project })),
    ...(experts.some((e) => e.global) ? [{ key: GLOBAL, label: EVERYWHERE }] : []),
  ];
  const pick = filters.some((f) => f.key === picked) ? picked : null;
  const of = (key: string | null) =>
    experts.filter(
      (e) => key === null || (key === GLOBAL ? e.global : e.copies.some((c) => c.project === key)),
    );
  const rows = of(pick);
  const only = pick === GLOBAL ? null : pick;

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

  const [editing, setEditing] = useState<Editing | null>(null);
  const openForm = (expert: ExpertView | null, project: string | null) =>
    formPart.load().then(
      (mod) => setEditing({ mod, expert, project }),
      () => toast("error", "Can't open the form. Try again."),
    );
  // shortcut: the form saves to one project, until it has the field "Applies to".
  const edit = (e: ExpertEverywhere) =>
    openForm(e, only ?? (e.copies.find((c) => c.here) ?? e.copies[0])?.project ?? null);

  const [gone, setGone] = useState<Gone | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Seg[] | null>(null);
  const remove = async (g: Gone) => {
    setBusy(true);
    setErr(null);
    const r = await removeExpert(g.e, g.key);
    setBusy(false);
    if (r.ok) {
      setGone(null);
      toast(r.value ? "info" : "success", r.value ?? `Removed ${g.e.name}.`);
      reread();
      return;
    }
    const why = removeRefused(r.fail);
    setErr(why ? [why] : refusal(r.fail).text);
  };
  const locked = projects.filter(
    (p) => p.reason && gone?.e.copies.some((c) => c.project === p.project),
  );

  const small = mobile ? "touch" : "sm";
  const retry = (label: string) => (
    <Button
      size={small}
      aria-label={label}
      onClick={() => {
        reread();
        read();
      }}
    >
      Retry
    </Button>
  );

  const list = all && (
    <>
      {has || unread.length > 0 ? (
        // biome-ignore lint/a11y/useSemanticElements: a fieldset brings its own frame and legend.
        <div class="px-exp__chips" role="group" aria-label="Show experts of">
          {filters.map((f) => {
            const n = of(f.key).length;
            // No "0" for a project whose experts can't be read: it may have some.
            const known = n > 0 || f.key === null || !unread.includes(f.key);
            return (
              <button
                key={f.key}
                type="button"
                class="px-exp__chip"
                aria-pressed={pick === f.key}
                onClick={() => setPicked(f.key)}
              >
                {f.label}
                {known && <span> {n}</span>}
              </button>
            );
          })}
        </div>
      ) : (
        <p class="px-exp__empty">{NO_EXPERTS} Add one so agents can ask it for advice.</p>
      )}
      {pick !== null && (
        <p class="px-exp__why" role="status">
          Showing {rows.length} of {experts.length} experts.
        </p>
      )}
      {rows.length > 0 && (
        <ul class="px-exp__list">
          {rows.map((e) => (
            <ExpertRow
              key={e.id}
              e={e}
              state={avail?.[e.agent]}
              writable={writable}
              mobile={mobile}
              onEdit={edit}
              onRemove={(x) => {
                setErr(null);
                setGone({ e: x, key: newKey() });
              }}
            />
          ))}
        </ul>
      )}
      {unread.map((p) => (
        <Line key={p} tone="error" alert actions={retry(`Retry experts of ${p}`)}>
          Can't load the experts of {p}. Experts above may be there too.
        </Line>
      ))}
    </>
  );

  return (
    <Group
      id="px-set-experts"
      title="Experts"
      help="Agents that other agents ask for advice. Their answers are advice, not orders."
      side={
        <>
          <Button
            variant="primary"
            size={mobile ? "touch" : "md"}
            disabled={!writable || projects.length === 0}
            onClick={() => openForm(null, only ?? projects[0]?.project ?? null)}
          >
            New expert
          </Button>
          {all && projects.length === 0 && (
            <p class="px-exp__why">A new expert needs a project on the board first.</p>
          )}
          {!writable && <p class="px-exp__why">Reconnect to save.</p>}
        </>
      }
      busy={!all && !failed}
    >
      {list ??
        (failed ? (
          <div class="px-exp__failed" role="alert">
            <h3>{LOAD_FAILED_HEADING}</h3>
            {retry("Retry experts")}
          </div>
        ) : (
          <ul class="px-exp__list" aria-hidden="true">
            <li class="px-exp__row">
              <Skeleton />
            </li>
            <li class="px-exp__row">
              <Skeleton />
            </li>
          </ul>
        ))}
      {gone && (
        <Confirm
          title={locked.length > 0 ? `Can't remove ${gone.e.name} now` : `Remove ${gone.e.name}?`}
          body={locked.length > 0 ? cantRemoveText(locked) : removeText(gone.e, unread)}
          confirm="Remove"
          busyLabel="Removing…"
          tone="danger"
          blocked={locked.length > 0}
          busy={busy}
          error={locked.length > 0 ? null : err}
          onConfirm={() => void remove(gone)}
          onClose={() => setGone(null)}
        />
      )}
      {editing && (
        <editing.mod.ExpertForm
          summary={editing.project === null ? ALL_LINE : `For ${editing.project}.`}
          write={(cmd, key) => writeTo(editing.project, cmd, key)}
          expert={editing.expert}
          writable={writable}
          mobile={mobile}
          onClose={() => setEditing(null)}
          onSaved={(r) => {
            setEditing(null);
            resultToast(r);
            reread();
          }}
        />
      )}
    </Group>
  );
}
