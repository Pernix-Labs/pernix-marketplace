import { useState } from "preact/hooks";
import type { Applied, ItemView, NoteView } from "../api";
import type { Result } from "../client/http";
import { action, command } from "../client/routes";
import { useLive } from "../live";
import { ruleText } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { flush } from "./deletes";
import {
  COPIED,
  COPY,
  cliLine,
  notesText,
  REQUEST_CHANGES,
  RETRY,
  SEND_FAILED,
  SENDING,
  sentText,
} from "./text";

/** DS13: hidden notes (inside their Undo window) are never counted or sent. */
export const drafts = (notes: NoteView[], hidden: readonly string[]) =>
  notes.filter((n) => n.state === "draft" && !hidden.includes(n.id)).length;

type Send = () => Promise<Result<Applied>>;
type State =
  | { s: "idle" | "busy" | "sent" }
  | { s: "refused"; text: string }
  | { s: "failed"; send: Send };

/** DS14: "<n> notes" + Request changes; flushes pending deletes first, one key per activation. */
export function RequestBar(p: {
  view: ItemView;
  at: string;
  file: string;
  drafts: number;
  mobile: boolean;
  set(v: ItemView, e?: Applied["events"]): void;
  fresh(): Promise<ItemView | null>;
}) {
  const { writable } = useLive();
  const [st, setSt] = useState<State>({ s: "idle" });
  const [copied, setCopied] = useState(false);
  const size = p.mobile ? "touch" : "sm";
  const id = p.view.id;
  const go = async (send: Send) => {
    setSt({ s: "busy" });
    await flush(id);
    const r = await send();
    if (r.ok) {
      const { itemView, events } = r.value;
      if (itemView) p.set(itemView, events);
      else void p.fresh();
      setCopied(false);
      return setSt({ s: "sent" });
    }
    const f = r.fail;
    if (f.type === "api" && f.status < 500 && f.status !== 401) {
      const d = f.error.detail;
      const text = "rule" in d ? ruleText(d.rule, {}, f.error.message) : f.error.message;
      setSt({ s: "refused", text });
    } else setSt({ s: "failed", send });
  };
  const request = () =>
    go(action((key: string) => command(id, { kind: "request-changes", target: p.at }, key)));
  const busy = st.s === "busy";
  const off = writable ? undefined : "px-reqbar-offline";
  const line = cliLine(id, p.file);
  return (
    <>
      {st.s === "sent" && (
        <div class="px-reqsent" role="status">
          <p class="px-reqsent__text">{sentText(id)}</p>
          <CodeBlock>{line}</CodeBlock>
          <Button
            size={size}
            onClick={() =>
              Promise.resolve()
                .then(() => navigator.clipboard.writeText(line))
                .then(
                  () => setCopied(true),
                  () => {},
                )
            }
          >
            {copied ? COPIED : COPY}
          </Button>
        </div>
      )}
      {st.s === "refused" && (
        <Banner tone="error" title={st.text} role="alert" size={p.mobile ? "mobile" : "desktop"} />
      )}
      {(p.drafts > 0 || busy || st.s === "failed") && (
        <div class={`px-reqbar${p.mobile ? " px-reqbar--dock" : ""}`} aria-busy={busy}>
          <span class="px-reqbar__count">{notesText(p.drafts)}</span>
          {st.s === "failed" ? (
            <p class="px-reqbar__err" role="alert">
              {SEND_FAILED}{" "}
              <Button
                size={size}
                disabled={!writable}
                aria-describedby={off}
                onClick={() => go(st.send)}
              >
                {RETRY}
              </Button>
            </p>
          ) : (
            <Button
              variant="primary"
              size={size}
              disabled={busy || !writable}
              aria-describedby={off}
              onClick={request}
            >
              {busy ? SENDING : REQUEST_CHANGES}
            </Button>
          )}
          {off && (
            <span id={off} class="px-reqbar__hint">
              {RECONNECT}
            </span>
          )}
        </div>
      )}
    </>
  );
}
