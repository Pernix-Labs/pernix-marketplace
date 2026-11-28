import { useLayoutEffect, useRef } from "preact/hooks";
import { takeSkeletonFocus } from "../pages/lazy";

export function SystemPage() {
  const h1 = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus();
  }, []);
  return (
    <div class="px-page">
      <h1 ref={h1} class="px-page__title" tabindex={-1}>
        System status
      </h1>
    </div>
  );
}
