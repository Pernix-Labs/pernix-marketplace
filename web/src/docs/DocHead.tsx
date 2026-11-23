import type { DocKind, ItemView } from "../api";
import { Link } from "../router";
import { docLabel } from "../text/labels";
import { READ_ONLY } from "../threads/title";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { docState, recordText } from "./model";
import { APPROVE, docStateText, OPEN_NOTES, REQUEST_CHANGES } from "./text";

export const KINDS: readonly DocKind[] = ["requirements", "design", "tasks"];

/** DS4 switcher + header (shared with annotate). `head` false = switcher only (missing doc). */
export function DocHead({
  view,
  doc,
  mobile,
  head = true,
}: {
  view: ItemView;
  doc: DocKind;
  mobile: boolean;
  head?: boolean;
}) {
  const now = useNow();
  const base = `/items/${view.id}`;
  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const size = mobile ? "touch" : "sm";
  const state = docState(view, doc);
  const rec = head ? recordText(view, doc, now) : null;
  const current = view.docs?.[KINDS.indexOf(doc)].current;
  return (
    <div class="px-dochead">
      {!view.writable && (
        <Banner tone="info" title={READ_ONLY} size={mobile ? "mobile" : "desktop"} />
      )}
      <nav class="px-docswitch" aria-label="Spec docs">
        {KINDS.map((d, i) => (
          <Link
            key={d}
            href={`${base}/docs?doc=${d}`}
            class="px-docswitch__tab"
            aria-current={d === doc ? "page" : undefined}
          >
            <span class={`px-pip px-pip--${view.docs?.[i].gate ?? "missing"}`}>{"RDT"[i]}</span>
            {docLabel(d)}
          </Link>
        ))}
      </nav>
      {head && (
        <header class="px-dochead__head">
          <div class="px-dochead__text">
            <h2 class="px-dochead__title">
              {docLabel(doc)}
              <span class={`px-dochead__state px-dochead__state--${state}`}>
                {docStateText(state)}
              </span>
            </h2>
            {rec && (
              <p class="px-dochead__record">
                {rec.notes ? (
                  <>
                    {rec.text.slice(0, -OPEN_NOTES.length)}
                    <Link href={`${base}/attachments/${rec.notes}`}>{OPEN_NOTES}</Link>
                  </>
                ) : (
                  rec.text
                )}
              </p>
            )}
          </div>
          {state === "pending-review" && !ro && current && (
            <div class="px-dochead__actions">
              <Link
                href={`${base}/attachments/${current}`}
                class={`px-btn px-btn--secondary px-btn--${size}`}
              >
                {REQUEST_CHANGES}
              </Link>
              {/* Task 7 wires Approve (DS5). */}
              <Button variant="primary" size={size} disabled>
                {APPROVE}
              </Button>
            </div>
          )}
        </header>
      )}
    </div>
  );
}
