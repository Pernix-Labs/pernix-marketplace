import { useEffect, useState } from "preact/hooks";
import type { CardsPerColumn as View } from "../api";
import { cardsPerColumn, setCardsPerColumn } from "../client/settings";
import { NumberSetting } from "./NumberSetting";

export function CardsPerColumn({ mobile }: { mobile: boolean }) {
  const [saved, setSaved] = useState<number | undefined>(undefined);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    void cardsPerColumn().then((r) => {
      if (r.ok) setSaved(r.value.cardsPerColumn);
      else setNote("Couldn't read the cards per column.");
    });
  }, []);
  return NumberSetting<View>({
    id: "px-sys-cards",
    title: "Cards per column",
    label: "Cards per column",
    helper: "1 to 99. Each board column shows this many cards, then Show n more.",
    current: saved,
    mobile,
    ctx: {},
    setLabel: "Set cards per column",
    setFailed: "Couldn't set the cards per column. Try again.",
    confirm: (n) => ({
      title: `Set cards per column to ${n}?`,
      body: `Each board column shows the first ${n} cards. Open boards update now.`,
      button: "Set",
    }),
    toastText: (v) => `Cards per column set to ${v.cardsPerColumn}.`,
    write: setCardsPerColumn,
    valueOf: (v) => v.cardsPerColumn,
    onSaved: (v) => setSaved(v.cardsPerColumn),
    hideReconnect: true,
    children: note && (
      <p class="px-sys__hint" role="alert">
        {note}
      </p>
    ),
  });
}
