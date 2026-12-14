import type { CaseResult, Verdict } from "../api";
import { Link } from "../router";
import { failText, outcomeText, verdictText } from "../text/review";
import { Copyable } from "../ui/Copyable";
import { PathLink } from "../ui/PathLink";
import type { CaseRow } from "./model";
import { CASE_COLUMNS, COLUMNS, followUp, RUNNING, WAIVED } from "./text";

export const Chip = ({ tone, text }: { tone: string; text: string }) => (
  <span class={`px-result px-result--${tone}`}>{text}</span>
);

export const VerdictChip = ({ v }: { v: Verdict | null }) =>
  v ? (
    <Chip tone={v === "pass" ? "pass" : "fail"} text={verdictText(v)} />
  ) : (
    <Chip tone="running" text={RUNNING} />
  );

const tone = (c: CaseResult) =>
  c.waiver ? "waived" : typeof c.outcome === "object" ? "fail" : c.outcome;

/** R2.2 / design Q2: a case string with a `/` and no whitespace is a path. */
export const isCasePath = (s: string) => /^\S*\/\S*$/.test(s);
const caseText = (s: string) => (isCasePath(s) ? <PathLink path={s} /> : s);

/** 06 run table; `stacked` = mobile rows (case + result first). */
export function RunTable({ cases, stacked }: { cases: CaseResult[]; stacked: boolean }) {
  return (
    <div class={`px-runtable${stacked ? " px-runtable--stacked" : ""}`}>
      <table>
        <thead>
          <tr>
            {COLUMNS.map((c) => (
              <th key={c} scope="col">
                {c}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {cases.map((c) => (
            <tr key={c.case}>
              <td class="px-runtable__case">
                <Copyable text={c.case}>{caseText(c.case)}</Copyable>
              </td>
              <td>
                <Chip tone={tone(c)} text={c.waiver ? WAIVED : outcomeText(c.outcome)} />
              </td>
              <td>{typeof c.outcome === "object" ? failText(c.outcome.fail) : "—"}</td>
              <td>
                {c.waiver ? (
                  <>
                    {c.waiver.reason}{" "}
                    <Copyable text={c.waiver.followUp}>
                      <Link href={`/items/${c.waiver.followUp}`}>
                        {followUp(c.waiver.followUp)}
                      </Link>
                    </Copyable>
                  </>
                ) : (
                  "—"
                )}
              </td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

/** 06 QA phase 1 per-case review table; `stacked` = mobile rows (case + verdict, then note). */
export function CaseTable({ rows, stacked }: { rows: CaseRow[]; stacked: boolean }) {
  return (
    <div class={`px-runtable px-casetable${stacked ? " px-runtable--stacked" : ""}`}>
      <table>
        <thead>
          <tr>
            {CASE_COLUMNS.map((c) => (
              <th key={c} scope="col">
                {c}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map((r) => (
            <tr key={r.path}>
              <td class="px-runtable__case">
                <Copyable text={r.id}>{r.id}</Copyable>
              </td>
              {!stacked && <td>{r.folder ?? "—"}</td>}
              <td>
                <VerdictChip v={r.verdict} />
              </td>
              {stacked && r.note && <td class="px-casetable__note">{r.note}</td>}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
