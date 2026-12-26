import "./roles.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type { AgentRole, Effort, RoleAgent, RoleAgentLevel } from "../api";
import { EffortIcon, LEVELS } from "../board/glyphs";
import { loader } from "../pages/lazy";
import { agentLabel, modelLabel } from "../text/labels";
import { ROLE_NAMES } from "../text/roles";
import { Avatar, logoFor } from "../ui/Avatar";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { toast } from "../ui/toasts";
import type { Saved } from "./matrix";
import { LEVEL } from "./model";
import { MatrixPickers } from "./Pickers";

const dialog = loader(() => import("../item/ConfirmDialog"));

export const ROLES = Object.keys(ROLE_NAMES) as AgentRole[];
export const USED_FROM =
  "Used from the next start. An agent that is already running does not change.";

export const toSaved = (e: RoleAgent): Saved => ({
  agent: e.agent,
  model: e.model ?? "",
  effort: e.effort ?? "",
});
export const toEntry = (s: Saved | null): RoleAgent | null =>
  s && { agent: s.agent, model: s.model || null, effort: (s.effort || null) as Effort | null };

export const inherited = (l: RoleAgentLevel) => `From the ${LEVEL[l]}`;
export const shortOf = (s: Saved) =>
  [modelLabel(s.agent, s.model), s.effort].filter(Boolean).join(", ");

export type RoleRow = {
  role: AgentRole;
  entry: Saved;
  own: boolean;
  from: string;
  /** The daemon checks model and effort against Orca's list (the item's own agent fields). */
  checked?: boolean;
  locked?: string;
};

export function AgentDialog({
  row,
  title,
  where,
  body,
  only,
  fallback,
  save,
  onClose,
}: {
  row: Pick<RoleRow, "entry" | "own" | "checked"> & { role?: AgentRole };
  title?: string;
  where: string;
  body: string;
  only?: readonly string[];
  fallback?: Saved;
  save(role: AgentRole | undefined, next: Saved | null): Promise<boolean | string>;
  onClose(): void;
}) {
  const mobile = useMobile();
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [next, setNext] = useState<Saved>(row.entry);
  const [tried, setTried] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    dialog.load().then(setMod, () => {
      toast("error", "Couldn't open. Try again.");
      onClose();
    });
  }, []);

  const send = async (value: Saved | null) => {
    if (busy) return false;
    setBusy(true);
    setError(null);
    const r = await save(row.role, value);
    setBusy(false);
    if (r === true) onClose();
    else {
      setTried(true);
      if (typeof r === "string") setError(r);
    }
    return r === true;
  };
  const confirm = () => {
    const same =
      next.agent === row.entry.agent &&
      next.model === row.entry.model &&
      next.effort === row.entry.effort;
    if (same && !tried) return onClose();
    // A failed save may have landed, all or in part, so going back is sent too: an inherited value as a clear.
    void send(same && !row.own ? null : next);
  };
  return (
    mod && (
      <mod.Confirm
        title={title ?? `${ROLE_NAMES[row.role as AgentRole]} agent for ${where}`}
        body={body}
        confirm="Save"
        busyLabel="Saving…"
        tone="primary"
        busy={busy}
        blocked={!next.agent}
        error={error ? [error] : null}
        also={
          fallback && row.own
            ? { label: `Use default: ${shortOf(fallback)}`, onClick: () => void send(null) }
            : undefined
        }
        onConfirm={confirm}
        onClose={() => !busy && onClose()}
      >
        <div class="px-roles__pickers">
          <MatrixPickers
            values={next}
            saved={row.entry}
            state={{
              agent: { readOnly: busy },
              model: { readOnly: busy },
              effort: { readOnly: busy },
            }}
            size={mobile ? "touch" : "md"}
            asGiven={!row.checked}
            only={only}
            onChange={(p) => setNext((n) => ({ ...n, ...p }))}
          />
        </div>
      </mod.Confirm>
    )
  );
}

export function RoleRows({
  rows,
  where,
  edit,
  off,
  save,
}: {
  rows: RoleRow[];
  where: string;
  edit: boolean;
  off?: string;
  save(role: AgentRole, next: Saved | null): Promise<boolean>;
}) {
  const mobile = useMobile();
  const [ask, setAsk] = useState<RoleRow | null>(null);
  const [busy, setBusy] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const size = mobile ? "touch" : "sm";

  const clear = async (role: AgentRole) => {
    if (busy) return;
    setBusy(true);
    const ok = await save(role, null);
    setBusy(false);
    // The Clear button leaves with the entry: its row's Change takes the focus.
    if (ok) list.current?.querySelector<HTMLElement>(`[data-role="${role}"] button`)?.focus();
  };
  return (
    <>
      <ul class="px-roles" ref={list}>
        {rows.map((r) => {
          const name = ROLE_NAMES[r.role];
          const { agent, model, effort } = r.entry;
          const ident = [
            agent ? agentLabel(agent) : (model || effort) && "No agent",
            model,
            effort && `effort ${effort}`,
          ]
            .filter(Boolean)
            .join(", ");
          return (
            <li key={r.role} class="px-roles__row" data-role={r.role}>
              <div class="px-roles__text">
                <span class="px-roles__name">{name}</span>
                <span class="px-roles__agent" title={ident}>
                  <span aria-hidden="true" class="px-roles__line">
                    {agent && <Avatar name={agentLabel(agent)} agent={logoFor(agent)} size="sm" />}
                    {agent ? modelLabel(agent, model) : ident}
                    {effort && (
                      <span class="px-roles__effort" title={effort}>
                        {LEVELS.includes(effort) ? <EffortIcon level={effort} /> : effort}
                      </span>
                    )}
                  </span>
                  <span class="px-sr-only">{ident}</span>
                </span>
                <span class="px-roles__from">{r.from}</span>
                {edit && r.locked && <span class="px-roles__from">{r.locked}</span>}
              </div>
              {edit && !r.locked && (
                <div class="px-roles__act">
                  <Button
                    size={size}
                    aria-label={`Change ${name} agent`}
                    aria-haspopup="dialog"
                    disabled={!!off}
                    title={off}
                    onClick={() => !busy && setAsk(r)}
                  >
                    Change
                  </Button>
                  {r.own && (
                    <Button
                      variant="ghost"
                      size={size}
                      aria-label={`Clear ${name} agent`}
                      aria-busy={busy || undefined}
                      disabled={!!off}
                      title={off}
                      onClick={() => void clear(r.role)}
                    >
                      Clear
                    </Button>
                  )}
                </div>
              )}
            </li>
          );
        })}
      </ul>
      {ask && (
        <AgentDialog
          row={ask}
          where={where}
          body={USED_FROM}
          save={save}
          onClose={() => setAsk(null)}
        />
      )}
    </>
  );
}
