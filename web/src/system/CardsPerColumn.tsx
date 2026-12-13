import type { CardsPerColumn as View } from "../api";
import { setCardsPerColumn } from "../client/settings";
import { useLive } from "../live";
import { NumberSetting } from "./NumberSetting";

// The board carries the value and every resync renews it, so the card follows it.
export function CardsPerColumn({ mobile }: { mobile: boolean }) {
  const { board, conn } = useLive();
  return NumberSetting<View>({
    id: "px-sys-cards",
    title: "Cards per column",
    label: "Cards per column",
    helper: "1 to 99. Each board column shows this many cards, then Show n more.",
    // Absent from an older daemon: 7 (cards-per-column C4).
    current: board ? (board.cardsPerColumn ?? 7) : undefined,
    mobile,
    ctx: {},
    setLabel: "Set cards per column",
    setFailed: "Couldn't set the cards per column. Try again.",
    confirm: (n) => ({
      title: `Set cards per column to ${n}?`,
      body: `Each board column shows the first ${n === 1 ? "card" : `${n} cards`}. Open boards update now.`,
      button: "Set",
    }),
    toastText: (v) => `Cards per column set to ${v.cardsPerColumn}.`,
    write: setCardsPerColumn,
    hideReconnect: true,
    children: board === null && conn !== "starting" && (
      <p class="px-sys__hint" role="alert">
        Couldn't read the cards per column.
      </p>
    ),
  });
}
