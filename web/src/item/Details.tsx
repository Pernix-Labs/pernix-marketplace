import type { ComponentChildren } from "preact";
import type { ItemView, SystemStatus } from "../api";
import { actorText } from "../text/history";
import { docLabel, projectLabel, repoLabel, stageLabel } from "../text/labels";
import { Assignee } from "../ui/Assignee";
import { dayTimeText, Panel } from "./HistoryList";

export function Kv({
  k,
  mono,
  children,
}: {
  k: string;
  mono?: boolean;
  children: ComponentChildren;
}) {
  return (
    <div class="px-kv">
      <dt class="px-kv__key">{k}</dt>
      <dd class={mono ? "px-kv__val px-kv__val--mono" : "px-kv__val"}>{children}</dd>
    </div>
  );
}

export function agentText(v: ItemView): string {
  const am = [v.agent, v.model].filter(Boolean).join(" · ");
  if (!am) return "None";
  return v.effort ? `${am} · effort ${v.effort}` : am;
}

export function createdText(v: ItemView): string {
  const at = v.history[0]?.at;
  const by = `by ${actorText(v.createdBy)}`;
  return at === undefined ? by : `${by} · ${dayTimeText(at)}`;
}

export function Details({
  view: v,
  system,
  mobile,
}: {
  view: ItemView;
  system: SystemStatus | null;
  mobile?: boolean;
}) {
  const skips = v.skips.map(stageLabel).join(", ") || "None";
  const project = projectLabel(v.project, system);
  return (
    <>
      <Panel title="Details">
        <dl class="px-kvs">
          <Kv k="Assignee">
            <Assignee assignee={v.assignee} full />
          </Kv>
          {!mobile && <Kv k="Agent and model">{agentText(v)}</Kv>}
          <Kv k="Project">{project}</Kv>
          {!mobile && <Kv k="Repo">{repoLabel(v.repo, system)}</Kv>}
          {!mobile && (
            <Kv k="Branch" mono={v.branch !== null}>
              {v.branch ?? "Created on start"}
            </Kv>
          )}
          <Kv k="Skips">{skips}</Kv>
          {!mobile && <Kv k="Created">{createdText(v)}</Kv>}
        </dl>
      </Panel>
      {v.type === "spec" && (
        <Panel title="Approvals">
          <dl class="px-kvs">
            <Kv k="Auto Approve">{v.autoApprove.map(docLabel).join(", ") || "None"}</Kv>
            <Kv k="Auto Merge">{v.autoMerge ? "On" : "Off"}</Kv>
          </dl>
        </Panel>
      )}
    </>
  );
}
