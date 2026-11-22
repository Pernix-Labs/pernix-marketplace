import type { ItemView, Stage } from "../api";
import { stageLabel, statusLabel } from "../text/labels";
import { age } from "../time";
import { Kv } from "./Details";
import { Panel } from "./HistoryList";
import { prView } from "./pr";

const STAGES: Stage[] = ["code-review", "qa", "pr"];
const short = (sha: string) => sha.slice(0, 7);
const ago = (ms: number, now: number) => {
  const a = age(ms, now);
  return a === "now" ? a : `${a} ago`;
};

export function nextStageText(v: ItemView): string {
  const s = STAGES.find((x) => !v.skips.includes(x));
  if (!s) return statusLabel("done");
  if (s === "code-review" && v.agent) return `${stageLabel(s)} by an agent other than ${v.agent}.`;
  return stageLabel(s);
}

function lastPushAt(v: ItemView): number | null {
  for (let i = v.history.length - 1; i >= 0; i--) {
    const op = v.history[i].op;
    if (typeof op === "object" && "push" in op) return v.history[i].at;
  }
  return null;
}

type Res = "PASS" | "FAIL" | "Running";
const Result = ({ r }: { r: Res }) => (
  <span class={`px-result px-result--${r.toLowerCase()}`}>{r}</span>
);

function Check({ r, name, meta }: { r: Res; name: string; meta: string }) {
  return (
    <li class="px-check-row">
      <Result r={r} />
      <span class="px-check-row__name">{name}</span>
      <span class="px-check-row__meta">{meta}</span>
    </li>
  );
}

/** DV10a: Specifying, Code Review and QA cards are not rendered. */
export function StageCard({ view: v, now }: { view: ItemView; now: number }) {
  if (v.status === "in-progress") {
    const at = lastPushAt(v);
    return (
      <Panel title="Implementation">
        <dl class="px-kvs">
          <Kv k="Last push" mono>
            {v.head ? (at === null ? short(v.head) : `${short(v.head)} · ${ago(at, now)}`) : "None"}
          </Kv>
          <Kv k="Next stage">{nextStageText(v)}</Kv>
        </dl>
      </Panel>
    );
  }
  const p = v.status === "pr" ? prView(v) : null;
  if (!p || !v.pr) return null;
  const pr = v.pr;
  const meta = pr.merged
    ? "Cleanup"
    : typeof pr.ci === "object"
      ? "CI failed"
      : pr.ci === "pending"
        ? "CI running"
        : "Ready to merge";
  return (
    <Panel title={`Pull request #${pr.number}`} meta={meta}>
      <ul class="px-checks">
        {p.checks.map((c) => (
          <Check
            key={c.name}
            r={c.result}
            name={c.name}
            meta={c.age === null ? "" : age(c.age, now)}
          />
        ))}
        {pr.conflict && <Check r="FAIL" name="Conflict" meta="" />}
        {pr.merged && <Check r="PASS" name="Merged" meta={short(pr.merged)} />}
        {pr.merged && <Check r={pr.cleanupDone ? "PASS" : "Running"} name="Cleanup" meta="" />}
      </ul>
    </Panel>
  );
}
