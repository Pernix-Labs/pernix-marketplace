import "./assign.css";
import { useState } from "preact/hooks";
import type { AssignmentView, CommandKind, Effort, ItemView } from "../api";
import { locksOf } from "../form/locks";
import { Kv, Panel } from "../item/kv";
import type { PartProps } from "../item/panels";
import { useLive } from "../live";
import { READ_ONLY, RECONNECT } from "../threads/title";
import { useNow } from "../time";
import { Assignee } from "../ui/Assignee";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { toast } from "../ui/toasts";
import type { Saved } from "./matrix";
import {
  ago,
  assigneeOf,
  attempts,
  dayTimeText,
  endText,
  livenessLine,
  sendCommand,
} from "./model";
import { MatrixPickers } from "./Pickers";

const SAVE_FAILED = "Couldn't save. Try again.";
const ALL_SKIPPED = ["code-review", "qa", "pr"] as const;

const savedOf = (v: ItemView): Saved => ({
  agent: v.agent ?? "",
  model: v.model ?? "",
  effort: v.effort ?? "",
});

function StartCard({ view: v, set, fresh }: PartProps) {
  const { writable, system, board } = useLive();
  const mobile = useMobile();
  const [busy, setBusy] = useState(false);
  const saved = savedOf(v);
  const off = !v.writable ? READ_ONLY : writable ? undefined : RECONNECT;
  const locked = locksOf(v);
  const ro = (f: "agent" | "model" | "effort") => ({
    readOnly: busy || !!off || !!v.startRequest || locked.has(f),
    helper: off,
  });
  const change = async (p: Partial<Saved>) => {
    const next = { ...saved, ...p };
    const sends: CommandKind[] = [];
    if (next.agent !== saved.agent || next.model !== saved.model)
      sends.push({
        kind: "edit-agent-model",
        agent: next.agent || null,
        model: next.model || null,
      });
    if (next.effort !== saved.effort)
      sends.push({ kind: "edit-effort", effort: (next.effort || null) as Effort | null });
    setBusy(true);
    for (const c of sends) {
      const r = await sendCommand(v.id, c, SAVE_FAILED);
      if (!r.ok) {
        toast("error", r.error);
        break;
      }
      if (r.applied.itemView) set(r.applied.itemView, r.applied.events);
      else void fresh();
    }
    setBusy(false);
  };
  const capacity = v.flags.some((f) => f.kind === "blocked" && f.reason === "capacity");
  const ip = system?.inProgress ?? board?.inProgress;
  return (
    <Panel title="Start">
      <div class="px-assign__pickers">
        <MatrixPickers
          values={saved}
          saved={saved}
          state={{ agent: ro("agent"), model: ro("model"), effort: ro("effort") }}
          size={mobile ? "touch" : "md"}
          onChange={change}
        />
      </div>
      <p class="px-assign__caption">
        Start asks the foreman to start the worker in its own Orca terminal. The item moves to{" "}
        {v.type === "spec" ? "Specifying" : "In Progress"} once the worker is running.
      </p>
      {capacity && (
        <p class="px-assign__caption">
          In-progress item limit reached{ip ? ` (${ip.count}/${ip.limit})` : ""}. Your request waits
          until an item leaves In Progress.
        </p>
      )}
    </Panel>
  );
}

// 08 gone frame: "14:02, 6m ago"; other states show the age only.
function heartbeatText(a: AssignmentView, now: number) {
  const hb = a.liveness?.heartbeat;
  if (!hb) return "None yet";
  if (a.liveness?.state !== "gone") return ago(hb, now);
  const hm = new Date(hb).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" });
  return `${hm}, ${ago(hb, now)}`;
}

export function AssignTab(props: PartProps) {
  const v = props.view;
  const { system } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const list = attempts(v);
  const open = list.find((x) => x.a.end === null);
  const human = v.assignee === "human";
  const terminal = v.status === "done" || v.status === "abandoned";
  const allSkipped = ALL_SKIPPED.every((s) => v.skips.includes(s));
  return (
    <section class="px-assign" aria-label="Assignments">
      {human && (
        <Panel title="You hold this item">
          <Assignee assignee="human" full />
          {system && system.sync.ownLogins.length > 0 && (
            <p class="px-assign__detail">{system.sync.ownLogins.join(", ")}</p>
          )}
          <p class="px-assign__body">
            No agent starts this item while you hold it. Steps that need your machine stay with you.
            {allSkipped && " Skips Code Review, QA and PR, so Move to Done closes it."}
          </p>
        </Panel>
      )}
      {!human && !terminal && v.status === "planned" && !open && <StartCard {...props} />}
      {open && (
        <Panel title="Current assignment" meta={`Attempt #${open.n}`}>
          <div class="px-assign__who">
            <Assignee assignee={assigneeOf(open.a)} full live={open.a.liveness?.state} />
            <span class="px-assign__detail">{livenessLine(open.a, now)}</span>
          </div>
          <dl class="px-kvs">
            <Kv k="Handle" mono>
              {typeof open.a.actor === "object" ? open.a.actor.agent.handle : "—"}
            </Kv>
            <Kv k="Worktree" mono>
              {open.a.worktree}
            </Kv>
            <Kv k="Dispatch" mono>
              {open.a.dispatch}
            </Kv>
            <Kv k="Task" mono>
              {open.a.task}
            </Kv>
            <Kv k="Started">{dayTimeText(open.a.started)}</Kv>
            <Kv k="Heartbeat">{heartbeatText(open.a, now)}</Kv>
            <Kv k="Last push" mono>
              {open.a.lastPushed?.slice(0, 7) ?? "—"}
            </Kv>
          </dl>
        </Panel>
      )}
      {list.length > 0 ? (
        <Panel
          title="Assignment history"
          meta={`${list.length} attempt${list.length === 1 ? "" : "s"}`}
        >
          <div class={`px-assign__history${mobile ? " px-assign__history--stacked" : ""}`}>
            <table>
              <thead>
                <tr>
                  {["#", "Agent", "Started", "Ended", "End reason", "Last push"].map((c) => (
                    <th key={c} scope="col">
                      {c}
                    </th>
                  ))}
                </tr>
              </thead>
              <tbody>
                {list.map(({ n, a }) => (
                  <tr key={a.dispatch}>
                    <td class="px-assign__mono">#{n}</td>
                    <td>
                      <Assignee assignee={assigneeOf(a)} />
                    </td>
                    <td>{dayTimeText(a.started)}</td>
                    <td>{a.end ? dayTimeText(a.end.at) : "—"}</td>
                    <td class="px-assign__end">{endText(a.end)}</td>
                    <td class="px-assign__mono">{a.lastPushed?.slice(0, 7) ?? "—"}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Panel>
      ) : (
        <EmptyState title="No runs yet" size={mobile ? "mobile" : "page"}>
          Each start adds an attempt here with its agent, terminal and end reason.
        </EmptyState>
      )}
    </section>
  );
}
