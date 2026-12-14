import type { ComponentChildren } from "preact";
import { useEffect, useId, useState } from "preact/hooks";
import type { Board, DocKind, ItemView, Stage, SystemStatus } from "../api";
import { MatrixPickers } from "../assign/Pickers";
import { autoApproveDefault, autoMergeDefault } from "../client/settings";
import { docLabel, projectLabel, repoLabel, type Seg, stageLabel } from "../text/labels";
import { Assignee } from "../ui/Assignee";
import { Icon } from "../ui/Icon";
import { Radio } from "../ui/Radio";
import { Select, type SelectOption } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { FieldShell, TextField } from "../ui/TextField";
import { Deps } from "./Deps";
import type { PanelProps } from "./MainPanel";
import { approveOf, type Option, projectOptions, repoOptions } from "./state";
import {
  AGENT_HELPER,
  APPROVALS,
  APPROVALS_META,
  ASSIGNEE,
  ASSIGNEE_SET,
  ASSIGNEE_UNSET,
  approveHelper,
  approveOptions,
  CHOOSE_PROJECT,
  CHOOSE_REPO,
  DOCUMENTS,
  EFFORT_HELPER,
  FIXED,
  fieldKeyLabel,
  mergeHelper,
  mergeOptions,
  modelHelper,
  NO_PROJECT,
  NO_PROJECT_HELPER,
  NO_REPOS,
  PROJECT_EMPTY,
  PROJECT_FIRST,
  PROJECT_HELPER,
  REPO_HELPER,
  STAGES_HELPER,
  WHERE,
  WHO,
} from "./text";

const STAGES: Stage[] = ["code-review", "qa", "pr"];
const DOCS: DocKind[] = ["requirements", "design", "test-cases", "tasks"];
const TASK_DOCS: DocKind[] = ["test-cases"];

function Panel({
  title,
  meta,
  children,
}: {
  title: string;
  meta?: string;
  children: ComponentChildren;
}) {
  return (
    <section class="px-panel px-form__panel">
      <div class="px-form__head">
        <h2 class="px-form__title">{title}</h2>
        {meta && <span class="px-form__meta">{meta}</span>}
      </div>
      {children}
    </section>
  );
}

/** `repo` labels the "No project" rows, which are repos (DS19). */
export const toSelect = (
  os: Option[],
  label: (v: string) => string,
  repo: (r: string) => string = label,
): SelectOption[] =>
  os.map((o) =>
    o.disabled
      ? {
          value: o.value,
          label: repo(o.value),
          group: NO_PROJECT,
          disabled: true,
          helper: NO_PROJECT_HELPER,
        }
      : { value: o.value, label: label(o.value) },
  );

function Where({
  values: v,
  set,
  field,
  mobile,
  system,
  edit,
}: PanelProps & { system: SystemStatus | null; edit: boolean }) {
  const size = mobile ? "touch" : "md";
  const repo = (r: string) => repoLabel(r, system);
  const project = (p: string) => projectLabel(p, system);
  const p = field("project", edit ? FIXED : PROJECT_HELPER);
  const r = field("repo", edit ? FIXED : REPO_HELPER);
  if (edit)
    return (
      <div class="px-form__pair">
        <div data-field="project">
          <Select
            label={fieldKeyLabel("project")}
            options={[{ value: v.project, label: project(v.project) }]}
            value={v.project}
            size={size}
            readOnly
            helper={FIXED}
            onChange={() => {}}
          />
        </div>
        <div data-field="repo">
          <Select
            label={fieldKeyLabel("repo")}
            options={[{ value: v.repo, label: repo(v.repo) }]}
            value={v.repo}
            size={size}
            readOnly
            helper={FIXED}
            onChange={() => {}}
          />
        </div>
      </div>
    );
  if (!system)
    return (
      <div class="px-form__pair" aria-busy="true">
        {[fieldKeyLabel("project"), fieldKeyLabel("repo")].map((l) => (
          <div key={l} class="px-field">
            <span class="px-field__label">{l}</span>
            <Skeleton />
          </div>
        ))}
      </div>
    );
  if (system.repos.length === 0) return <p class="px-form__note">{NO_REPOS}</p>;
  const projects = projectOptions(system);
  // DS19: every repo has no project, so there is nothing to choose; the refusal still lands here.
  if (projects.every((o) => o.disabled))
    return (
      <div class="px-field" data-field="project">
        <span class="px-field__label">{NO_PROJECT}</span>
        <ul class="px-form__noproj">
          {projects.map((o) => (
            <li key={o.value} aria-disabled="true">
              {repo(o.value)}
            </li>
          ))}
        </ul>
        <p class="px-field__helper">{NO_PROJECT_HELPER}</p>
        {(p.error ?? r.error) && <p class="px-form__error">{p.error ?? r.error}</p>}
      </div>
    );
  const repos = repoOptions(system, v.project);
  return (
    <div class="px-form__pair">
      <div data-field="project">
        <Select
          label={fieldKeyLabel("project")}
          options={toSelect(projects, project, repo)}
          value={v.project || null}
          placeholder={CHOOSE_PROJECT}
          size={size}
          {...p}
          onChange={(x) =>
            set({
              project: x,
              repo: repoOptions(system, x).some((o) => o.value === v.repo && !o.disabled)
                ? v.repo
                : "",
            })
          }
        />
      </div>
      <div data-field="repo">
        <Select
          label={fieldKeyLabel("repo")}
          options={toSelect(repos, repo)}
          value={v.repo || null}
          empty={v.project ? PROJECT_EMPTY : PROJECT_FIRST}
          placeholder={CHOOSE_REPO}
          size={size}
          {...r}
          onChange={(x) => set({ repo: x })}
        />
      </div>
    </div>
  );
}

function Who({
  values: v,
  set,
  field,
  mobile,
  view,
  aim,
}: PanelProps & { view: ItemView | null; aim?: boolean }) {
  const size = mobile ? "touch" : "md";
  const id = useId();
  const assignee = view?.assignee;
  return (
    <div class="px-form__pair">
      <MatrixPickers
        values={v}
        saved={{ agent: view?.agent ?? "", model: view?.model ?? "", effort: view?.effort ?? "" }}
        state={{
          agent: field("agent", AGENT_HELPER),
          model: field("model", v.agent ? modelHelper(v.agent) : undefined),
          effort: field("effort", EFFORT_HELPER),
        }}
        size={size}
        onChange={set}
        aim={aim}
      >
        {assignee && (
          <FieldShell
            id={id}
            label={ASSIGNEE}
            helper={assignee === "none" ? ASSIGNEE_UNSET : ASSIGNEE_SET}
            size={size}
            readOnly
          >
            <output id={id} class="px-field__input" aria-describedby={`${id}-help`}>
              <Assignee assignee={assignee} />
            </output>
          </FieldShell>
        )}
      </MatrixPickers>
    </div>
  );
}

export function SidePanels(
  p: PanelProps & {
    system: SystemStatus | null;
    board: Board | null;
    view: ItemView | null;
    baseSkips: Stage[];
    depErrors: Record<string, Seg[]>;
    aim?: boolean;
  },
) {
  const { values: v, set, field, mobile, view } = p;
  const uid = useId();
  const deps = field("deps");
  const skips = field("skips", STAGES_HELPER);
  const reason = field("reason");
  const changed = [...v.skips].sort().join() !== [...p.baseSkips].sort().join();
  const approve = field("autoApprove", approveHelper(approveOf(v)));
  const merge = field("autoMerge", mergeHelper(v.autoMerge));
  const spec = v.type === "spec";
  const spike = v.type === "spike";
  const docs = spec ? DOCS : TASK_DOCS;
  const qa = field("needsQa");
  // A Task's QA stage follows its declaration, and a Spike's stages are fixed (R1.6, R4.4).
  const stages = spec ? STAGES : STAGES.filter((s) => s !== "qa");
  const known = view?.autoMergeSetting?.default;
  // null: not read yet; undefined: an older daemon without the route (G6).
  const [read, setRead] = useState<boolean | null | undefined>(null);
  useEffect(() => {
    if (known === undefined && read === null)
      void autoMergeDefault().then((r) =>
        r.ok
          ? setRead(r.value.on)
          : "status" in r.fail && r.fail.status === 404 && setRead(undefined),
      );
  }, [known, read]);
  const old = !!view && !view.autoMergeSetting;
  const d = old ? undefined : (known ?? read);
  // No Use default row: an unset field starts Off.
  useEffect(() => {
    if (d === undefined && v.autoMerge === null) set({ autoMerge: false });
  }, [d, v.autoMerge]);
  const knownA = view?.autoApproveSetting?.default;
  const [readA, setReadA] = useState<boolean | null | undefined>(null);
  useEffect(() => {
    if (!spike && knownA === undefined && readA === null)
      void autoApproveDefault().then((r) =>
        r.ok
          ? setReadA(r.value.on)
          : "status" in r.fail && r.fail.status === 404 && setReadA(undefined),
      );
  }, [spike, knownA, readA]);
  const dA = view?.type === "spec" && !view.autoApproveSetting ? undefined : (knownA ?? readA);
  useEffect(() => {
    // Every doc: approveOf narrows a Task to test cases, and a switch to Spec keeps all four.
    if (!spike && dA === undefined && v.autoApprove === null) set({ autoApprove: DOCS });
  }, [spike, dA, v.autoApprove]);
  return (
    <div class="px-form__side">
      <Panel title={WHERE}>
        <Where {...p} edit={view !== null} />
      </Panel>
      <Panel title={WHO}>
        <Who {...p} />
      </Panel>
      <Panel title={fieldKeyLabel("deps")}>
        <div data-field="deps">
          <Deps
            deps={v.deps}
            onChange={(d) => set({ deps: d })}
            board={p.board}
            view={view}
            self={view?.id ?? null}
            errors={p.depErrors}
            readOnly={deps.readOnly}
          />
          {(deps.error ?? deps.helper) && (
            <p class={deps.error ? "px-form__error" : "px-field__helper"}>
              {deps.error ?? deps.helper}
            </p>
          )}
        </div>
      </Panel>
      {v.type === "task" && (
        <Panel title={fieldKeyLabel("needsQa")}>
          <div data-field="needsQa">
            <Radio
              label={fieldKeyLabel("needsQa")}
              hideLabel
              helper={qa.error ?? qa.helper}
              options={[
                // A declaration is never withdrawn (R4.6): Undeclared is a choice only before one.
                ...(view?.type === "task" && view.needsQa !== undefined
                  ? []
                  : [{ value: "", label: "Undeclared" }]),
                { value: "yes", label: "Needs QA" },
                { value: "no", label: "No QA" },
              ]}
              value={v.needsQa === null ? "" : v.needsQa ? "yes" : "no"}
              invalid={!!qa.error}
              readOnly={qa.readOnly}
              onChange={(k) => set({ needsQa: k === "" ? null : k === "yes" })}
            />
          </div>
        </Panel>
      )}
      {!spike && (
        <Panel title={fieldKeyLabel("skips")}>
          <fieldset
            class="px-form__checks"
            data-field="skips"
            aria-describedby={`${uid}-skips`}
            aria-invalid={!!skips.error || undefined}
          >
            <legend class="px-sr-only">{fieldKeyLabel("skips")}</legend>
            <div class="px-form__checkrow">
              {stages.map((s) => (
                // ui/Checkbox has no read-only state and is an entry file, so the row is inline.
                <label key={s} class="px-check">
                  <input
                    type="checkbox"
                    class="px-sr-only"
                    aria-readonly={skips.readOnly || undefined}
                    checked={v.skips.includes(s)}
                    onClick={(e) => skips.readOnly && e.preventDefault()}
                    onChange={(e) =>
                      set({
                        skips: e.currentTarget.checked
                          ? STAGES.filter((x) => x === s || v.skips.includes(x))
                          : v.skips.filter((x) => x !== s),
                      })
                    }
                  />
                  <span class="px-check__box" aria-hidden="true">
                    <Icon name="check" />
                  </span>
                  {`Skip ${stageLabel(s)}`}
                </label>
              ))}
            </div>
            <p
              id={`${uid}-skips`}
              class={`px-field__helper${skips.error ? " px-form__error" : ""}`}
            >
              {skips.error ?? skips.helper}
            </p>
          </fieldset>
          {changed && (
            <div data-field="reason">
              <TextField
                label={fieldKeyLabel("reason")}
                size={mobile ? "touch" : "md"}
                value={v.reason}
                {...reason}
                onInput={(e) => set({ reason: e.currentTarget.value })}
              />
            </div>
          )}
        </Panel>
      )}
      {!spike && (
        <Panel title={APPROVALS} meta={APPROVALS_META}>
          <div data-field="autoApprove">
            {dA !== undefined && (
              <Radio
                label={fieldKeyLabel("autoApprove")}
                helper={approve.error ?? approve.helper}
                options={approveOptions(dA)}
                value={v.autoApprove === null ? "default" : "choose"}
                invalid={!!approve.error}
                readOnly={approve.readOnly}
                onChange={(k) =>
                  set({ autoApprove: k === "default" ? null : dA === false ? [] : docs })
                }
              />
            )}
            {(dA === undefined || v.autoApprove !== null) && (
              <Select
                multiple
                label={dA === undefined ? fieldKeyLabel("autoApprove") : DOCUMENTS}
                options={docs.map((d) => ({ value: d, label: docLabel(d) }))}
                value={approveOf(v) ?? docs}
                size={mobile ? "touch" : "md"}
                {...(dA === undefined ? approve : { readOnly: approve.readOnly })}
                onChange={(a) =>
                  set({ autoApprove: docs.filter((d) => (a as DocKind[]).includes(d)) })
                }
              />
            )}
          </div>
          <div data-field="autoMerge">
            <Radio
              label={fieldKeyLabel("autoMerge")}
              helper={merge.error ?? merge.helper}
              options={mergeOptions(d)}
              value={v.autoMerge === null ? "default" : v.autoMerge ? "on" : "off"}
              invalid={!!merge.error}
              readOnly={merge.readOnly}
              onChange={(k) => set({ autoMerge: k === "default" ? null : k === "on" })}
            />
          </div>
        </Panel>
      )}
    </div>
  );
}
