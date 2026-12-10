import { useEffect } from "preact/hooks";
import { useLive } from "../live";
import { PageSkeleton } from "../pages/lazy";
import { navigate, useRoute } from "../router";
import { projectHref, projectKey } from "../text/labels";
import { TABS } from "./text";

/** R2.4: `/project` → `/projects`; `/project?p=v` → the project with key `v`, else the only one named `v`, else not-found; a known `?t=` tab is kept. */
export function LegacyProject() {
  const { system } = useLive();
  const { url } = useRoute();
  const q = new URLSearchParams(url.split("?")[1]);
  const v = q.get("p");
  const t = q.get("t");
  useEffect(() => {
    if (v === null) navigate("/projects", { replace: true });
    else if (system) {
      const k = system.projects?.some((x) => x.key === v) ? v : (projectKey(v, system) ?? v);
      const tab = TABS.some(([x]) => x === t) ? `?t=${t}` : "";
      navigate(projectHref(k) + tab, { replace: true });
    }
  }, [v, t, system]);
  return <PageSkeleton title="Projects" />;
}
