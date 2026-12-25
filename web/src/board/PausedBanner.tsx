import { Fragment } from "preact";
import type { Board } from "../api";
import { useLive } from "../live";
import { openResume, resumeState } from "../pause/lazy";
import { boardPauseBanner, restartSentence } from "../text/pause";
import { Banner } from "../ui/Banner";
import { IconButton } from "../ui/IconButton";

export function ResumeAction({ board, mobile }: { board: Board | null; mobile: boolean }) {
  const { writable } = useLive();
  return (
    <IconButton
      icon="play"
      {...resumeState(board)}
      variant="secondary"
      size={mobile ? "touch" : "sm"}
      disabled={!writable}
      onClick={openResume}
    />
  );
}

export function PausedBanner({
  board,
  now,
  mobile,
}: {
  board: Board | null;
  now: number;
  mobile: boolean;
}) {
  const pauses = board?.pauses ?? [];
  if (!pauses.length) return null;
  const banner = boardPauseBanner(pauses, now);
  return (
    <div class="px-board__paused">
      <Banner
        tone="warning"
        title={banner.title}
        size={mobile ? "mobile" : "desktop"}
        role="status"
        iconAction={<ResumeAction board={board} mobile={mobile} />}
      >
        {banner.lines.map((l, i) => (
          <Fragment key={i}>
            {l}
            <br />
          </Fragment>
        ))}
        {restartSentence(board?.restart ?? [], pauses)}
      </Banner>
    </div>
  );
}
