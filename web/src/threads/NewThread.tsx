import { navigate } from "../router";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { ComposerStub, draftKey, draftOf, settle } from "./ComposerStub";
import { type Io, type Pending, patch, queue, type Sent, send } from "./send";
import { NEW_HELPER, SEND_FAILED } from "./text";

export function NewThread({ io, online, mobile }: { io: Io; online: boolean; mobile: boolean }) {
  const item = io.view.id;
  const failed = useStore(queue(item)).find((p) => p.thread === "new" && p.state === "failed");
  const k = draftKey(item, "new");
  /** F3: Retry sends the card as it is now; edited text is a new action, so it gets a new key. */
  const retry = (f: Pending) => {
    const d = draftOf(k);
    let p = f;
    if (d.body !== f.body || d.needsReply !== f.needsReply) {
      patch(item, f.key, null);
      p = {
        ...f,
        key: crypto.randomUUID(),
        body: d.body,
        needsReply: d.needsReply,
        at: Date.now(),
      };
    }
    void send(item, p, io).then((r) => {
      settle(k, r, null);
      done(r);
    });
  };
  const done = (r: Sent) => {
    if (r.thread)
      navigate(`/items/${item}/threads?thread=${r.thread}`, { replace: true, force: true });
  };
  return (
    <section class="px-panel px-composer__new" aria-label="New thread">
      <h2 class="px-panel__title">New thread</h2>
      <p class="px-field__helper">{NEW_HELPER}</p>
      <ComposerStub
        io={io}
        thread="new"
        ro={false}
        online={online}
        mobile={mobile}
        eager
        onSent={done}
      />
      {failed && (
        <p class="px-composer__err" role="status">
          {SEND_FAILED}{" "}
          <Button
            variant="ghost"
            size="sm"
            disabled={!online || !draftOf(k).body.trim()}
            onClick={() => retry(failed)}
          >
            Retry
          </Button>
        </p>
      )}
    </section>
  );
}
