import type { ComponentChildren } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { FieldState } from "../form/MainPanel";
import { fieldKeyLabel, NO_EFFORT, RETRY } from "../form/text";
import { agentLabel, effortLabel, modelLabel } from "../text/labels";
import { logoFor } from "../ui/Avatar";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Select, type SelectOption } from "../ui/Select";
import type { Mark } from "../ui/TextField";
import {
  AGENT_DEFAULT,
  AGENT_FIRST,
  agentChange,
  lists,
  modelChange,
  NO_AGENTS,
  NONE_OFFERED,
  NONE_YET,
  noEfforts,
  noModels,
  READ_FAILED,
  SAVED_IN_SETTINGS,
  type Saved,
  useMatrix,
} from "./matrix";
import { NewModel } from "./NewModel";
import "./pickers.css";

type Key = "agent" | "model" | "effort";

const one = (value: string, label = value): SelectOption[] => (value ? [{ value, label }] : []);

export function MatrixPickers({
  values: v,
  saved,
  state,
  size,
  onChange,
  children,
  aim = false,
  asGiven = false,
  only,
  matrix,
  marks,
  noSourceNotice = false,
}: {
  values: Saved;
  saved: Saved;
  state: Record<Key, FieldState>;
  size: "md" | "touch";
  onChange: (patch: Partial<Saved>) => void;
  children?: ComponentChildren;
  /** Focus the Agent field once its list is read, and keep it in view above the Save bar; "focus" does not scroll. */
  aim?: boolean | "focus";
  asGiven?: boolean;
  /** Agents offered in the list; all of Orca's when absent. */
  only?: readonly string[];
  /** The parent's `useMatrix()`, so its Retry refreshes the parent too; own read when absent. */
  matrix?: ReturnType<typeof useMatrix>;
  /** Marks of AI-written fields, each on its own Select. */
  marks?: Partial<Record<Key, Mark>>;
  /** Hides the source notice of the agent list; the caller says what it needs instead. */
  noSourceNotice?: boolean;
}) {
  const own = useMatrix(!matrix);
  const { m, failed, retry } = matrix ?? own;
  const agentField = useRef<HTMLDivElement>(null);
  const aimed = useRef(false);
  useEffect(() => {
    if (!aim || aimed.current || !(m || failed)) return;
    aimed.current = true;
    // The user has moved into another field since the page opened: leave focus and scroll alone.
    const active = document.activeElement;
    const typing = active?.matches("input, textarea, select") || !!active?.closest('[role="menu"]');
    if (typing && !agentField.current?.contains(active)) return;
    agentField.current?.querySelector<HTMLElement>(".px-select")?.focus({ preventScroll: true });
    if (aim === true) agentField.current?.scrollIntoView({ block: "center" });
  }, [aim, m, failed]);
  const l = m && lists(m, v.agent, v.model, saved, asGiven);
  const [typed, setTyped] = useState<string | null>(null);
  const pick = (patch: Partial<Saved>) => {
    setTyped(null);
    onChange(patch);
  };
  const ownAgent = m?.agents.find((x) => x.name === v.agent)?.own ?? null;
  const banner = size === "touch" ? "mobile" : "desktop";
  const label = (os: SelectOption[], x: string) => os.find((o) => o.value === x)?.label ?? x;
  // R2.8: until the list is read, the selects show the held values read-only.
  const ro = (k: Key) => ({ ...state[k], readOnly: state[k].readOnly || !l });
  const fixed = (k: Key, text: string, helper: string | undefined, locked = false) => (
    <div data-field={k} data-locked={locked ? "" : undefined}>
      <Select
        label={fieldKeyLabel(k)}
        options={[{ value: "", label: text }]}
        value=""
        size={size}
        {...state[k]}
        mark={marks?.[k]}
        helper={state[k].error ? state[k].helper : helper}
        readOnly
        onChange={() => {}}
      />
    </div>
  );
  return (
    <>
      {failed && (
        <div class="px-pickers__notice">
          <Banner
            tone="error"
            title={READ_FAILED}
            role="alert"
            size={banner}
            action={
              <Button size="sm" onClick={retry}>
                {RETRY}
              </Button>
            }
          />
        </div>
      )}
      {l?.notice && !noSourceNotice && (
        <div class="px-pickers__notice">
          <Banner tone={l.notice.tone} title={l.notice.title} size={banner}>
            {l.notice.body}
          </Banner>
        </div>
      )}
      <div data-field="agent" ref={agentField}>
        <Select
          label={fieldKeyLabel("agent")}
          options={
            l
              ? only
                ? l.agents.filter((o) => only.includes(o.value))
                : l.agents
              : one(v.agent, agentLabel(v.agent))
          }
          empty={NO_AGENTS}
          value={v.agent || null}
          avatar={v.agent ? logoFor(v.agent) : undefined}
          size={size}
          {...ro("agent")}
          mark={marks?.agent}
          onChange={(a) => a !== v.agent && pick(agentChange(a))}
        />
      </div>
      {l?.agentOnly ? (
        <>
          {fixed("model", NONE_OFFERED, undefined, true)}
          {fixed("effort", NONE_OFFERED, undefined, true)}
          <p class="px-pickers__helper">{noModels(agentLabel(v.agent))}</p>
        </>
      ) : (
        <>
          <div data-field="model">
            <Select
              label={fieldKeyLabel("model")}
              options={
                l
                  ? l.models
                  : asGiven && v.agent && !v.model
                    ? [{ value: "", label: AGENT_DEFAULT }]
                    : one(v.model, modelLabel(v.agent, v.model))
              }
              empty={
                !v.agent
                  ? AGENT_FIRST
                  : m?.source === "unavailable"
                    ? NO_AGENTS
                    : ownAgent
                      ? NONE_YET
                      : noModels(label(l?.agents ?? [], v.agent))
              }
              value={asGiven && v.agent ? v.model : v.model || null}
              size={size}
              {...ro("model")}
              mark={marks?.model}
              helper={typed !== null && typed === v.model ? SAVED_IN_SETTINGS : ro("model").helper}
              head={
                ownAgent && m ? (
                  <NewModel
                    agent={v.agent}
                    own={ownAgent}
                    onSaved={(name) => {
                      setTyped(name);
                      onChange(
                        modelChange(m, v.agent, name, v.effort, asGiven ? saved : undefined),
                      );
                      retry();
                    }}
                  />
                ) : undefined
              }
              onChange={(x) =>
                m &&
                x !== v.model &&
                pick(modelChange(m, v.agent, x, v.effort, asGiven ? saved : undefined))
              }
            />
          </div>
          {l && l.efforts.length === 0 ? (
            ownAgent?.efforts.length === 0 ? (
              fixed("effort", v.effort ? effortLabel(v.effort) : NONE_OFFERED, undefined, true)
            ) : (
              fixed("effort", NONE_OFFERED, noEfforts(label(l.models, v.model)))
            )
          ) : (
            <div data-field="effort">
              <Select
                label={fieldKeyLabel("effort")}
                options={l ? l.efforts : [{ value: "", label: NO_EFFORT }, ...one(v.effort)]}
                value={v.effort}
                size={size}
                {...ro("effort")}
                mark={marks?.effort}
                onChange={(effort) => pick({ effort })}
              />
            </div>
          )}
        </>
      )}
      {children}
    </>
  );
}
