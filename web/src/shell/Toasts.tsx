import { live } from "../live";
import { copyStore } from "../pages/Open";
import { useStore } from "../store";
import { useMobile } from "../ui/media";
import { Toast, ToastHost } from "../ui/Toast";

export function Toasts() {
  const copy = useStore(copyStore);
  const { conn } = useStore(live.state);
  const mobile = useMobile();
  return (
    <ToastHost>
      {conn === "reconnecting" && (
        <Toast tone="info">
          {mobile ? "Reconnecting to pernixd…" : "Connection dropped. Reconnecting to pernixd…"}
        </Toast>
      )}
      {copy && <Toast tone={copy.tone}>{copy.text}</Toast>}
    </ToastHost>
  );
}
