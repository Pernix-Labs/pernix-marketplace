import "./experts.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type {
  ExpertAvailability,
  ExpertLookup,
  ExpertView,
  ProjectCommand,
  ProjectWriteResult,
} from "../api";
import { call, type Fail } from "../client/http";
import { newKey } from "../client/key";
import { Confirm } from "../item/ConfirmDialog";
import { onResync, useLive } from "../live";
import { loader } from "../pages/lazy";
import { send } from "../project/api";
import { refusal } from "../project/text";
import { useProject } from "../project/useProject";
import { agentLabel, pernixProjects, type Seg, segsText } from "../text/labels";
import { AgentTag } from "../ui/Assignee";
import { Button } from "../ui/Button";
import { Overlay } from "../ui/Overlay";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { toast } from "../ui/toasts";
import { refused } from "./expertFields";
import { Group, Line } from "./Row";

export type Availability = Partial<Record<string, ExpertAvailability>>;

// Project keys never hold "*" (letters, digits and . _ : / -), so it names "All projects on this computer".
const ALL = "*";
const ALL_TEXT = "All projects on this computer";
const ALL_LINE = "For all projects on this computer.";
const HIDDEN = "Only the human or the foreman can change experts. Ask the foreman.";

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
  onCopy,
  onEdit,
  onRemove,
}: {
  e: ExpertView;
  state: ExpertAvailability | undefined;
  writable: boolean;
  mobile: boolean;
  onCopy?(e: ExpertView): void;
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
            <AgentTag who={{ agent: e.agent, model: e.model }} size="sm" />
          </span>
        </p>
        <p class="px-exp__added">{e.description}</p>
        <p class="px-exp__added">{addedText(e)}</p>
        {mark && <p class="px-exp__mark">{mark}</p>}
      </div>
      <div class="px-exp__act">
        {onCopy && (
          <Button size={size} disabled={!writable} onClick={() => onCopy(e)}>
            Copy to project
          </Button>
        )}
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

// A save, a copy or a removal that is not complete is info, not a plain success (R12.6).
export function resultToast(r: ProjectWriteResult): void {
  toast(r.partial ? "info" : "success", r.summary);
}

// The command line's words for a refused expert save (D6); null keeps the text of `refusal`.
export function refusedText(f: Fail): Seg[] | null {
  if (f.type !== "api") return null;
  const d = f.error.detail;
  if ("expert-save" in d) {
    const lines = d["expert-save"].projects.flatMap((p) =>
      p.reason ? [`${p.project} can't be changed now: ${p.reason.text}.`] : [],
    );
    return lines.length ? [`${lines.join(" ")} Nothing was saved.`] : null;
  }
  // Only a sentence about a repo; other reasons are bare identifiers (`stopping`, `experts`).
  if (
    "unavailable" in d &&
    d.unavailable.reason.startsWith("repo ") &&
    !d.unavailable.reason.includes("first fetch pending")
  )
    return [...refusal(f).text, " ", d.unavailable.reason];
  return null;
}

const writeTo = (project: string | null, cmd: ProjectCommand, key: string) =>
  project === null
    ? call<ProjectWriteResult>("POST", "/api/experts/commands", { json: cmd, key, mutate: true })
    : send(project, cmd, key);

function CopyWindow({
  e,
  projects,
  initial,
  mobile,
  writable,
  onClose,
  onCopied,
}: {
  e: ExpertView;
  projects: string[];
  initial: string;
  mobile: boolean;
  writable: boolean;
  onClose(): void;
  onCopied(r: ProjectWriteResult): void;
}) {
  const [to, setTo] = useState(initial);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const size = mobile ? "touch" : "md";
  const copy = async () => {
    if (e.instructionsHidden) return setErr(HIDDEN);
    setBusy(true);
    setErr(null);
    const cmd: ProjectCommand = {
      kind: "add-expert",
      git: true,
      name: e.name,
      description: e.description,
      instructions: e.instructions ?? "",
      agent: { agent: e.agent, model: e.model, effort: e.effort },
    };
    const r = await send(to, cmd, newKey());
    if (r.ok) return onCopied(r.value);
    setBusy(false);
    const why = refusedText(r.fail);
    setErr(why ? segsText(why) : refused(r.fail).text);
  };
  return (
    <Overlay
      title={`Copy ${e.name} to a project`}
      size="sm"
      onClose={onClose}
      footer={[
        <Button key="cancel" variant="secondary" size={size} onClick={onClose}>
          Cancel
        </Button>,
        <Button
          key="copy"
          variant="primary"
          size={size}
          disabled={!writable || busy}
          onClick={() => void copy()}
        >
          Copy to project
        </Button>,
      ]}
    >
      <Select
        label="Project"
        size={size}
        value={to}
        options={projects.map((p) => ({ value: p, label: p }))}
        onChange={setTo}
      />
      <Line>
        The copy belongs to the project, also on your other computers. The original stays.
      </Line>
      {err && (
        <Line tone="error" alert>
          {err}
        </Line>
      )}
    </Overlay>
  );
}

const formPart = loader(() => import("./ExpertForm"));

type Gone = { e: ExpertView; key: string };

export function Experts({ mobile }: { mobile: boolean }) {
  const { system, writable } = useLive();
  const projects = [...pernixProjects(system)].sort((a, b) => a.name.localeCompare(b.name));
  const [pick, setPick] = useState<string | null>(null);
  const chosen = projects.find((p) => p.name === pick)?.name ?? projects[0]?.name;
  const isAll = pick === ALL || chosen === undefined;
  const name = isAll ? "" : chosen;
  const pd = useProject(name);

  const [glob, setGlob] = useState<{ list: ExpertView[] | null; failed: boolean }>({
    list: null,
    failed: false,
  });
  const globGen = useRef(0);
  const readGlobal = () => {
    const at = ++globGen.current;
    void call<ExpertLookup[]>("GET", "/api/experts", { query: { scope: "global" } }).then((r) => {
      if (at !== globGen.current) return;
      if (!r.ok) return setGlob((g) => ({ list: g.list, failed: true }));
      const list = r.value.filter(
        (x): x is Extract<ExpertLookup, { scope: "global" }> => x.scope === "global",
      );
      setGlob({ list, failed: false });
    });
  };
  // Before the first system read isAll is true without a choice, so wait for system.
  const globalOn = isAll && !!system;
  useEffect(() => {
    if (!globalOn) return;
    readGlobal();
    return onResync(readGlobal);
  }, [globalOn]);

  const rows = isAll ? (glob.list ?? []) : (pd.view?.experts ?? []);
  const failed = isAll ? glob.list === null && glob.failed : !!pd.error && !pd.view;
  const has = rows.length > 0;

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

  const [copying, setCopying] = useState<ExpertView | null>(null);
  const [gone, setGone] = useState<Gone | null>(null);
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Seg[] | null>(null);
  const write = (cmd: ProjectCommand, key: string) => writeTo(isAll ? null : name, cmd, key);
  const reread = () => {
    if (isAll) readGlobal();
    else void pd.reread();
  };
  const remove = async (g: Gone) => {
    setBusy(true);
    setErr(null);
    const r = await write({ kind: "rm-expert", expert: g.e.id }, g.key);
    setBusy(false);
    if (r.ok) {
      setGone(null);
      resultToast(r.value);
      reread();
      return;
    }
    setErr(refusedText(r.fail) ?? refusal(r.fail).text);
  };
  const retry = () => {
    reread();
    read();
  };

  const loading =
    !system || (isAll ? glob.list === null && !glob.failed : !!name && pd.loading && !pd.view);
  const body = !system ? null : failed ? (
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
          {rows.map((e) => (
            <ExpertRow
              key={e.id}
              e={e}
              state={avail?.[e.agent]}
              writable={writable}
              mobile={mobile}
              onCopy={isAll && projects.length > 0 ? (x) => setCopying(x) : undefined}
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
      {copying && (
        <CopyWindow
          e={copying}
          projects={projects.map((p) => p.name)}
          initial={name || (projects[0]?.name ?? "")}
          mobile={mobile}
          writable={writable}
          onClose={() => setCopying(null)}
          onCopied={(r) => {
            setCopying(null);
            resultToast(r);
          }}
        />
      )}
      {editing && (
        <editing.mod.ExpertForm
          summary={isAll ? ALL_LINE : `For ${name}.`}
          write={write}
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
          value={isAll ? ALL : name}
          options={[
            ...projects.map((p) => ({ value: p.name, label: p.name })),
            { value: ALL, label: ALL_TEXT },
          ]}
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
