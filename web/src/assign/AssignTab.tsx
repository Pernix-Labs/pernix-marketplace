import "./assign.css";
import { useState } from "preact/hooks";
import type { AssignmentView, ItemView } from "../api";
import { locksOf } from "../form/locks";
import { Kv, Panel } from "../item/kv";
import type { PartProps } from "../item/panels";
import { useLive } from "../live";
import { hhmm, useNow } from "../time";
import { Assignee } from "../ui/Assignee";
import { Copyable } from "../ui/Copyable";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { PathLink } from "../ui/PathLink";
import { TermLink } from "../ui/TermLink";
import { modelSends, type Saved } from "./matrix";
import {
  ago,
  assigneeOf,
  attempts,
  canStart,
  dayTimeText,
  endText,
  livenessLine,
  offReason,
  openAssignment,
  sendApplied,
} from "./model";
import { MatrixPickers } from "./Pickers";

const SAVE_FAILED = "Couldn't save. Try again.";

const savedOf = (v: ItemView): Saved => ({
  agent: v.agent ?? "",
  model: v.model ?? "",
  effort: v.effort ?? "",
});

function StartCard({ view: v, set, fresh }: PartProps) {
  const { writable, system } = useLive();
  const mobile = useMobile();
  const [busy, setBusy] = useState(false);
  const saved = savedOf(v);
  const off = offReason(v, writable, system);
  const locked = locksOf(v);
  const ro = (f: "agent" | "model" | "effort") => ({
    readOnly: busy || !!off || !!v.startRequest || locked.has(f),
    helper: off,
  });
  const change = async (p: Partial<Saved>) => {
    setBusy(true);
    for (const c of modelSends({ ...saved, ...p }, saved))
      if (!(await sendApplied(v.id, c, SAVE_FAILED, { set, fresh }))) break;
    setBusy(false);
  };
  const capacity = v.flags.some((f) => f.kind === "blocked" && f.reason === "capacity");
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
        <p class="px-assign__caption">Your request waits until an item leaves In Progress.</p>
      )}
    </Panel>
  );
}

// 08 gone frame: "14:02, 6m ago"; other states show the age only.
function heartbeatText(a: AssignmentView, now: number) {
  const hb = a.liveness?.heartbeat;
  if (!hb) return "None yet";
  if (a.liveness?.state !== "gone") return ago(hb, now);
  return `${hhmm(hb)}, ${ago(hb, now)}`;
}

const pushText = (a: AssignmentView, now: number) => {
  const sha = a.lastPushed?.slice(0, 7) ?? "—";
  if (!a.lastPushed) return sha;
  const id = <Copyable text={a.lastPushed}>{sha}</Copyable>;
  return a.pushedAt != null ? (
    <>
      {id} · {ago(a.pushedAt, now)}
    </>
  ) : (
    id
  );
};

export function AssignTab(props: PartProps) {
  const v = props.view;
  const { system } = useLive();
  const mobile = useMobile();
  const now = useNow();
  const list = attempts(v);
  const oa = openAssignment(v);
  const open = list.find((x) => x.a === oa);
  const human = v.assignee === "human";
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
            {v.type === "spike" &&
              " Done needs the Spike report accepted and a follow-up or a no-follow-up reason."}
          </p>
        </Panel>
      )}
      {canStart(v) && <StartCard {...props} />}
      {open && (
        <Panel title="Current assignment" meta={`Attempt #${open.n}`}>
          <div class="px-assign__who">
            <Assignee
              assignee={assigneeOf(open.a)}
              full
              live={open.a.liveness?.state}
              term={(h) => <TermLink handle={h} />}
            />
            <span class="px-assign__detail">{livenessLine(open.a, now)}</span>
          </div>
          <dl class="px-kvs">
            <Kv k="Handle" mono>
              {typeof open.a.actor === "object" ? (
                <TermLink handle={open.a.actor.agent.handle} />
              ) : (
                "—"
              )}
            </Kv>
            <Kv k="Worktree" mono>
              <PathLink path={open.a.worktree} />
            </Kv>
            <Kv k="Dispatch" mono>
              <Copyable text={open.a.dispatch}>{open.a.dispatch}</Copyable>
            </Kv>
            <Kv k="Task" mono>
              <Copyable text={open.a.task}>{open.a.task}</Copyable>
            </Kv>
            <Kv k="Started">{dayTimeText(open.a.started)}</Kv>
            <Kv k="Heartbeat">{heartbeatText(open.a, now)}</Kv>
            <Kv k="Last push" mono>
              {pushText(open.a, now)}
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
                    <td class="px-assign__mono">{pushText(a, now)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        </Panel>
      ) : (
        <EmptyState title="This item has no runs yet" size={mobile ? "mobile" : "page"}>
          Each start adds an attempt here with its agent, terminal and end reason.
        </EmptyState>
      )}
    </section>
  );
}
