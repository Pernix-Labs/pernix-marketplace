import type { ComponentChildren } from "preact";
import type { ItemView } from "../api";
import { agentLabel, stageLabel, stagesOf, statusLabel } from "../text/labels";
import { age } from "../time";
import { Copyable } from "../ui/Copyable";
import { Kv } from "./Details";
import { Panel } from "./HistoryList";
import { Panel as Part, stages } from "./panels";
import { ciWaiting, prView } from "./pr";

const short = (sha: string) => sha.slice(0, 7);
const ago = (ms: number, now: number) => {
  const a = age(ms, now);
  return a === "now" ? a : `${a} ago`;
};

export function nextStageText(v: ItemView): string {
  const s = stagesOf(v.skips)[0];
  if (!s) return statusLabel("done");
  if (s === "code-review" && v.agent)
    return `${stageLabel(s)} by an agent other than ${agentLabel(v.agent)}.`;
  return stageLabel(s);
}

function lastPushAt(v: ItemView): number | null {
  for (let i = v.history.length - 1; i >= 0; i--) {
    const op = v.history[i].op;
    if (typeof op === "object" && "push" in op) return v.history[i].at;
  }
  return null;
}

type Res = "PASS" | "FAIL" | "Running" | "Waiting";
const Result = ({ r }: { r: Res }) => (
  <span class={`px-result px-result--${r.toLowerCase()}`}>{r}</span>
);

function Check({
  r,
  name,
  meta,
  href,
}: {
  r: Res;
  name: string;
  meta: ComponentChildren;
  href?: string | null;
}) {
  return (
    <li class="px-check-row">
      <Result r={r} />
      <span class="px-check-row__name">
        {href ? (
          <a href={href} target="_blank" rel="noopener noreferrer">
            {name}
          </a>
        ) : (
          name
        )}
      </span>
      <span class="px-check-row__meta">{meta}</span>
    </li>
  );
}

const noop = () => {};
const none = async () => null;

/** Specifying, Code Review and QA cards load as the stages part (DS1); display only, so no `set`/`fresh`. */
export function StageCard({ view: v, now }: { view: ItemView; now: number }) {
  if (v.status === "specifying" || v.status === "code-review" || v.status === "qa")
    return (
      <Part of={stages} props={{ view: v, set: noop, fresh: none }} failed="Can't load this card" />
    );
  if (v.status === "in-progress") {
    const at = lastPushAt(v);
    return (
      <Panel title="Implementation">
        <dl class="px-kvs">
          <Kv k="Last push" mono>
            {v.head ? (
              <>
                <Copyable text={v.head}>{short(v.head)}</Copyable>
                {at !== null && ` · ${ago(at, now)}`}
              </>
            ) : (
              "None"
            )}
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
        ? ciWaiting(v)
          ? "CI waiting"
          : "CI running"
        : v.mergeWaiting !== undefined
          ? "Merge waiting for GitHub"
          : "Ready to merge";
  return (
    <>
      <Panel title={`Pull request #${pr.number}`} meta={meta}>
        <ul class="px-checks">
          {p.rows.map((c, i) => (
            <Check
              key={i}
              r={c.result}
              name={c.name}
              href={c.href}
              meta={c.age === null ? "" : age(c.age, now)}
            />
          ))}
          {pr.conflict && <Check r="FAIL" name="Conflict" meta="" />}
          {pr.merged && (
            <Check
              r="PASS"
              name="Merged"
              meta={<Copyable text={pr.merged}>{short(pr.merged)}</Copyable>}
            />
          )}
          {pr.merged && <Check r={pr.cleanupDone ? "PASS" : "Running"} name="Cleanup" meta="" />}
        </ul>
      </Panel>
      {(pr.mergeRequest || pr.mergeRefused) && (
        <Part
          of={stages}
          props={{ view: v, set: noop, fresh: none }}
          failed="Can't load this card"
        />
      )}
    </>
  );
}
