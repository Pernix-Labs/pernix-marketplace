import { navigate } from "../router";
import { Button } from "../ui/Button";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";

export function NotFound() {
  const mobile = useMobile();
  return (
    <div class="px-page">
      <h1 class="px-sr-only" tabindex={-1}>
        Page not found
      </h1>
      <EmptyState
        title="Page not found"
        size={mobile ? "mobile" : "page"}
        action={<Button onClick={() => navigate("/board")}>Go to board</Button>}
      >
        There is nothing at this address.
      </EmptyState>
    </div>
  );
}
