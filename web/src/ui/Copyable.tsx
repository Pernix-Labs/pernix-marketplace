import type { ComponentChildren } from "preact";
import { copyFrom } from "./copy";

export function Copyable({
  text,
  label = `Copy ${text}`,
  shown,
  area,
  children,
}: {
  text: string;
  label?: string;
  shown?: boolean;
  /** Holds a larger touch area; the button's own ::before and ::after draw its icon. */
  area?: boolean;
  children: ComponentChildren;
}) {
  return (
    <span class={shown ? "px-copyable px-copyable--shown" : "px-copyable"}>
      {children}
      <button
        type="button"
        class="px-copy"
        aria-label={label}
        onClick={(e) => {
          e.stopPropagation();
          void copyFrom(e.currentTarget, text);
        }}
      >
        {area && <i class="px-copy__area" />}
      </button>
    </span>
  );
}
