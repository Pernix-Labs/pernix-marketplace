import { useEffect, useState } from "preact/hooks";

const MOBILE = "(max-width: 639.98px)";

const query = () => (typeof matchMedia === "function" ? matchMedia(MOBILE) : null);

export function useMobile(): boolean {
  const [mobile, setMobile] = useState(() => query()?.matches ?? false);
  useEffect(() => {
    const mq = query();
    if (!mq) return;
    const on = () => setMobile(mq.matches);
    on();
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  return mobile;
}
