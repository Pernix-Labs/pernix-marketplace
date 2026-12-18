import { useEffect } from "preact/hooks";
import type { AgentRole, CommandKind } from "../api";
import { modelSends, type Saved, savedOf } from "../assign/matrix";
import { offReason, sendApplied } from "../assign/model";
import { inherited, type RoleRow, RoleRows, toEntry, toSaved } from "../assign/RoleRows";
import { locksOf } from "../form/locks";
import { useLive } from "../live";
import { Panel } from "./kv";
import type { PartProps } from "./panels";

const NONE: Saved = { agent: "", model: "", effort: "" };

export function RoleAgents({ view: v, set, fresh }: PartProps) {
  const { writable, system } = useLive();
  // A project default changed: no item event says so.
  useEffect(() => {
    const on = (e: Event) => {
      if (JSON.parse((e as MessageEvent<string>).data).project === v.project) void fresh(true);
    };
    addEventListener("px-project", on);
    return () => removeEventListener("px-project", on);
  }, [v.project, fresh]);
  const own = savedOf(v);
  const hasOwn = !!(own.agent || own.model || own.effort);
  const rows = (v.roleAgents ?? []).map((r): RoleRow => {
    const item = r.role === "coordinator" ? hasOwn : r.level === "item";
    return {
      role: r.role,
      entry: r.role === "coordinator" && hasOwn ? own : toSaved(r.entry),
      own: item,
      from: item ? "Set on this item" : inherited(r.level),
      ...(r.role === "coordinator" && {
        checked: true,
        locked: locksOf(v).has("agent")
          ? "Can't change once the item has started."
          : v.startRequest
            ? "Can't change while a start is requested."
            : undefined,
      }),
    };
  });
  const save = async (role: AgentRole, next: Saved | null) => {
    const sends: CommandKind[] =
      role === "coordinator"
        ? modelSends(next ?? NONE, own)
        : [{ kind: "set-role-agent", role, entry: toEntry(next), quote: null }];
    for (const c of sends)
      if (!(await sendApplied(v.id, c, "Couldn't save. Try again.", { set, fresh }))) return false;
    return true;
  };
  return (
    <Panel title="Agents">
      <RoleRows
        rows={rows}
        where="this item"
        edit={v.writable && v.status !== "done" && v.status !== "abandoned"}
        off={offReason(v, writable, system)}
        save={save}
      />
    </Panel>
  );
}
