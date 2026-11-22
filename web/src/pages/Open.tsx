import { useEffect, useRef, useState } from "preact/hooks";
import { exchange } from "../client/routes";
import { live } from "../live";
import { navigate } from "../router";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { ErrorPage } from "../ui/ErrorPage";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import { Toast, ToastHost, type ToastTone } from "../ui/Toast";

export type Phase =
  | { kind: "opening" }
  | { kind: "dead" }
  | { kind: "unreachable"; retryAt: number };
export type OpenControl = { retryNow(): void; stop(): void };

const RETRY_MS = 5000;

/** Scrubs the fragment, then exchanges the token; the token lives only in this closure (R3.1, R3.6). */
export function openSession(hash: string, on: (p: Phase) => void, done: () => void): OpenControl {
  history.replaceState(null, "", "/open");
  const token = /^#t=(.+)$/.exec(hash)?.[1];
  if (!token) {
    on({ kind: "dead" });
    return { retryNow() {}, stop() {} };
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  let busy = false;
  let stopped = false;
  const attempt = async () => {
    clearTimeout(timer);
    busy = true;
    const r = await exchange({ token });
    busy = false;
    if (stopped) return;
    if (r.ok) return done();
    const f = r.fail;
    const down = f.type === "network" || (f.type !== "offline" && f.status >= 500);
    if (!down) return on({ kind: "dead" });
    timer = setTimeout(attempt, RETRY_MS);
    on({ kind: "unreachable", retryAt: Date.now() + RETRY_MS });
  };
  attempt();
  return {
    retryNow() {
      if (!busy && !stopped) attempt();
    },
    stop() {
      stopped = true;
      clearTimeout(timer);
    },
  };
}

export function OpenView({
  phase,
  onRetry,
  onCopy,
}: {
  phase: Phase;
  onRetry: () => void;
  onCopy: () => void;
}) {
  const mobile = useMobile();
  if (phase.kind === "dead") {
    return (
      <div class="px-page">
        <EmptyState
          icon="link"
          title="This link no longer works"
          size={mobile ? "mobile" : "page"}
          action={<Button onClick={onCopy}>Copy pernix open</Button>}
        >
          Each link from pernix open works once, within 60 seconds. Run it again in a terminal on
          this Mac to get a new one.
        </EmptyState>
      </div>
    );
  }
  if (phase.kind === "unreachable") {
    const secs = Math.max(0, Math.ceil((phase.retryAt - Date.now()) / 1000));
    return (
      <div class="px-page">
        <ErrorPage
          title="Can't reach pernixd"
          command="pernix daemon status"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="primary" onClick={onRetry}>
              Retry now
            </Button>
          }
          footnote={`Retrying in ${secs} s`}
        >
          The Pernix daemon is not answering on this machine. It starts at login; check it from a
          terminal.
        </ErrorPage>
      </div>
    );
  }
  return (
    <div class="px-page">
      <div class="px-open">
        <span class="px-open__mark" aria-hidden="true">
          P
        </span>
        <h1 class="px-open__title">Opening your board</h1>
        <p class="px-open__body">
          Checking the one-time link from pernix open. This takes a moment.
        </p>
        <Skeleton />
        <p class="px-open__host">{location.host}</p>
      </div>
    </div>
  );
}

type Note = { tone: ToastTone; text: string };

export function Open() {
  const [phase, setPhase] = useState<Phase>({ kind: "opening" });
  const [note, setNote] = useState<Note | null>(null);
  const [, tick] = useState(0);
  const ctl = useRef<OpenControl | null>(null);
  const noteTimer = useRef<ReturnType<typeof setTimeout>>(undefined);

  useEffect(() => {
    const c = openSession(location.hash, setPhase, () => {
      navigate("/board", { replace: true });
      live.start();
    });
    ctl.current = c;
    return () => {
      c.stop();
      clearTimeout(noteTimer.current);
    };
  }, []);

  useEffect(() => {
    if (phase.kind !== "unreachable") return;
    const t = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, [phase]);

  const show = (tone: ToastTone, text: string, ms: number) => {
    clearTimeout(noteTimer.current);
    setNote({ tone, text });
    noteTimer.current = setTimeout(() => setNote(null), ms);
  };
  const copy = () =>
    Promise.resolve()
      .then(() => navigator.clipboard.writeText("pernix open"))
      .then(
        () => show("success", "Copied pernix open", 4000),
        () => show("error", "Couldn't copy. Run pernix open in a terminal.", 6000),
      );

  return (
    <>
      <OpenView phase={phase} onRetry={() => ctl.current?.retryNow()} onCopy={copy} />
      <ToastHost>{note && <Toast tone={note.tone}>{note.text}</Toast>}</ToastHost>
    </>
  );
}
