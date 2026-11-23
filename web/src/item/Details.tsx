import type { ComponentChildren } from "preact";
import type { ItemView, SystemStatus } from "../api";
import { actorText } from "../text/history";
import { docLabel, projectLabel, repoLabel, stageLabel } from "../text/labels";
import { Assignee } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { terminal } from "./Header";
import { dayTimeText, Panel } from "./HistoryList";
import { part, useGesture } from "./panels";

const approvals = part("Approvals", () => import("./approvals"));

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
  const [ed, openEd, closeEd] = useGesture(approvals);
  const size = mobile ? "touch" : "sm";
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
          {v.writable && !terminal(v) && (
            <Button
              variant="secondary"
              size={size}
              onClick={openEd}
              onPointerEnter={approvals.prefetch}
              onFocus={approvals.prefetch}
            >
              Edit approvals
            </Button>
          )}
          {ed === "failed" && (
            <Banner
              tone="error"
              role="alert"
              title="Can't load this dialog"
              size={mobile ? "mobile" : "desktop"}
              action={
                <Button variant="secondary" size={size} onClick={openEd}>
                  Retry
                </Button>
              }
            />
          )}
          {ed && ed !== "failed" && <ed.Approvals onClose={closeEd} />}
        </Panel>
      )}
    </>
  );
}
