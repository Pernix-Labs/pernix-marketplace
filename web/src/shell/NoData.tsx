import { useEffect, useState } from "preact/hooks";
import { live } from "../live";
import { Button } from "../ui/Button";
import { ErrorPage } from "../ui/ErrorPage";

export function NoData({ retryAt, mobile }: { retryAt: number | null; mobile: boolean }) {
  const [, tick] = useState(0);
  useEffect(() => {
    const t = setInterval(() => tick((n) => n + 1), 1000);
    return () => clearInterval(t);
  }, []);
  const secs = retryAt === null ? 0 : Math.max(0, Math.ceil((retryAt - Date.now()) / 1000));
  return (
    <div class="px-page px-page--error">
      <ErrorPage
        title="Can't reach pernixd"
        command="pernix daemon status"
        size={mobile ? "mobile" : "desktop"}
        action={
          <Button variant="primary" size={mobile ? "touch" : "md"} onClick={live.retryNow}>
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
