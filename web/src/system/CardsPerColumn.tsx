import { useState } from "preact/hooks";
import type { CardsPerColumn as View } from "../api";
import { cardsPerColumn, setCardsPerColumn } from "../client/settings";
import { live, useLive } from "../live";
import { NumberSetting } from "./NumberSetting";
import { Line } from "./Row";

// The board carries the value and every resync renews it, so the row follows it.
export function CardsPerColumn({ mobile }: { mobile: boolean }) {
  const { board, boardSeq, conn } = useLive();
  const [set, setSet] = useState<{ n: number; seq: number } | null>(null);
  const own = set && boardSeq <= set.seq ? set.n : undefined;
  return NumberSetting<View>({
    id: "px-set-cards",
    name: "Cards per column",
    help: 'A column shows this many cards, then "Show n more".',
    still: "Cards per column",
    // Absent from an older daemon: 7 (cards-per-column C4).
    current: board ? (own ?? board.cardsPerColumn ?? 7) : undefined,
    loading: board === null && conn === "starting",
    mobile,
    write: setCardsPerColumn,
    read: cardsPerColumn,
    of: (v) => v.cardsPerColumn,
    onSaved: (v) => setSet({ n: v.cardsPerColumn, seq: live.boardReads() }),
    children: board === null && conn !== "starting" && (
      <Line tone="error" alert>
        Can't load cards per column.
      </Line>
    ),
  });
}
