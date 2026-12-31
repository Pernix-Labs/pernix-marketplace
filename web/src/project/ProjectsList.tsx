import { useLayoutEffect, useRef } from "preact/hooks";
import { useLive } from "../live";
import { takeSkeletonFocus } from "../pages/lazy";
import { Link } from "../router";
import { plural } from "../system/model";
import { projectHref } from "../text/labels";
import { EmptyState } from "../ui/EmptyState";
import { useMobile } from "../ui/media";
import { Skeleton } from "../ui/Skeleton";

export function ProjectsList() {
  const { board, system } = useLive();
  const mobile = useMobile();
  const h1 = useRef<HTMLHeadingElement>(null);
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus({ preventScroll: true });
  }, []);
  const entries = board?.entries ?? [];
  const rows = [...(system?.projects ?? [])].sort((a, b) => a.name.localeCompare(b.name));
  return (
    <div class="px-proj">
      <header class="px-proj__head">
        <h1 ref={h1} class="px-page__title" tabindex={-1}>
          Projects
        </h1>
      </header>
      {!board || !system ? (
        <div class="px-proj__card" aria-hidden="true">
          <Skeleton />
          <Skeleton />
          <Skeleton />
        </div>
      ) : rows.length ? (
        <section class="px-proj__card" aria-label="Projects">
          <ul class="px-proj__list">
            {rows.map((r) => (
              <li key={r.key}>
                <Link href={projectHref(r.key)}>{r.name}</Link>
                <span class="px-proj__meta">
                  {plural(entries.filter((e) => e.project === r.name).length, "item")}
                </span>
              </li>
            ))}
          </ul>
        </section>
      ) : (
        <EmptyState title="No Orca projects yet" size={mobile ? "mobile" : "page"}>
          Projects you add in Orca show here with their repos and items.
        </EmptyState>
      )}
    </div>
  );
}
