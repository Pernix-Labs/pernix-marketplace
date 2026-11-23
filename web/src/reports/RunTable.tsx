import type { CaseResult } from "../api";
import { Link } from "../router";
import { failText, outcomeText } from "../text/review";
import { COLUMNS, followUp, WAIVED } from "./text";

export const Chip = ({ tone, text }: { tone: string; text: string }) => (
  <span class={`px-result px-result--${tone}`}>{text}</span>
);

const tone = (c: CaseResult) =>
  c.waiver ? "waived" : typeof c.outcome === "object" ? "fail" : c.outcome;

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
              <td class="px-runtable__case">{c.case}</td>
              <td>
                <Chip tone={tone(c)} text={c.waiver ? WAIVED : outcomeText(c.outcome)} />
              </td>
              <td>{typeof c.outcome === "object" ? failText(c.outcome.fail) : "—"}</td>
              <td>
                {c.waiver ? (
                  <>
                    {c.waiver.reason}{" "}
                    <Link href={`/items/${c.waiver.followUp}`}>{followUp(c.waiver.followUp)}</Link>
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
