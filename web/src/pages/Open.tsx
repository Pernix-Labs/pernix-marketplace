import { useEffect, useRef, useState } from "preact/hooks";
import { exchange } from "../client/routes";
import { live } from "../live";
import { navigate } from "../router";
import { store } from "../store";
import { Button } from "../ui/Button";
import { copyText } from "../ui/copy";
import { EmptyState } from "../ui/EmptyState";
import { ErrorPage } from "../ui/ErrorPage";
import { LogoMark } from "../ui/LogoMark";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";
import type { ToastTone } from "../ui/Toast";
import { expire } from "../ui/toasts";

export type Phase =
  | { kind: "opening" }
  | { kind: "dead" }
  | { kind: "unreachable"; retryAt: number };
export type OpenControl = { retryNow(): void; stop(): void };

const RETRY_MS = 5000;

export const isLocal = () =>
  typeof location !== "undefined" &&
  ["localhost", "127.0.0.1", "[::1]"].includes(location.hostname);
/** A paired device cannot use pernix open: it only makes a link for the computer running Pernix. */
export const isRemote = () => typeof location !== "undefined" && !isLocal();

export const PAIR_TITLE = "Pair this device again";
export const PairSteps = () => (
  <ol class="px-pair">
    <li>On the computer that runs Pernix, open Settings, then Network access.</li>
    <li>
      Choose "Pair a device" next to <code>{location.host}</code>.
    </li>
    <li>Scan the QR code with this device.</li>
  </ol>
);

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
    if (isRemote())
      return (
        <div class="px-page px-page--card">
          <EmptyState
            icon="link"
            title="This link no longer works"
            size={mobile ? "mobile" : "page"}
            action={<PairSteps />}
          >
            Each pairing link works once. To pair this device again:
          </EmptyState>
        </div>
      );
    return (
      <div class="px-page px-page--card">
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
      <div class="px-page px-page--error">
        <ErrorPage
          title="Can't reach pernixd"
          command="pernix daemon status"
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="primary" size={mobile ? "touch" : "md"} onClick={onRetry}>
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
    <div class="px-page px-page--opening">
      <div class="px-open">
        <LogoMark class="px-open__mark" />
        <h1 class="px-open__title">Opening your board</h1>
        <p class="px-open__body">
          Checking the one-time link from pernix open. This takes a moment.
        </p>
        <div class="px-open__progress">
          <Skeleton />
        </div>
        <p class="px-open__host">{location.host}</p>
      </div>
    </div>
  );
}
/** One copy toast for Open, AvatarMenu and SessionEnded; the shell's single ToastHost renders it (R1.9, DV4). */
export const copyStore = store<{ tone: ToastTone; text: string } | null>(null);
let copyCancel: (() => void) | undefined;

export function copyPernixOpen(): Promise<void> {
  const show = (tone: ToastTone, text: string, ms: number) => {
    copyCancel?.();
    copyStore.set({ tone, text });
    copyCancel = expire(ms, () => copyStore.set(null));
  };
  return copyText("pernix open").then((ok) =>
    ok
      ? show("success", "Copied pernix open", 4000)
      : show("error", "Couldn't copy. Run pernix open in a terminal.", 6000),
  );
}

export function Open() {
  const [phase, setPhase] = useState<Phase>({ kind: "opening" });
  const [, tick] = useState(0);
  const ctl = useRef<OpenControl | null>(null);

  useEffect(() => {
    const c = openSession(location.hash, setPhase, () => {
      navigate("/board", { replace: true });
      live.start();
    });
    ctl.current = c;
    return () => c.stop();
  }, []);

  useEffect(() => {
    if (phase.kind !== "unreachable") return;
    const t = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, [phase]);

  return <OpenView phase={phase} onRetry={() => ctl.current?.retryNow()} onCopy={copyPernixOpen} />;
}
