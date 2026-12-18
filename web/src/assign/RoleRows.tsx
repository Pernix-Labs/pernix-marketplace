import "./roles.css";
import { useRef, useState } from "preact/hooks";
import type { AgentRole, Effort, RoleAgent, RoleAgentLevel } from "../api";
import { loader } from "../pages/lazy";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { toast } from "../ui/toasts";
import type { Saved } from "./matrix";
import { agentLine, LEVEL } from "./model";
import { MatrixPickers } from "./Pickers";

const dialog = loader(() => import("../item/ConfirmDialog"));

const NAMES: Record<AgentRole, string> = {
  coordinator: "Coordinator",
  product: "Product",
  architect: "Architect",
  teamlead: "Team lead",
  qa: "QA",
};
export const ROLES = Object.keys(NAMES) as AgentRole[];

export const toSaved = (e: RoleAgent): Saved => ({
  agent: e.agent,
  model: e.model ?? "",
  effort: e.effort ?? "",
});
export const toEntry = (s: Saved | null): RoleAgent | null =>
  s && { agent: s.agent, model: s.model || null, effort: (s.effort || null) as Effort | null };

export const inherited = (l: RoleAgentLevel) => `From the ${LEVEL[l]}`;

export type RoleRow = {
  role: AgentRole;
  entry: Saved;
  own: boolean;
  from: string;
  /** The daemon checks model and effort against Orca's list (the item's own agent fields). */
  checked?: boolean;
  locked?: string;
};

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
  const [ask, setAsk] = useState<{ row: RoleRow; next: Saved; tried?: boolean } | null>(null);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [busy, setBusy] = useState(false);
  const list = useRef<HTMLUListElement>(null);
  const size = mobile ? "touch" : "sm";

  const open = (row: RoleRow) =>
    dialog.load().then(
      (m) => {
        setMod(m);
        setAsk({ row, next: row.entry });
      },
      () => toast("error", "Couldn't open. Try again."),
    );
  const send = async (role: AgentRole, next: Saved | null) => {
    if (busy) return false;
    setBusy(true);
    const ok = await save(role, next);
    setBusy(false);
    return ok;
  };
  const clear = async (role: AgentRole) => {
    // The Clear button leaves with the entry: its row's Change takes the focus.
    if (await send(role, null))
      list.current?.querySelector<HTMLElement>(`[data-role="${role}"] button`)?.focus();
  };
  const confirm = async () => {
    if (!ask) return;
    const { row, next, tried } = ask;
    const same =
      next.agent === row.entry.agent &&
      next.model === row.entry.model &&
      next.effort === row.entry.effort;
    // A failed save may have landed, all or in part, so going back is sent too: an inherited value as a clear.
    const done = (same && !tried) || (await send(row.role, same && !row.own ? null : next));
    setAsk(done ? null : { ...ask, tried: true });
  };
  return (
    <>
      <ul class="px-roles" ref={list}>
        {rows.map((r) => {
          const name = NAMES[r.role];
          return (
            <li key={r.role} class="px-roles__row" data-role={r.role}>
              <div class="px-roles__text">
                <span class="px-roles__name">{name}</span>
                {agentLine(r.entry.agent, r.entry.model, r.entry.effort)}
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
                    onClick={() => !busy && void open(r)}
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
      {mod && ask && (
        <mod.Confirm
          title={`${NAMES[ask.row.role]} agent for ${where}`}
          body="Used from the next start. An agent that is already running does not change."
          confirm="Save"
          busyLabel="Saving…"
          tone="primary"
          busy={busy}
          blocked={!ask.next.agent}
          error={null}
          onConfirm={() => void confirm()}
          onClose={() => !busy && setAsk(null)}
        >
          <div class="px-roles__pickers">
            <MatrixPickers
              values={ask.next}
              saved={ask.row.entry}
              state={{
                agent: { readOnly: busy },
                model: { readOnly: busy },
                effort: { readOnly: busy },
              }}
              size={mobile ? "touch" : "md"}
              asGiven={!ask.row.checked}
              onChange={(p) => setAsk((a) => a && { ...a, next: { ...a.next, ...p } })}
            />
          </div>
        </mod.Confirm>
      )}
    </>
  );
}
