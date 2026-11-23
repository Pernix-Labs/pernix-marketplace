import type { ComponentType } from "preact";
import { useState } from "preact/hooks";
import type { PartProps } from "../item/panels";

type Composer = ComponentType<{ value: string; onInput(v: string): void; item: string }>;

// shortcut: shell for task 1 sizing; the list, stub and composer state land with the threads tasks.
export function ThreadsTab({ view }: PartProps) {
  const [draft, setDraft] = useState("");
  const [C, setC] = useState<Composer | null>(null);
  const load = () =>
    import("./Composer").then(
      (m) => setC(() => m.Composer),
      () => {},
    );
  return (
    <section class="px-panel" aria-label="Threads">
      <p>{view.threads.length}</p>
      {C ? (
        <C value={draft} onInput={setDraft} item={view.id} />
      ) : (
        <textarea
          aria-label="Message"
          value={draft}
          onFocus={(e) => !e.currentTarget.value && load()}
          onInput={(e) => setDraft(e.currentTarget.value)}
        />
      )}
    </section>
  );
}
