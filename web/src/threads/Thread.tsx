import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { ItemView, ThreadView } from "../api";
import { newKey } from "../client/key";
import { command } from "../client/routes";
import { useStore } from "../store";
import { actorText } from "../text/history";
import { ruleText } from "../text/rules";
import { age } from "../time";
import { Button } from "../ui/Button";
import { toast } from "../ui/toasts";
import { Who } from "../ui/Who";
import { ComposerStub, settleReply } from "./ComposerStub";
import { titleOf, turnOf } from "./model";
import { Post } from "./Post";
import { type Io, type Pending, queue, send, shownPending } from "./send";
import { ThreadName } from "./ThreadName";
import {
  newPostText,
  postsText,
  RECONNECT,
  REOPEN_FAILED,
  RESOLVE_FAILED,
  SEND_FAILED,
  turnText,
} from "./text";
import { useMarkRead } from "./unread";

export async function toggle(t: ThreadView, io: Io): Promise<void> {
  const view = io.view;
  const resolved = typeof t.state === "object";
  const r = await command(
    view.id,
    resolved
      ? { kind: "reopen-thread", thread: t.id }
      : { kind: "resolve-thread", thread: t.id, note: null },
    newKey(),
  );
  if (r.ok) {
    if (r.value.itemView) io.set(r.value.itemView, r.value.events);
    else void io.fresh();
    return;
  }
  const f = r.fail;
  // 401 runs the shell's session-ended flow.
  if (f.type === "api" && f.status === 401) return;
  toast(
    "error",
    f.type === "api" && "rule" in f.error.detail
      ? ruleText(f.error.detail.rule, { item: view }, f.error.message)
      : resolved
        ? REOPEN_FAILED
        : RESOLVE_FAILED,
  );
}

function Sending() {
  useLayoutEffect(() => {
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:post-sending"), 0));
  }, []);
  return <>Sending</>;
}

export function Thread({
  t,
  io,
  ro,
  online,
  now,
  mobile,
}: {
  t: ThreadView;
  io: Io;
  ro: boolean;
  online: boolean;
  now: number;
  mobile: boolean;
}) {
  const view: ItemView = io.view;
  const held = useMarkRead(view.id, t, online);
  const [busy, setBusy] = useState(false);
  const [said, setSaid] = useState("");
  const all = useStore(queue(view.id));
  const pending = shownPending(
    t,
    all.filter((p) => p.thread === t.id),
  );
  // R15.2: one persistent polite region says Sending/Failed; a per-row status mounted with its text is often skipped (F8).
  const states = useRef<Map<string, Pending["state"]> | null>(null);
  const sig = pending.map((p) => p.key + p.state).join();
  useEffect(() => {
    const was = states.current;
    states.current = new Map(pending.map((p) => [p.key, p.state]));
    // Rows already there when the thread opens are not news.
    if (!was) return;
    const moved = pending.filter((p) => was.get(p.key) !== p.state).at(-1);
    if (moved) setSaid(moved.state === "sending" ? "Sending" : SEND_FAILED);
    else if (was.size > states.current.size) setSaid("");
  }, [sig]);
  const seen = useRef<Set<string> | null>(null);
  useEffect(() => {
    const prev = seen.current;
    seen.current = new Set(t.posts.map((p) => p.id));
    // Your own post is not news to you.
    const last = prev && t.posts.filter((p) => !prev.has(p.id) && p.author !== "human").at(-1);
    if (last) setSaid(newPostText(last.author));
  }, [t]);

  const resolved = typeof t.state === "object" ? t.state.resolved : null;
  const turn = turnOf(t, view.flags);
  const act = async () => {
    setBusy(true);
    await toggle(t, io);
    setBusy(false);
  };
  const hint = online ? undefined : `px-thread-hint-${t.id}`;
  return (
    <section class="px-panel px-thread" aria-label={titleOf(t)}>
      <header class="px-thread__head">
        <h2 class="px-panel__title">
          <ThreadName t={t} />
        </h2>
        <span class="px-panel__meta">
          {postsText(t.posts.length)}
          {turn && ` · ${turnText(turn)}`}
        </span>
        {resolved && (
          <span class="px-thread__resolved">
            Resolved by <Who a={resolved.by} text={actorText} /> · {age(resolved.at, now)}
          </span>
        )}
        {!ro && (
          <span class="px-thread__actions">
            <Button
              variant="secondary"
              size={mobile ? "touch" : "sm"}
              disabled={busy || !online}
              aria-busy={busy}
              aria-describedby={hint}
              onClick={act}
            >
              {resolved ? "Reopen" : "Resolve"}
            </Button>
            {hint && (
              <span id={hint} class="px-thread__hint">
                {RECONNECT}
              </span>
            )}
          </span>
        )}
      </header>
      <ol class="px-thread__posts">
        {t.posts.map((p) => (
          <li key={p.id}>
            <Post
              p={p}
              item={view.id}
              attachments={view.attachments}
              now={now}
              mobile={mobile}
              unread={held.has(p.id)}
            />
          </li>
        ))}
        {pending.map((p) => (
          <li key={p.key}>
            <article class="px-post px-post--human px-post--pending" aria-label="You, now">
              <p class="px-post__body">{p.body}</p>
              <p class="px-post__state">
                {p.state === "sending" ? (
                  <Sending />
                ) : (
                  <>
                    {SEND_FAILED}{" "}
                    {/* Only Failed retries: send.ts has no in-flight guard per key. */}
                    <Button
                      variant="ghost"
                      size="sm"
                      disabled={!online}
                      aria-describedby={hint}
                      onClick={() =>
                        void send(view.id, p, io).then((r) => settleReply(view.id, p, r))
                      }
                    >
                      Retry
                    </Button>
                  </>
                )}
              </p>
            </article>
          </li>
        ))}
      </ol>
      {/* An unsent reply stays in `drafts` while the thread is resolved, so Reopen shows it again. */}
      {!resolved && <ComposerStub io={io} thread={t.id} ro={ro} online={online} mobile={mobile} />}
      <div class="px-sr-only" role="status" aria-live="polite">
        {said}
      </div>
    </section>
  );
}
