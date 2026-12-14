import type { ComponentChildren } from "preact";
import { copyFrom } from "./copy";

export function Copyable({ text, children }: { text: string; children: ComponentChildren }) {
  return (
    <span class="px-copyable">
      {children}
      <button
        type="button"
        class="px-copy"
        aria-label={`Copy ${text}`}
        onClick={(e) => {
          e.stopPropagation();
          void copyFrom(e.currentTarget, text);
        }}
      />
    </span>
  );
}
