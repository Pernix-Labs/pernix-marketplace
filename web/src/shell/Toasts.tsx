import { useRef } from "preact/hooks";
import { type Conn, live } from "../live";
import { copyStore } from "../pages/Open";
import { useStore } from "../store";
import { useMobile } from "../ui/media";
import { Toast, ToastHost } from "../ui/Toast";
import { toastStore } from "../ui/toasts";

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
      {t && <Toast tone={t.tone}>{t.text}</Toast>}
    </ToastHost>
  );
}
