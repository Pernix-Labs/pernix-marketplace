import type { ComponentChildren } from "preact";
import { copyFrom } from "./copy";

export function Copyable({
  text,
  label = `Copy ${text}`,
  shown,
  children,
}: {
  text: string;
  label?: string;
  shown?: boolean;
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
      />
    </span>
  );
}
