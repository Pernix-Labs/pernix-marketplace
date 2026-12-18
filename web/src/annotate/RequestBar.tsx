import { useState } from "preact/hooks";
import type { Applied, ItemView, NoteView } from "../api";
import type { Result } from "../client/http";
import { action, command } from "../client/routes";
import { useLive } from "../live";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { Copyable } from "../ui/Copyable";
import { copyWithTip } from "../ui/copy";
import { Icon } from "../ui/Icon";
import { Segs } from "../ui/TermLink";
import { flush } from "./deletes";
import { COPY, cliLine, RETRY, requestText, SEND_FAILED, SENDING, showNotes } from "./text";

/** DS13: hidden notes (inside their Undo window) are never counted or sent. */
export const drafts = (notes: NoteView[], hidden: readonly string[]) =>
  notes.filter((n) => n.state === "draft" && !hidden.includes(n.id)).length;

type Send = () => Promise<Result<Applied>>;
type State =
  | { s: "idle" | "busy" | "sent" }
  | { s: "refused"; text: Seg[] }
  | { s: "failed"; send: Send };

export type Request = ReturnType<typeof useRequest>;

/** DS14: drafts on `at` (null: the description) or one `note`; deletes flush first, one key per activation. */
export function useRequest(
  view: ItemView,
  at: string | null,
  set: (v: ItemView, e?: Applied["events"]) => void,
  fresh: () => Promise<ItemView | null>,
) {
  const [st, setSt] = useState<State>({ s: "idle" });
  const id = view.id;
  const go = async (send: Send) => {
    setSt({ s: "busy" });
    await flush(id);
    const r = await send();
    if (r.ok) {
      const { itemView, events } = r.value;
      if (itemView) set(itemView, events);
      else void fresh();
      return setSt({ s: "sent" });
    }
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      const text = "rule" in d ? ruleSegs(d.rule, {}, f.error.message) : [f.error.message];
      setSt({ s: "refused", text });
    } else setSt({ s: "failed", send });
  };
  return {
    st,
    busy: st.s === "busy",
    send: (note?: string) =>
      go(
        action((key: string) =>
          command(
            id,
            { kind: "request-changes", ...(at ? { target: at } : {}), ...(note ? { note } : {}) },
            key,
          ),
        ),
      ),
    retry: () => st.s === "failed" && go(st.send),
  };
}

export function RequestControls(p: {
  req: Request;
  drafts: number;
  shown: boolean;
  onShown(on: boolean): void;
  mobile: boolean;
  dock?: boolean;
}) {
  const { writable } = useLive();
  const { st, busy } = p.req;
  const size = p.mobile ? "touch" : "sm";
  const off = writable ? undefined : "px-reqbar-offline";
  if (!(p.drafts > 0 || busy || st.s === "failed")) return null;
  return (
    <div class={`px-reqbar${p.dock ? " px-reqbar--dock" : ""}`} aria-busy={busy}>
      <button
        type="button"
        class={`px-btn px-btn--secondary px-btn--${size} px-notetoggle`}
        aria-pressed={p.shown}
        aria-label={showNotes(p.drafts)}
        title={showNotes(p.drafts)}
        onClick={() => p.onShown(!p.shown)}
      >
        <Icon name="thread" />
        {p.drafts}
      </button>
      {st.s === "failed" ? (
        <p class="px-reqbar__err" role="alert">
          {SEND_FAILED}{" "}
          <Button size={size} disabled={!writable} aria-describedby={off} onClick={p.req.retry}>
            {RETRY}
          </Button>
        </p>
      ) : (
        <Button
          variant="primary"
          size={size}
          disabled={busy || !writable}
          aria-describedby={off}
          onClick={() => p.req.send()}
        >
          {busy ? SENDING : requestText(p.drafts)}
        </Button>
      )}
      {off && (
        <span id={off} class="px-reqbar__hint">
          {RECONNECT}
        </span>
      )}
    </div>
  );
}

export function RequestStatus(p: {
  req: Request;
  id: string;
  file: string | null;
  mobile: boolean;
}) {
  const { st } = p.req;
  const line = cliLine(p.id, p.file);
  if (st.s === "sent")
    return (
      <div class="px-reqsent" role="status">
        <p class="px-reqsent__text">
          Changes requested. Agents watching <Copyable text={p.id}>{p.id}</Copyable> were notified.
        </p>
        <CodeBlock>{line}</CodeBlock>
        <Button
          size={p.mobile ? "touch" : "sm"}
          onClick={(e) => copyWithTip(e.currentTarget, line)}
        >
          {COPY}
        </Button>
      </div>
    );
  if (st.s === "refused")
    return (
      <Banner
        tone="error"
        title={<Segs segs={st.text} />}
        role="alert"
        size={p.mobile ? "mobile" : "desktop"}
      />
    );
  return null;
}
