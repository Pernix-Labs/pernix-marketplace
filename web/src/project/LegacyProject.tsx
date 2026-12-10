import { useEffect } from "preact/hooks";
import { useLive } from "../live";
import { PageSkeleton } from "../pages/lazy";
import { navigate, useRoute } from "../router";
import { projectKey } from "../text/labels";

/** R2.4: `/project` → `/projects`; `/project?p=v` → the project with key `v`, else the only one named `v`, else not-found. */
export function LegacyProject() {
  const { system } = useLive();
  const { url } = useRoute();
  const v = new URLSearchParams(url.split("?")[1]).get("p");
  useEffect(() => {
    if (v === null) navigate("/projects", { replace: true });
    else if (system) {
      const k = system.projects?.some((x) => x.key === v) ? v : (projectKey(v, system) ?? v);
      navigate(`/projects/${encodeURIComponent(k)}`, { replace: true });
    }
  }, [v, system]);
  return <PageSkeleton title="Projects" />;
}
