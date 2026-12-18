import "./stages.css";
import type { ActorView, ItemView, RunView, Verdict } from "../api";
import { KINDS } from "../board/Card";
import { docState, kindsOf } from "../docs/model";
import { docStateText } from "../docs/text";
import { legacyQa, reviewCap, roundRow, runTone } from "../reports/model";
import { CODE_REVIEW, RUNNING, roundOfText, roundText } from "../reports/text";
import { Link } from "../router";
import { flagReasonText } from "../text/flags";
import { actorText } from "../text/history";
import { docLabel } from "../text/labels";
import { phaseText, verdictText } from "../text/review";
import { Copyable } from "../ui/Copyable";
import { Who } from "../ui/Who";
import { Kv, Panel } from "./kv";
import type { PartProps } from "./panels";

const gate = (v: ItemView, i: number) => v.docs?.[i].gate ?? "missing";

const Chip = ({ v }: { v: Verdict | null }) =>
  v ? (
    <span class={`px-result px-result--${v === "pass" ? "pass" : "fail"}`}>{verdictText(v)}</span>
  ) : (
    <span class="px-result px-result--running">{RUNNING}</span>
  );

const who = (a: ActorView | null) => (a ? <Who a={a} text={actorText} /> : "None");

export function SpecCard({ view: v }: { view: ItemView }) {
  return (
    <Panel title="Spec docs">
      <ul class="px-stage">
        {kindsOf(v).map((d) => (
          <li key={d}>
            <Link class="px-stage__row" href={`/items/${v.id}/docs?doc=${d}`}>
              <span class={`px-pip px-pip--${gate(v, KINDS.indexOf(d))}`}>
                {"RDCT"[KINDS.indexOf(d)]}
              </span>
              <span class="px-stage__name">{docLabel(d)}</span>
              <span class="px-stage__meta">{docStateText(docState(v, d))}</span>
            </Link>
          </li>
        ))}
      </ul>
    </Panel>
  );
}

/** DS8 Code Review: one row per round with its finding count; title carries the served cap. */
export function ReviewCard({ view: v }: { view: ItemView }) {
  const last = v.review.rounds.at(-1);
  if (!last) return null;
  const cap = reviewCap(v);
  return (
    <Panel title={cap === null ? CODE_REVIEW : roundOfText(last.n, cap)}>
      <ul class="px-stage">
        {v.review.rounds.map((round) => {
          const r = roundRow(v, round);
          return (
            <li key={r.n}>
              <div class="px-stage__row">
                {r.report ? (
                  <Link class="px-stage__name" href={`/items/${v.id}/reports?report=${r.report}`}>
                    {roundText(r.n)}
                  </Link>
                ) : (
                  <span class="px-stage__name">{roundText(r.n)}</span>
                )}
                <Chip v={r.report ? r.verdict : null} />
                {r.found && <span class="px-stage__meta">{r.found}</span>}
                <span class="px-stage__meta">{who(r.reviewer)}</span>
              </div>
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}

/** DS8 QA: overall case verdict (per-case rows are on the Reports tab); latest run head + result. */
export function QaCard({ view: v }: { view: ItemView }) {
  const q = v.qa;
  const run = q.runs.at(-1);
  const legacy = legacyQa(v);
  return (
    <Panel title="QA" meta={legacy ? phaseText(q.phase) : undefined}>
      <dl class="px-kvs">
        {legacy && (
          <>
            <Kv k="Case author">{who(q.caseAuthor)}</Kv>
            <Kv k="Case reviewer">{who(q.caseReviewer)}</Kv>
            <Kv k="Case verdict">{q.caseVerdict ? <Chip v={q.caseVerdict} /> : "None"}</Kv>
          </>
        )}
        {run && (
          <Kv k="Latest run" mono>
            <Run run={run} />
          </Kv>
        )}
      </dl>
    </Panel>
  );
}

function Run({ run }: { run: RunView }) {
  const r = runTone(run);
  return (
    <>
      Head <Copyable text={run.head}>{run.head.slice(0, 7)}</Copyable>{" "}
      <span class={`px-result px-result--${r.toLowerCase()}`}>{r}</span>
    </>
  );
}

/** R8.2, R8.7: who asked the daemon to merge, and GitHub's refusal under the Attention flag text. */
export function PrCard({ view: v }: { view: ItemView }) {
  const req = v.pr?.mergeRequest;
  const refused = v.pr?.mergeRefused;
  if (!req && !refused) return null;
  const by = req && (typeof req.by === "object" ? v.actors[req.by.agent] : req.by);
  return (
    <Panel title="Merge">
      {by && (
        <p>
          Merge requested by <Who a={by} text={actorText} />
        </p>
      )}
      {refused && (
        <p role="alert">
          {!v.flags.some((f) => f.reason === "merge-refused") &&
            `${flagReasonText("merge-refused")} `}
          {refused.message}
        </p>
      )}
    </Panel>
  );
}

export function Stages({ view }: PartProps) {
  if (view.status === "specifying") return <SpecCard view={view} />;
  if (view.status === "pr") return <PrCard view={view} />;
  if (view.status === "code-review") return <ReviewCard view={view} />;
  if (view.status === "qa") return <QaCard view={view} />;
  return null;
}
