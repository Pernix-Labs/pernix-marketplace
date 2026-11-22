import { live } from "../live";
import { copyPernixOpen } from "../pages/Open";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";

const TITLE = "Your session ended";
// DV1: the 401 does not say why the session ended.
const summary = (
  <>
    This browser session has ended. Your items are safe. Run <code>pernix open</code> in a terminal
    to continue.
  </>
);
const command = <CodeBlock>$ pernix open</CodeBlock>;
const Copy = () => (
  <Button
    variant="primary"
    size={useMobile() ? "touch" : "md"}
    class="px-ended__copy"
    onClick={copyPernixOpen}
  >
    Copy pernix open
  </Button>
);

export function SessionEndedOverlay() {
  return (
    <Overlay title={TITLE} summary={summary} footer={<Copy />} onClose={live.dismissSessionDialog}>
      {command}
    </Overlay>
  );
}

export function SessionEndedCard() {
  return (
    <div class="px-page px-page--card">
      <section class="px-ended" aria-labelledby="px-ended-title">
        <h1 id="px-ended-title" class="px-ended__title" tabindex={-1}>
          {TITLE}
        </h1>
        <p class="px-ended__summary">{summary}</p>
        {command}
        <Copy />
      </section>
    </div>
  );
}
