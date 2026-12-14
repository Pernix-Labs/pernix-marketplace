import type { Dependency, Flag } from "../api";
import { useBoard } from "../live";
import { Link } from "../router";
import { statusText } from "../text/labels";
import { Copyable } from "../ui/Copyable";
import { Icon } from "../ui/Icon";
import { StatusChip } from "../ui/StatusChip";
import { Panel } from "./HistoryList";

export const holds = (flags: Flag[], target: string) =>
  flags.some(
    (f) =>
      f.kind === "blocked" &&
      typeof f.reason === "object" &&
      "dependency" in f.reason &&
      f.reason.dependency.target === target,
  );

export function Dependencies({
  deps,
  flags,
  mobile,
}: {
  deps: Dependency[];
  flags: Flag[];
  mobile?: boolean;
}) {
  const board = useBoard();
  if (deps.length === 0) return null;
  return (
    <Panel title="Dependencies" meta={mobile ? undefined : "Gate point decides what waits"}>
      <ul class="px-deps">
        {deps.map((d) => {
          const e = board?.entries.find((x) => x.id === d.target);
          const lock = holds(flags, d.target);
          return (
            <li key={d.target} class="px-dep">
              <Copyable text={d.target}>
                <Link class="px-cite" href={`/items/${d.target}`}>
                  <Icon name="link" />
                  {d.target}
                </Link>
              </Copyable>
              <span class="px-dep__text">
                {e && <span class="px-dep__title">{e.title}</span>}
                <span class="px-dep__gate">until {d.until}</span>
              </span>
              {e && <StatusChip status={e.status} label={statusText(e.status, e.outcome)} />}
              {lock ? (
                <span class="px-dep__mark" role="img" aria-label="Still holds">
                  <Icon name="lock" />
                </span>
              ) : (
                e?.status === "done" && (
                  <span class="px-dep__mark" role="img" aria-label="Resolved">
                    <Icon name="check" />
                  </span>
                )
              )}
            </li>
          );
        })}
      </ul>
    </Panel>
  );
}
