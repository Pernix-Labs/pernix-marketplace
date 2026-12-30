import "./docs.css";
import { useRef, useState } from "preact/hooks";
import type { Applied, DocKind, EventView, ItemView } from "../api";
import { KINDS } from "../board/Card";
import { action, command, item } from "../client/routes";
import { MissingNote } from "../item/MissingNote";
import { part } from "../item/panels";
import { useLive } from "../live";
import { announcement } from "../move/flow";
import { Link } from "../router";
import { docNeeded } from "../text/flags";
import { docLabel, type Seg, segsText } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { RECONNECT, readOnlyText } from "../threads/title";
import { useNow } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Segs } from "../ui/TermLink";
import { toast } from "../ui/toasts";
import { docState, kindsOf, recordText, shownHash } from "./model";
import {
  APPROVE,
  APPROVE_FAILED,
  APPROVING,
  approvedText,
  confirmBody,
  confirmButton,
  confirmTitle,
  docStateText,
  LOAD_FAILED,
  MISMATCH,
  OPEN_FAILED,
  OPEN_NOTES,
  REQUEST_CHANGES,
} from "./text";

export { KINDS };

const DECISION = "An earlier doc changed. The coordinator decides whether this doc still fits.";
const NO_APPROVAL = "QA is skipped, so the test cases need no approval.";

export type ApproveAnswer =
  | { ok: true; applied: Applied }
  | { ok: false; error: Seg[]; refused: boolean; mismatch: boolean };

/** DS5: one key per opening; every Retry of this opening reuses it. `hash` is the version shown when it opened. */
export function approveOpening(
  id: string,
  doc: DocKind,
  hash: string,
): () => Promise<ApproveAnswer> {
  const send = action((key: string) =>
    command(id, { kind: "approve-doc", doc, hash, via: "ui", quote: null }, key),
  );
  return async () => {
    const r = await send();
    if (r.ok) return { ok: true, applied: r.value };
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      const rule = "rule" in d ? d.rule : null;
      const mismatch = typeof rule === "object" && rule !== null && "doc-hash-mismatch" in rule;
      const text = rule ? ruleSegs(rule, {}, f.error.message) : [f.error.message];
      return { ok: false, refused: true, mismatch, error: text };
    }
    return { ok: false, refused: false, mismatch: false, error: [APPROVE_FAILED] };
  };
}

const dialog = part("ConfirmDialog", () => import("../item/ConfirmDialog"));

type Ask = {
  doc: DocKind;
  hash: string;
  send: () => Promise<ApproveAnswer>;
  busy: boolean;
  error: Seg[] | null;
};

/** DS4 switcher + header (shared with annotate). `head` false = switcher only (missing doc). */
export function DocHead({
  view,
  doc,
  mobile,
  head = true,
  at,
  set,
  fresh,
}: {
  view: ItemView;
  doc: DocKind;
  mobile: boolean;
  head?: boolean;
  /** Attachment on screen; Approve only when it is the doc's `current` (D6). Defaults to `current`. */
  at?: string;
  /** `useItem` set/fresh; Approve shows only when both are given. */
  set?(v: ItemView, events: EventView[]): void;
  fresh?(): Promise<ItemView | null>;
}) {
  const now = useNow();
  const base = `/items/${view.id}`;
  const ro = view.status === "done" || view.status === "abandoned" || !view.writable;
  const size = mobile ? "touch" : "sm";
  const state = docState(view, doc);
  const rec = head ? recordText(view, doc, now) : null;
  // D3: progress from recorded DAG state (removed coords already left out of `total`), never ticks.
  const dag = head && doc === "tasks" && view.dag;
  const count = dag ? `${rec ? " · " : ""}${dag.approved} of ${dag.total} done` : "";
  const current = view.docs?.[KINDS.indexOf(doc)].current;
  const { writable, system } = useLive();
  const roText = readOnlyText(view, system);
  const decision = view.standing?.decisions?.includes(doc);
  const noApproval =
    doc === "test-cases" &&
    view.docs?.[KINDS.indexOf(doc)].gate === "pending-review" &&
    !docNeeded(doc, view);
  const [ask, setAskState] = useState<Ask | null>(null);
  const [banner, setBanner] = useState<{ doc: DocKind; text: Seg[] } | null>(null);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [lost, setLost] = useState(false);
  const askRef = useRef(ask);
  // The ref moves with the setter, so a reply landing before the next render sees a close.
  const setAsk = (a: Ask | null) => {
    askRef.current = a;
    setAskState(a);
  };
  const canApprove = !!(set && fresh && current && (at ?? current) === current);
  const openAsk = () => {
    const shown = shownHash(view, doc);
    if (!shown) return;
    setLost(false);
    // DS1: the dialog chunk loads on the gesture; a failed load keeps the gesture for Retry.
    dialog.load().then(
      (m) => {
        setMod(m);
        setBanner(null);
        setAsk({
          doc,
          hash: shown.hash,
          send: approveOpening(view.id, doc, shown.hash),
          busy: false,
          error: null,
        });
      },
      () => setLost(true),
    );
  };
  // DS9: the send promise lives here, so a 200 or refusal after the dialog closed still lands.
  const sendAsk = async () => {
    const a = askRef.current;
    if (!a || a.busy || !set || !fresh) return;
    setAsk({ ...a, busy: true, error: null });
    const r = await a.send();
    const open = askRef.current?.send === a.send;
    if (r.ok) {
      const { itemView, events } = r.applied;
      if (itemView) set(itemView, events);
      else void fresh();
      announcement.set(approvedText(a.doc));
      if (open) setAsk(null);
      return;
    }
    if (r.refused) {
      let text = r.error;
      // DS5: the newer version may arrive with no doc event, so read the item now.
      // Claim the newer version only once it is applied; a failed read says so instead.
      if (r.mismatch) {
        const g = await item(view.id);
        if (g.ok) set(g.value, []);
        text = [...text, " ", g.ok ? MISMATCH : LOAD_FAILED];
      }
      // DS9: after close a refusal is a toast only; the header banner is for the open dialog.
      if (askRef.current?.send === a.send) {
        setAsk(null);
        setBanner({ doc: a.doc, text });
      } else toast("error", segsText(text));
    } else if (open) setAsk({ ...a, busy: false, error: r.error });
    else toast("error", segsText(r.error));
  };
  return (
    <div class="px-dochead">
      {roText && <Banner tone="info" title={roText} size={mobile ? "mobile" : "desktop"} />}
      {decision && <Banner tone="info" title={DECISION} size={mobile ? "mobile" : "desktop"} />}
      {noApproval && (
        <Banner tone="info" title={NO_APPROVAL} size={mobile ? "mobile" : "desktop"} />
      )}
      <nav class="px-docswitch" aria-label="Spec docs">
        {kindsOf(view).map((d) => (
          <Link
            key={d}
            href={`${base}/docs?doc=${d}`}
            class="px-docswitch__tab"
            aria-current={d === doc ? "page" : undefined}
          >
            <span class={`px-pip px-pip--${view.docs?.[KINDS.indexOf(d)].gate ?? "missing"}`}>
              {"RDCT"[KINDS.indexOf(d)]}
            </span>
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
            {(rec || count) && (
              <p class="px-dochead__record">
                {rec?.notes ? (
                  <>
                    {segsText(rec.text).slice(0, -OPEN_NOTES.length)}
                    <Link href={`${base}/attachments/${rec.notes}`}>{OPEN_NOTES}</Link>
                  </>
                ) : (
                  rec && <Segs segs={rec.text} />
                )}
                {count}
              </p>
            )}
          </div>
          {view.docs?.[KINDS.indexOf(doc)].gate === "pending-review" && !ro && current && (
            <div class="px-dochead__actions">
              <Link
                href={`${base}/attachments/${current}`}
                class={`px-btn px-btn--secondary px-btn--${size}`}
              >
                {REQUEST_CHANGES}
              </Link>
              {canApprove && (
                <Button
                  variant="primary"
                  size={size}
                  disabled={!writable}
                  title={writable ? undefined : RECONNECT}
                  onClick={openAsk}
                  onPointerEnter={dialog.prefetch}
                  onFocus={dialog.prefetch}
                >
                  {APPROVE}
                </Button>
              )}
            </div>
          )}
        </header>
      )}
      {head && banner?.doc === doc && (
        <Banner
          tone="error"
          title={<Segs segs={banner.text} />}
          size={mobile ? "mobile" : "desktop"}
          role="alert"
        />
      )}
      {lost && (
        <Banner
          tone="error"
          role="alert"
          title={OPEN_FAILED}
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={size} onClick={openAsk}>
              Retry
            </Button>
          }
        />
      )}
      {mod && ask && (
        <mod.Confirm
          title={confirmTitle(ask.doc)}
          body={<Segs segs={confirmBody(ask.doc, ask.hash)} />}
          confirm={confirmButton(ask.doc)}
          busyLabel={APPROVING}
          tone="primary"
          busy={ask.busy}
          error={ask.error}
          onConfirm={sendAsk}
          onClose={() => setAsk(null)}
        >
          <MissingNote
            list={view.missingExperts?.filter((m) => m.doc === ask.doc)}
            mobile={mobile}
          />
        </mod.Confirm>
      )}
    </div>
  );
}
