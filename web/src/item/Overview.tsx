import type { ItemView } from "../api";
import { Link } from "../router";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { Dependencies } from "./Dependencies";
import { HistoryList } from "./HistoryList";
import { StageCard } from "./StageCard";

export function Overview({
  view: v,
  now,
  mobile,
}: {
  view: ItemView;
  now: number;
  mobile: boolean;
}) {
  return (
    <>
      {v.descriptionHtml && <MarkdownHtml class="px-panel" html={v.descriptionHtml} />}
      <StageCard view={v} now={now} />
      <Dependencies deps={v.deps} flags={v.flags} mobile={mobile} />
      {!mobile && v.history.length > 0 && (
        <HistoryList
          view={v}
          now={now}
          limit={3}
          title="Recent history"
          meta={<Link href={`/items/${v.id}/history`}>All in History</Link>}
        />
      )}
    </>
  );
}
