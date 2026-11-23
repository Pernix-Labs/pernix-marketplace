import type { ComponentChildren } from "preact";
import { useId } from "preact/hooks";
import type { Board, DocKind, Effort, ItemView, Stage, SystemStatus } from "../api";
import { docLabel, effortLabel, projectLabel, repoLabel, stageLabel } from "../text/labels";
import { Assignee } from "../ui/Assignee";
import { Avatar, LOGOS } from "../ui/Avatar";
import { Icon } from "../ui/Icon";
import { Select, type SelectOption } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { FieldShell, helpAttrs, TextField } from "../ui/TextField";
import { Toggle } from "../ui/Toggle";
import { agentSuggestions, modelSuggestions } from "./agents";
import { Deps } from "./Deps";
import type { FieldState, PanelProps } from "./MainPanel";
import { type Option, projectOptions, repoOptions } from "./state";
import {
  AGENT_HELPER,
  APPROVALS,
  APPROVALS_META,
  APPROVE_HELPER,
  ASSIGNEE,
  ASSIGNEE_SET,
  ASSIGNEE_UNSET,
  CHOOSE_PROJECT,
  CHOOSE_REPO,
  EFFORT_HELPER,
  FIXED,
  fieldKeyLabel,
  mergeHelper,
  modelHelper,
  NO_EFFORT,
  NO_PROJECT,
  NO_PROJECT_HELPER,
  NO_REPOS,
  PROJECT_HELPER,
  REPO_HELPER,
  STAGES_HELPER,
  WHERE,
  WHO,
} from "./text";

const STAGES: Stage[] = ["code-review", "qa", "pr"];
const DOCS: DocKind[] = ["requirements", "design", "tasks"];
const EFFORTS: Effort[] = ["low", "medium", "high"];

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

/** A text input with native suggestions; Agent shows its logo when it has one (DS6, K26). */
function Suggest({
  label,
  value,
  list,
  logo,
  touch,
  state,
  onInput,
}: {
  label: string;
  value: string;
  list: string[];
  logo: boolean;
  touch: boolean;
  state: FieldState;
  onInput: (v: string) => void;
}) {
  const id = useId();
  const t = { label, helper: state.helper, error: state.error };
  return (
    <FieldShell id={id} {...t} size={touch ? "touch" : "md"} readOnly={state.readOnly}>
      {logo && LOGOS.has(value) && (
        <span class="px-select__avatar" aria-hidden="true">
          <Avatar name={value} agent={value} size="sm" />
        </span>
      )}
      <input
        class="px-field__input"
        {...helpAttrs(id, t)}
        list={`${id}-list`}
        value={value}
        readOnly={state.readOnly}
        aria-readonly={state.readOnly || undefined}
        autocomplete="off"
        onInput={(e) => onInput(e.currentTarget.value)}
      />
      <datalist id={`${id}-list`}>
        {list.map((x) => (
          <option key={x} value={x} />
        ))}
      </datalist>
    </FieldShell>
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
  board,
  view,
}: PanelProps & { board: Board | null; view: ItemView | null }) {
  const size = mobile ? "touch" : "md";
  const id = useId();
  const assignee = view?.assignee;
  return (
    <>
      <div class="px-form__pair">
        <div data-field="agent">
          <Suggest
            label={fieldKeyLabel("agent")}
            value={v.agent}
            list={agentSuggestions(board)}
            logo
            touch={mobile}
            state={field("agent", AGENT_HELPER)}
            onInput={(agent) => set({ agent })}
          />
        </div>
        <div data-field="model">
          <Suggest
            label={fieldKeyLabel("model")}
            value={v.model}
            list={modelSuggestions(board, v.agent)}
            logo={false}
            touch={mobile}
            state={field("model", v.agent ? modelHelper(v.agent) : undefined)}
            onInput={(model) => set({ model })}
          />
        </div>
      </div>
      <div class="px-form__pair">
        <div data-field="effort">
          <Select
            label={fieldKeyLabel("effort")}
            options={[
              { value: "", label: NO_EFFORT },
              ...EFFORTS.map((e) => ({ value: e, label: effortLabel(e) })),
            ]}
            value={v.effort}
            size={size}
            {...field("effort", EFFORT_HELPER)}
            onChange={(e) => set({ effort: e as Effort | "" })}
          />
        </div>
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
      </div>
    </>
  );
}

export function SidePanels(
  p: PanelProps & {
    system: SystemStatus | null;
    board: Board | null;
    view: ItemView | null;
    baseSkips: Stage[];
    depErrors: Record<string, string>;
  },
) {
  const { values: v, set, field, mobile, view } = p;
  const uid = useId();
  const deps = field("deps");
  const skips = field("skips", STAGES_HELPER);
  const reason = field("reason");
  const changed = [...v.skips].sort().join() !== [...p.baseSkips].sort().join();
  const approve = field("autoApprove", APPROVE_HELPER);
  const merge = field("autoMerge", mergeHelper(v.autoMerge));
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
      <Panel title={fieldKeyLabel("skips")}>
        <fieldset
          class="px-form__checks"
          data-field="skips"
          aria-describedby={`${uid}-skips`}
          aria-invalid={!!skips.error || undefined}
        >
          <legend class="px-sr-only">{fieldKeyLabel("skips")}</legend>
          <div class="px-form__checkrow">
            {STAGES.map((s) => (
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
          <p id={`${uid}-skips`} class={`px-field__helper${skips.error ? " px-form__error" : ""}`}>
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
      {v.type === "spec" && (
        <Panel title={APPROVALS} meta={APPROVALS_META}>
          <div data-field="autoApprove">
            <Select
              multiple
              label={fieldKeyLabel("autoApprove")}
              options={DOCS.map((d) => ({ value: d, label: docLabel(d) }))}
              value={v.autoApprove}
              size={mobile ? "touch" : "md"}
              {...approve}
              onChange={(a) =>
                set({ autoApprove: DOCS.filter((d) => (a as DocKind[]).includes(d)) })
              }
            />
          </div>
          <div data-field="autoMerge">
            <Toggle
              label={fieldKeyLabel("autoMerge")}
              description={merge.error ?? merge.helper}
              checked={v.autoMerge}
              invalid={!!merge.error}
              readOnly={merge.readOnly}
              size={mobile ? "touch" : "md"}
              onChange={(autoMerge) => set({ autoMerge })}
            />
          </div>
        </Panel>
      )}
    </div>
  );
}
