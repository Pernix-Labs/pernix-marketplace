import { type ComponentType, h, render } from "preact";
import type { Board, SystemStatus } from "../api";
import { projectNames } from "../board/filters";
import type { Match } from "../router";
import { orcaProjects } from "../text/labels";
import { agentCount, resumeBusyName } from "../text/pause";
import { toast } from "../ui/toasts";

export const projectsText = (verb: string, n: number) =>
  `${verb} ${n} project${n === 1 ? "" : "s"}`;
export const LOST = "Can't reach pernixd. The change may have been saved.";

export function mount(View: ComponentType<{ onClose(): void }>) {
  const host = document.body.appendChild(document.createElement("div"));
  const onClose = () => {
    render(null, host);
    host.remove();
  };
  render(h(View, { onClose }), host);
}

const failed = () => toast("error", "Can't open the dialog. Try again.");

export const openPause = () => import("./PauseDialog").then((m) => m.openPauseDialog(), failed);

export const openResume = () => import("./PauseDialog").then((m) => m.openResumeDialog(), failed);

export function stopping(board: Board | null): Map<string, number> {
  const m = new Map<string, number>();
  for (const p of board?.pauses ?? []) m.set(p.project, 0);
  for (const a of board?.restart ?? [])
    if (a.state === "working" && a.project !== undefined && m.has(a.project))
      m.set(a.project, (m.get(a.project) ?? 0) + 1);
  return m;
}

/** Resume button state: busy while no paused project has fully stopped (R9.7). */
export function resumeState(board: Board | null): { busy: boolean; label: string } {
  const m = stopping(board);
  const n = [...m.values()];
  const busy = n.length > 0 && n.every((x) => x > 0);
  if (!busy) return { busy, label: "Resume agents" };
  const working = (board?.restart ?? []).filter(
    (a) => a.state === "working" && a.project !== undefined && m.has(a.project),
  );
  return { busy, label: resumeBusyName(agentCount(working)) };
}

/** Orca project names the page shows (R1.2): the board's project filter, else the projects of its repo filter, an item's or a project page's project. Empty: all projects. */
export function shownProjects(
  { route, params, url }: Match & { url: string },
  board: Board | null,
  system: SystemStatus | null,
): string[] {
  if (route.key === "board") {
    const q = new URLSearchParams(url.split("?")[1]);
    if (q.has("project")) return projectNames(q.getAll("project"), system);
    // Repo filter only: the projects of those repos; an unknown or project-less repo is dropped.
    const repos = q.getAll("repo");
    const names = (system?.repos ?? []).filter((r) => repos.includes(r.repo)).map((r) => r.project);
    return [...new Set(names.filter((p) => p !== null))];
  }
  if (params.id) {
    const p = board?.entries.find((e) => e.id === params.id)?.project;
    return p ? [p] : [];
  }
  if (route.key !== "project") return [];
  try {
    return projectNames([decodeURIComponent(params.key)], system);
  } catch {
    return [];
  }
}

/** Top bar control: Resume once every shown project is paused (R1.2), else Pause (R1.1). */
export function barControl(board: Board | null, system: SystemStatus | null, shown: string[]) {
  const paused = new Set(board?.pauses?.map((p) => p.project));
  // Pauses are keyed by the Orca project name, not the row key.
  const names = shown.length ? shown : orcaProjects(system).map((r) => r.name);
  if (names.length && names.every((n) => paused.has(n)))
    return { icon: "play" as const, ...resumeState(board), open: openResume };
  return { icon: "pause" as const, label: "Pause agents", busy: false, open: openPause };
}
