import type { MessageKind, MessageView, NewAttachment, SubmitMessage } from "../api";
import type { Upload } from "../attach/upload";
import { call, refusal } from "../client/http";
import { newKey } from "../client/key";
import { messageDialog, openMessage } from "../form/lazy";
import { store } from "../store";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { toast } from "../ui/toasts";
import { IMAGES_EXPIRED, MESSAGES, OPEN, SEND_FAILED, SENT } from "./text";

export type Draft = {
  body: string;
  uploads: Upload[];
  error?: Seg[];
  sent?: { key: string; json: SubmitMessage };
  state: "edit" | "sending" | "failed";
};

const TEXT_MAX = 65536;
const ANSWER_MS = 30_000;

const EMPTY: Draft = { body: "", uploads: [], state: "edit" };
// Page-lifetime memory only: nothing goes to browser storage (NG3).
export const drafts = store<Record<MessageKind, Draft>>({ "new-item": EMPTY, settings: EMPTY });
export const draftOf = (kind: MessageKind) => drafts.get()[kind];

const warn = (e: Event) => e.preventDefault();

export function edit(kind: MessageKind, d: Partial<Draft>): void {
  drafts.set({ ...drafts.get(), [kind]: { ...draftOf(kind), ...d } });
  const unsent = Object.values(drafts.get()).some((x) => x.body !== "" || x.uploads.length > 0);
  (unsent ? addEventListener : removeEventListener)("beforeunload", warn);
}

const isOpen = (kind: MessageKind) => messageDialog.get()?.kind === kind;

/** Submit and Retry. A new key is made only when no `sent` exists, so a message is never sent under two keys. */
export async function send(
  kind: MessageKind,
  images: NewAttachment[],
  project?: string,
): Promise<void> {
  const d = draftOf(kind);
  if (d.state === "sending") return;
  if (!d.sent && new TextEncoder().encode(d.body).length > TEXT_MAX)
    return edit(kind, { error: ruleSegs({ "body-too-large": { limit: TEXT_MAX } }, {}, "") });
  const sent = d.sent ?? { key: newKey(), json: { kind, text: d.body, project, images } };
  edit(kind, { sent, state: "sending", error: undefined });
  const r = await call<MessageView>("POST", "/api/messages", {
    json: sent.json,
    key: sent.key,
    mutate: true,
    signal: AbortSignal.timeout(ANSWER_MS),
  });
  if (r.ok) {
    edit(kind, { ...EMPTY, sent: undefined, error: undefined });
    if (isOpen(kind)) messageDialog.set(null);
    return toast("success", SENT, undefined, { label: MESSAGES, href: "/needs-you#messages" });
  }
  const no = refusal(r.fail);
  if (no) {
    const x = no.detail;
    const expired = "bad-request" in x && x["bad-request"].field === "upload-expired";
    edit(kind, {
      sent: undefined,
      state: "edit",
      error: expired
        ? [IMAGES_EXPIRED]
        : "rule" in x
          ? ruleSegs(x.rule, {}, no.message)
          : [no.message],
      ...(expired && {
        uploads: draftOf(kind).uploads.map((u) => ({ ...u, state: "failed" as const })),
      }),
    });
  } else edit(kind, { state: "failed", error: [SEND_FAILED] });
  if (!isOpen(kind))
    toast("error", SEND_FAILED, undefined, { label: OPEN, run: () => void openMessage(kind) });
}
