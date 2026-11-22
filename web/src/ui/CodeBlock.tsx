import type { ComponentChildren } from "preact";

export function CodeBlock({ children }: { children: ComponentChildren }) {
  return (
    <pre class="px-code">
      <code>{children}</code>
    </pre>
  );
}
