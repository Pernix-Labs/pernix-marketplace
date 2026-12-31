import type { CopyView, ExpertEverywhere, ExpertReason, ExpertSaved, ReasonView } from "../api";
import type { Fail } from "../client/http";
import { joinNames } from "../text/pause";
import { Icon } from "../ui/Icon";

export { joinNames as names };

export const EVERYWHERE = "All projects on this computer";

const REASONS: Partial<Record<ExpertReason, string>> = {
  "repo-closed": "its repo isn't open on this computer",
  "repo-opening": "its repo is still opening",
  "repo-read-only": "its data is from a newer Pernix",
  "data-unreadable": "its project data can't be read",
  "project-not-here": "it isn't on this computer",
  "no-repo": "it has no repo Pernix can use here",
  "names-unreadable": "the names of its other experts can't be read now",
  "name-taken": "another expert there has this name",
  "local-store": "Pernix could not save on this computer",
  "write-failed": "its repo could not be written",
  "computer-name-missing": "this computer has no valid Pernix name in its repo",
  "repo-list-incomplete":
    "the list of repos from Orca is incomplete, Pernix waits for the full list",
};

export const reasonText = (r: Pick<ReasonView, "code">): string =>
  REASONS[r.code] ?? "Pernix can't change it now";

const upper = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);

export function behindText(c: CopyView): string | null {
  if (c.state === "in-step") return null;
  if (c.state === "name-taken")
    return `${c.project} still has the older version: another expert has this name there.`;
  return `${c.project} gets the last change later${c.reason ? `: ${reasonText(c.reason)}` : ""}.`;
}

export function removeText(e: ExpertEverywhere, unread: string[]): string {
  const from = e.copies.map((c) => c.project);
  const kept = [...e.copies, ...e.left].filter((c) => c.textInRepo).map((c) => c.project);
  const blind = e.global ? [] : [...new Set(unread)].filter((p) => !from.includes(p));
  return [
    e.global
      ? "It goes away for all projects on this computer."
      : `It goes away from ${joinNames(from)}.`,
    kept.length > 0 && `The text saved so far stays in the repo of ${joinNames(kept)}.`,
    blind.length > 0 &&
      `Can't read the experts of ${joinNames(blind)} now. If the expert is there, it stays there.`,
    "Past chats stay on their items.",
  ]
    .filter(Boolean)
    .join(" ");
}

type Blocked = { project: string; reason: ReasonView | null };

export const cantRemoveText = (blocked: Blocked[]): string =>
  `${blocked
    .map((b) => `${b.project} can't be changed${b.reason ? `: ${reasonText(b.reason)}` : ""}.`)
    .join(" ")} You can untick single projects in Edit.`;

export function removeRefused(f: Fail): string | null {
  if (f.type !== "api" || !("expert-save" in f.error.detail)) return null;
  const { projects } = f.error.detail["expert-save"];
  return projects.length > 0 ? cantRemoveText(projects) : null;
}

export function removedText(r: ExpertSaved): string | null {
  const open = r.projects.flatMap((p) => {
    if (p.code === "failed" || p.code === "later")
      return [`${p.project} was not changed${p.reason ? `: ${reasonText(p.reason)}` : ""}.`];
    return p.reason
      ? [
          `Removed from ${p.project} on this computer. ${upper(reasonText(p.reason))}. If the expert is in git there, it comes back.`,
        ]
      : [];
  });
  if (open.length > 0) return open.join(" ");
  return r.complete ? null : "Removed only in part. Try again.";
}

// Drawn here, not in `ui/icons`: that file is in the entry.
const Computer = () => (
  <svg class="px-icon" viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
    <path
      d="M3 3.5 L13 3.5 L13 10.5 L3 10.5 Z M1.5 13 L14.5 13"
      fill="none"
      stroke="currentColor"
      stroke-width="1.5"
      stroke-linecap="round"
      stroke-linejoin="round"
    />
  </svg>
);

function Chip({ name, git, state }: { name: string; git: boolean; state: string }) {
  return (
    <li class={`px-exp__place${git ? "" : " px-exp__place--here"}`}>
      {!git && <Computer />}
      <span>
        {name} <small>{state}</small>
      </span>
    </li>
  );
}

const gitText = (c: CopyView) =>
  c.git
    ? "in git"
    : c.textInRepo
      ? "only on this computer, older text in the repo"
      : "only on this computer";

export function Places({ e }: { e: ExpertEverywhere }) {
  return (
    <ul class="px-exp__places" aria-label="Applies to">
      {e.global && <Chip name={EVERYWHERE} git={false} state="not in git" />}
      {e.copies.map((c) => (
        <Chip key={c.project} name={c.project} git={c.git} state={gitText(c)} />
      ))}
    </ul>
  );
}

export function Behind({ e }: { e: ExpertEverywhere }) {
  return (
    <>
      {e.copies.map((c) => {
        const text = behindText(c);
        return (
          text && (
            <p key={c.project} class="px-exp__behind">
              <Icon name="history" />
              <span>{text}</span>
            </p>
          )
        );
      })}
    </>
  );
}
