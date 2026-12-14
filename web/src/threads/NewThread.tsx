import { useEffect, useRef, useState } from "preact/hooks";
import { navigate } from "../router";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { Segs } from "../ui/TermLink";
import { TextField } from "../ui/TextField";
import { ComposerStub, draftKey, drafts, EMPTY, edit, settle } from "./ComposerStub";
import { type Io, queue, type Sent, send } from "./send";
import { NEW_HELPER, SEND_FAILED, TITLE_LONG, titleLong } from "./text";

export function NewThread({ io, online, mobile }: { io: Io; online: boolean; mobile: boolean }) {
  const item = io.view.id;
  const pend = useStore(queue(item)).find((p) => p.thread === "new");
  const failed = pend?.state === "failed" ? pend : undefined;
  const k = draftKey(item, "new");
  const d = useStore(drafts)[k] ?? EMPTY;
  const done = (r: Sent) => {
    if (r.thread)
      navigate(`/items/${item}/threads?thread=${r.thread}`, { replace: true, force: true });
  };
  // R15.2: one persistent polite region; a failure already there on mount is not news (F5).
  const [said, setSaid] = useState("");
  const seen = useRef(false);
  useEffect(() => {
    if (seen.current) setSaid(failed ? SEND_FAILED : "");
    seen.current = true;
  }, [failed?.key]);
  return (
    <section class="px-panel px-composer__new" aria-label="New thread">
      <h2 class="px-panel__title">New thread</h2>
      {/* R1.5: no maxLength, it counts UTF-16 units and would refuse valid titles. */}
      <TextField
        label="Title"
        helper={NEW_HELPER}
        error={
          d.titleError ? <Segs segs={d.titleError} /> : titleLong(d.title) ? TITLE_LONG : undefined
        }
        value={d.title}
        readOnly={!!pend}
        size={mobile ? "touch" : "md"}
        onInput={(e) => edit(k, { title: e.currentTarget.value, titleError: undefined })}
      />
      {/* R4.3: the card is locked while its post is pending, so Retry resends exactly it, same key (F2, F3). */}
      <ComposerStub
        io={io}
        thread="new"
        ro={!!pend}
        online={online}
        mobile={mobile}
        eager
        onSent={done}
      />
      {failed && (
        <p class="px-composer__err">
          {SEND_FAILED}{" "}
          <Button
            variant="ghost"
            size="sm"
            disabled={!online}
            onClick={() =>
              void send(item, failed, io).then((r) => {
                settle(k, r, null);
                done(r);
              })
            }
          >
            Retry
          </Button>
        </p>
      )}
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
    </section>
  );
}
