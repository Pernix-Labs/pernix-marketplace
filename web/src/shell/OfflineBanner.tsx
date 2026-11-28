import { live } from "../live";
import { hhmm } from "../time";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";

/** Mounted on entering Offline, so `role="alert"` announces once per entry (R7.3, R7.7). */
export function OfflineBanner({
  lastDataAt,
  mobile,
}: {
  lastDataAt: number | null;
  mobile: boolean;
}) {
  return (
    <Banner
      tone="error"
      title="Can't reach pernixd"
      role="alert"
      size={mobile ? "mobile" : "desktop"}
      action={
        mobile ? undefined : (
          <Button size="sm" onClick={live.retryNow}>
            Retry
          </Button>
        )
      }
    >
      {lastDataAt === null
        ? "Changes are off until it reconnects."
        : `Showing data from ${hhmm(lastDataAt)}. Changes are off until it reconnects.`}
    </Banner>
  );
}
