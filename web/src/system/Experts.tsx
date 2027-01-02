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
  reasonText,
  removedText,
  removeRefused,
  removeText,
  setUp,
} from "./Place";
import { Group, Line } from "./Row";

export type Availability = Partial<Record<string, ExpertAvailability>>;

// Project keys never hold "*" (letters, digits and . _ : / -), so it names the global experts.
const GLOBAL = "*";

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

const post = <T,>(path: string, json: unknown, key: string): Promise<Result<T>> =>
  call<T>("POST", path, { json, key, mutate: true });

/** Null: removed. Else what the removal left open. An expert that is both goes by the save route. */
async function removeExpert(e: ExpertEverywhere, key: string): Promise<Result<string | null>> {
  if (e.copies.length === 0) {
    const r = await post<ProjectWriteResult>(
      "/api/experts/commands",
      { kind: "rm-expert", expert: e.id } satisfies ProjectCommand,
      key,
    );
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
  expert: ExpertEverywhere | null;
  start: string | null;
};

export function Experts({ mobile }: { mobile: boolean }) {
  const { system, writable } = useLive();
  const { all, failed, read: reread } = useExpertsAll(!!system);
  const experts = [...(all?.experts ?? [])].sort((a, b) => a.name.localeCompare(b.name));
  const usable = (all?.projects ?? []).filter(setUp);
  const unread = [...new Set(all?.unreadable.map((u) => u.project))];
  const errors = new Map<string, string>();
  for (const u of all?.unreadable ?? [])
    if (setUp(u) && u.reason.code !== "repo-opening" && !errors.has(u.project))
      errors.set(u.project, reasonText(u.reason));
  // A plain folder is not set up either, and never unreadable: shown while an expert is in it.
  const shown = (all?.projects ?? []).filter(
    (p) =>
      setUp(p) ||
      (!unread.includes(p.project) &&
        experts.some((e) => e.copies.some((c) => c.project === p.project))),
  );
  const has = experts.length > 0;

  const [picked, setPicked] = useState<string | null>(null);
  const filters: { key: string | null; label: string }[] = [
    { key: null, label: "All" },
    ...shown.map((p) => ({ key: p.project, label: p.project })),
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
  const openForm = (expert: ExpertEverywhere | null, start: string | null) =>
    formPart.load().then(
      (mod) => setEditing({ mod, expert, start }),
      () => toast("error", "Can't open the form. Try again."),
    );
  const free = usable.filter((p) => !p.reason).map((p) => p.project);
  const first = only ?? (usable.length === 1 ? (usable[0]?.project ?? null) : null);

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
  const locked = (all?.projects ?? []).filter(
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
      {has || errors.size > 0 || shown.some((p) => unread.includes(p.project)) ? (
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
              onEdit={(x) => openForm(x, null)}
              onRemove={(x) => {
                setErr(null);
                setGone({ e: x, key: newKey() });
              }}
            />
          ))}
        </ul>
      )}
      {[...errors].map(([p, why]) => (
        <Line key={p} tone="error" alert actions={retry(`Retry experts of ${p}`)}>
          Can't load the experts of {p}: {why}. Experts above may be there too.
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
            disabled={!writable || usable.length === 0}
            onClick={() => openForm(null, first !== null && free.includes(first) ? first : null)}
          >
            New expert
          </Button>
          {all && usable.length === 0 && (
            <p class="px-exp__why">
              {all.projects.length === 0
                ? "A new expert needs a project on the board first."
                : "A new expert needs a project with a GitHub login first."}
            </p>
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
      {editing && all && (
        <editing.mod.ExpertForm
          all={all}
          expert={editing.expert}
          start={editing.start}
          writable={writable}
          mobile={mobile}
          onClose={() => setEditing(null)}
          onPartial={reread}
          onSaved={(r) => {
            setEditing(null);
            const shown = pick === null || (pick === GLOBAL ? r.global : r.projects.includes(pick));
            const label = filters.find((x) => x.key === pick)?.label;
            toast(r.tone, shown ? r.text : `${r.text} The list shows only ${label}.`);
            reread();
          }}
        />
      )}
    </Group>
  );
}
