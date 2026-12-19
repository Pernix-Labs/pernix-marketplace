import type {
  BoardEntry,
  Category,
  CommandKind,
  CreateItem,
  DocKind,
  Effort,
  ItemType,
  ItemView,
  Priority,
  Size,
  Stage,
  SystemStatus,
  Until,
} from "../api";
import { modelSends } from "../assign/matrix";
import type { Filters } from "../board/filters";

export type FieldKey =
  | "type"
  | "title"
  | "description"
  | "project"
  | "repo"
  | "agent"
  | "model"
  | "effort"
  | "priority"
  | "size"
  | "category"
  | "deps"
  | "skips"
  | "reason"
  | "autoApprove"
  | "autoMerge"
  | "needsQa";
export type Dep = { target: string; until: Until };
export type FormValues = {
  type: ItemType;
  title: string;
  description: string;
  project: string;
  repo: string;
  agent: string;
  model: string;
  effort: Effort | "";
  priority: Priority | "";
  size: Size | "";
  category: Category | "";
  deps: Dep[];
  skips: Stage[];
  reason: string;
  /** null = Use default (Spec). */
  autoApprove: DocKind[] | null;
  autoMerge: boolean | null;
  needsQa: boolean | null;
  relatesTo: string[];
};
/** A select row; `disabled` rows are the "No project" group (DS19). */
export type Option = { value: string; disabled: boolean };

const KEYS = Object.keys({
  type: 0,
  title: 0,
  description: 0,
  project: 0,
  repo: 0,
  agent: 0,
  model: 0,
  effort: 0,
  priority: 0,
  size: 0,
  category: 0,
  deps: 0,
  skips: 0,
  reason: 0,
  autoApprove: 0,
  autoMerge: 0,
  needsQa: 0,
} satisfies Record<FieldKey, 0>) as FieldKey[];

export const SIZES: Record<ItemType, readonly Size[]> = {
  task: ["tiny"],
  spec: ["small", "medium", "large"],
  spike: ["tiny", "small", "medium", "large"],
};

const sorted = (xs: string[]) => [...xs].sort();

/** Comparable form of a field; sets (deps, skips, autoApprove) compare without order. */
function norm(v: FormValues, k: FieldKey | "relatesTo"): string {
  if (k === "deps") return JSON.stringify(sorted(v.deps.map((d) => `${d.target} ${d.until}`)));
  if (k === "skips") return JSON.stringify(sorted(v.skips));
  // null (Use default) stays distinct from [] (none).
  if (k === "autoApprove") return JSON.stringify(v.autoApprove && sorted(v.autoApprove));
  return JSON.stringify(v[k]);
}
const same = (a: FormValues, b: FormValues, k: FieldKey | "relatesTo") => norm(a, k) === norm(b, k);

/** DS19 api-gaps seam: the only place reading `RepoRow.project === null`. */
function nullRepos(system: SystemStatus | null): Option[] {
  return (system?.repos ?? [])
    .filter((r) => r.project === null)
    .map((r) => ({ value: r.repo, disabled: true }));
}

export function projectOptions(system: SystemStatus | null): Option[] {
  const ps = new Set<string>();
  for (const r of system?.repos ?? []) if (r.project !== null) ps.add(r.project);
  return [...sorted([...ps]).map((value) => ({ value, disabled: false })), ...nullRepos(system)];
}

export function repoOptions(system: SystemStatus | null, project: string): Option[] {
  const rs = (system?.repos ?? []).filter((r) => r.project !== null && r.project === project);
  return [...rs.map((r) => ({ value: r.repo, disabled: false })), ...nullRepos(system)];
}

export function defaults(
  f: Filters,
  from: BoardEntry | null,
  fromId: string | null,
  system: SystemStatus | null,
): FormValues {
  const project = from ? from.project : f.projects.length === 1 ? f.projects[0] : "";
  const ok = repoOptions(system, project)
    .filter((o) => !o.disabled)
    .map((o) => o.value);
  const picked = from ? [from.repo] : f.repos;
  const repos = picked.filter((r) => ok.includes(r));
  return {
    type: "task",
    title: "",
    description: "",
    project,
    repo: repos.length === 1 ? repos[0] : "",
    agent: "",
    model: "",
    effort: "",
    priority: "",
    size: "",
    category: "",
    deps: [],
    skips: [],
    reason: "",
    autoApprove: null,
    autoMerge: null,
    needsQa: null,
    relatesTo: fromId === null ? [] : [fromId],
  };
}

/** Auto Approve a type takes: a Task holds only the test-cases doc, a Spike none (R3.6). */
export const approveOf = (v: FormValues): DocKind[] | null =>
  v.type === "spike"
    ? null
    : v.type === "task"
      ? (v.autoApprove?.filter((d) => d === "test-cases") ?? null)
      : v.autoApprove;

/** DS10: one create body; deps and skips ride along only when set, so a plain create is byte-equal to before (R8.3). */
export function createPlan(v: FormValues): CreateItem {
  const body: CreateItem = {
    type: v.type,
    status: "planned",
    title: v.title,
    description: v.description,
    project: v.project,
    repo: v.repo,
    agent: v.agent || null,
    model: v.model || null,
    effort: v.effort || null,
    autoApprove: approveOf(v),
    relatesTo: v.relatesTo,
    quote: null,
  };
  // A Spike takes no Auto Merge, skips or QA declaration (R1.6, R2.5).
  if (v.autoMerge !== null && v.type !== "spike") body.autoMerge = v.autoMerge;
  if (v.needsQa !== null && v.type === "task") body.needsQa = v.needsQa;
  if (v.priority !== "") body.priority = v.priority;
  if (v.category !== "") body.category = v.category;
  if (v.size !== "" && v.type !== "task") body.size = v.size;
  if (v.deps.length > 0) body.deps = v.deps.map(({ target, until }) => ({ target, until }));
  const skips = v.type === "spec" ? v.skips : v.skips.filter((s) => s !== "qa");
  if (skips.length > 0 && v.type !== "spike") {
    body.skips = skips;
    body.skipsReason = v.reason;
  }
  return body;
}

export function fromView(v: ItemView): FormValues {
  return {
    type: v.type,
    title: v.title,
    description: v.description,
    project: v.project,
    repo: v.repo,
    agent: v.agent ?? "",
    model: v.model ?? "",
    effort: v.effort ?? "",
    priority: v.priority ?? "",
    size: v.size ?? "",
    category: v.category ?? "",
    deps: v.deps.map(({ target, until }) => ({ target, until })),
    skips: [...v.skips],
    reason: "",
    // G1: a Task retyped to Spec is stored unset. A Spec from an older daemon has no setting: its resolved value is its own.
    autoApprove:
      v.autoApproveSetting && v.type !== "spike"
        ? v.autoApproveSetting.own && [...v.autoApproveSetting.own]
        : v.type === "spec"
          ? [...v.autoApprove]
          : null,
    autoMerge: v.autoMergeSetting ? v.autoMergeSetting.own : v.autoMerge,
    needsQa: v.needsQa ?? null,
    relatesTo: [...v.relatesTo],
  };
}

export function equal(a: FormValues, b: FormValues): boolean {
  return [...KEYS, "relatesTo" as const].every((k) => same(a, b, k));
}

/** Type radio: sets type and size together. `saved` is the item's view as a form (null on create). */
export function retype(
  v: FormValues,
  t: ItemType,
  edit: boolean,
  saved: Pick<FormValues, "type" | "size"> | null,
): Pick<FormValues, "type" | "size"> {
  if (saved && t === saved.type) return { type: t, size: saved.size };
  if (t === "task") return { type: t, size: edit ? "tiny" : "" };
  return { type: t, size: SIZES[t].some((s) => s === v.size) ? v.size : "" };
}

export function diff(v: FormValues, view: ItemView): { cmd: CommandKind; field: FieldKey }[] {
  const b = fromView(view);
  const out: { cmd: CommandKind; field: FieldKey }[] = [];
  const size = v.size === "" || v.size === b.size ? undefined : v.size;
  if (v.type !== b.type)
    out.push({
      cmd: { kind: "edit-type", type: v.type, ...(size ? { size } : {}) },
      field: "type",
    });
  else if (size) out.push({ cmd: { kind: "edit-size", size }, field: "size" });
  if (v.title !== b.title)
    out.push({ cmd: { kind: "edit-title", title: v.title }, field: "title" });
  if (v.description !== b.description)
    out.push({
      cmd: { kind: "edit-description", description: v.description },
      field: "description",
    });
  for (const cmd of modelSends(v, b))
    out.push({
      cmd,
      field: cmd.kind === "edit-effort" ? "effort" : v.agent !== b.agent ? "agent" : "model",
    });
  if (v.category !== "" && v.category !== b.category)
    out.push({ cmd: { kind: "edit-category", category: v.category }, field: "category" });
  if (v.priority !== "" && v.priority !== b.priority)
    out.push({
      cmd: { kind: "edit-priority", priority: v.priority, quote: null },
      field: "priority",
    });
  const has = (ds: Dep[], d: Dep) => ds.some((x) => x.target === d.target && x.until === d.until);
  for (const d of b.deps)
    if (!has(v.deps, d))
      out.push({ cmd: { kind: "remove-dependency", target: d.target }, field: "deps" });
  for (const d of v.deps)
    if (!has(b.deps, d))
      out.push({
        cmd: { kind: "add-dependency", target: d.target, until: d.until },
        field: "deps",
      });
  if (v.type !== "spike" && !same(v, b, "skips"))
    out.push({ cmd: { kind: "set-skips", skips: v.skips, reason: v.reason }, field: "skips" });
  // Retyping to a Task gives it the create default, so only a Task kept as a Task sends its set.
  if (
    (v.type === "spec" || (v.type === "task" && b.type === "task")) &&
    !same({ ...v, autoApprove: approveOf(v) }, b, "autoApprove")
  )
    out.push({ cmd: { kind: "set-auto-approve", set: approveOf(v) }, field: "autoApprove" });
  if (v.type !== "spike" && v.autoMerge !== b.autoMerge)
    out.push({ cmd: { kind: "set-auto-merge", on: v.autoMerge }, field: "autoMerge" });
  // Retyping resets the declaration (R1.7), so a Task declares again after edit-type.
  if (v.type === "task" && v.needsQa !== null && (v.needsQa !== b.needsQa || v.type !== b.type))
    out.push({ cmd: { kind: "declare-qa", needs: v.needsQa }, field: "needsQa" });
  return out;
}

/** DS10: untouched fields follow `view`; touched fields keep the user's value and report a remote change. */
export function merge(
  values: FormValues,
  baseline: FormValues,
  view: ItemView,
): { values: FormValues; changed: FieldKey[] } {
  const next = fromView(view);
  const out: FormValues = { ...next };
  const keep = <K extends FieldKey>(k: K) => {
    out[k] = values[k];
  };
  const changed: FieldKey[] = [];
  for (const k of KEYS) {
    if (same(values, baseline, k)) continue;
    keep(k);
    if (!same(next, baseline, k)) changed.push(k);
  }
  return { values: out, changed };
}
