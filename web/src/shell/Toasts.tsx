import { useRef } from "preact/hooks";
import { type Conn, live } from "../live";
import { copyStore } from "../pages/Open";
import { Link } from "../router";
import { useStore } from "../store";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Toast, ToastHost } from "../ui/Toast";
import { type ToastAction, toastStore } from "../ui/toasts";

function Action({ action, mobile }: { action: ToastAction; mobile: boolean }) {
  const size = mobile ? "touch" : "sm";
  const done = () => toastStore.set(null);
  if ("href" in action)
    return (
      <Link class={`px-btn px-btn--secondary px-btn--${size}`} href={action.href} onClick={done}>
        {action.label}
      </Link>
    );
  return (
    <Button
      size={size}
      onClick={() => {
        done();
        action.run();
      }}
    >
      {action.label}
    </Button>
  );
}

export function Toasts() {
  const copy = useStore(copyStore);
  const t = useStore(toastStore);
  const { conn } = useStore(live.state);
  const mobile = useMobile();
  // R7.7: announce a return to ready once, never the first ready.
  const was = useRef<Conn>(conn);
  const back = useRef(false);
  if (conn !== was.current) {
    back.current = conn === "ready" && was.current !== "starting" && was.current !== "no-data";
    was.current = conn;
  }
  return (
    <ToastHost>
      {conn === "reconnecting" && (
        <Toast tone="info">
          {mobile ? "Reconnecting to pernixd…" : "Connection dropped. Reconnecting to pernixd…"}
        </Toast>
      )}
      {back.current && <span class="px-sr-only">Connected to pernixd</span>}
      {copy && <Toast tone={copy.tone}>{copy.text}</Toast>}
      {t && (
        <Toast tone={t.tone} action={t.action && <Action action={t.action} mobile={mobile} />}>
          {t.text}
        </Toast>
      )}
    </ToastHost>
  );
}
