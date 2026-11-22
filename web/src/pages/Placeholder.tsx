import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";

export function Placeholder({ name }: { name: string }) {
  const mobile = useMobile();
  return (
    <div class="px-page">
      <h1 class="px-page__title" tabindex={-1}>
        {name}
      </h1>
      <EmptyState title={name} size={mobile ? "mobile" : "page"}>
        This page is not available yet.
      </EmptyState>
    </div>
  );
}

export const placeholder = (name: string) => () => <Placeholder name={name} />;
