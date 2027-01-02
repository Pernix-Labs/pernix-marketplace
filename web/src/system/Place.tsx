import type { ComponentChildren } from "preact";
import { useId, useRef, useState } from "preact/hooks";
import type {
  CopyView,
  Did,
  ExpertEverywhere,
  ExpertReason,
  ExpertSaved,
  ProjectChange,
  ProjectOffer,
  ProjectSaved,
  ReasonView,
} from "../api";
import type { Fail } from "../client/http";
import { joinNames } from "../text/pause";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { Icon } from "../ui/Icon";
import { IconButton } from "../ui/IconButton";
import { Popover } from "../ui/Popover";

export { joinNames as names };

export const EVERYWHERE = "All projects on this computer";

const REASONS: Partial<Record<ExpertReason, string>> = {
  "repo-closed": "Pernix can't open its repo, the System page says why",
  "repo-not-set-up": "its repo has no GitHub login in Pernix or is not a git checkout here",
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

/** A project Pernix can use here: with a GitHub login and a git checkout, also when a read fails. */
export const setUp = (p: ProjectOffer): boolean => p.reason?.code !== "repo-not-set-up";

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

export type Choice = { on: boolean; git: boolean };
export type Saved = ReadonlyMap<string, boolean>;
export type Own = ReadonlyMap<string, Choice>;

export const choiceOf = (saved: Saved, own: Own, project: string, git: boolean): Choice =>
  own.get(project) ?? { on: saved.has(project), git: saved.get(project) ?? git };

const same = (saved: Saved, project: string, c: Choice) =>
  c.on ? saved.get(project) === c.git : !saved.has(project);

export const prune = (saved: Saved, own: Own): Own =>
  new Map([...own].filter(([p, c]) => !same(saved, p, c)));

export function changes(saved: Saved, own: Own): ProjectChange[] {
  return [...prune(saved, own)].map(([project, c]): ProjectChange => {
    if (!c.on) return { op: "remove", project };
    return { op: saved.has(project) ? "git" : "add", project, git: c.git };
  });
}

export const NONE_TICKED = "Tick at least one project.";
export const HOW_TO_DELETE = "To delete the expert, use Remove in the list.";
export const OFF_BOARD = "it is no longer on the board";
export const GLOBAL_NOW = "Now: all projects on this computer, not in git";

export const goneText = (gone: string[]): string =>
  gone.length > 1
    ? `${joinNames(gone)} are no longer on the board. Untick them to save.`
    : `${gone[0]} is no longer on the board. Untick it to save.`;

type Refused = { at: "name" | "projects" | "form"; text: string };

export const conflict = (f: Fail): boolean =>
  f.type === "api" && "rule" in f.error.detail && f.error.detail.rule === "idempotency-conflict";

export function saveRefused(f: Fail, isNew: boolean, sent: ProjectChange[]): Refused | null {
  if (f.type !== "api") return null;
  if (conflict(f))
    return {
      at: "form",
      text: "Not saved. This expert was changed somewhere else. Close the form and open it again.",
    };
  if (!("expert-save" in f.error.detail)) return null;
  const { code, projects } = f.error.detail["expert-save"];
  const names = namesOf(projects);
  switch (code) {
    case "name-taken":
      return {
        at: "name",
        text: `${names} already ${projects.length > 1 ? "have" : "has"} an expert with this name.`,
      };
    case "not-writable":
      return {
        at: "projects",
        text: `Not saved: ${projects
          .map(
            (p) =>
              `${p.project} can't be changed now${p.reason ? `, ${reasonText(p.reason)}` : ""}.`,
          )
          .join(" ")}`,
      };
    case "no-project":
      return { at: "projects", text: isNew ? NONE_TICKED : `${NONE_TICKED} ${HOW_TO_DELETE}` };
    case "not-in-project":
      return {
        at: "projects",
        text: `Not saved: the expert is no longer in ${names}. Close the form and open it again.`,
      };
    case "nothing-saved":
      return { at: "form", text: ["Not saved.", ...byReason(projects, sent)].join(" ") };
    default:
      return null;
  }
}

function byReason(projects: Blocked[], sent: ProjectChange[]): string[] {
  const removed = (p: Blocked) => sent.some((c) => c.op === "remove" && c.project === p.project);
  // The engine gives `place-first` to every row but the ones that leave git or the project.
  const first = projects.filter((p) => p.reason?.code !== "place-first");
  const waiting = projects.filter((p) => p.reason?.code === "place-first");
  const until = waits(
    first.filter((p) => !removed(p)),
    first.filter(removed),
  );
  const by = new Map<string, string[]>();
  for (const p of until ? first : projects) {
    const why = p.reason ? reasonText(p.reason) : reasonText({ code: "write-failed" });
    by.set(why, [...(by.get(why) ?? []), p.project]);
  }
  const lines = [...by].map(([why, ps]) => `${joinNames(ps)}: ${why}.`);
  if (until && waiting.length > 0)
    lines.push(`${namesOf(waiting)} ${waiting.length > 1 ? "wait" : "waits"} ${until}.`);
  return lines;
}

const namesOf = (ps: { project: string }[]) => joinNames(ps.map((p) => p.project));

function waits(off: { project: string }[], removed: { project: string }[]): string {
  return [
    off.length > 0 && `until git is off in ${namesOf(off)}`,
    removed.length > 0 && `until the expert is removed from ${namesOf(removed)}`,
  ]
    .filter(Boolean)
    .join(" and ");
}

const notDone = (r: ExpertSaved, p: ProjectSaved, plain: string): string => {
  // `done` with a reason: not in every repo of the project yet, so the others still wait for it.
  const open = (did: Did) =>
    r.projects.filter((x) => x.did === did && (x.code !== "done" || x.reason));
  const until = waits(open("git-off"), open("removed"));
  if (p.reason?.code === "place-first" && until) return `${p.project} waits ${until}.`;
  return `${p.project} ${plain}${p.reason ? `: ${reasonText(p.reason)}` : ""}.`;
};

export function savedText(
  r: ExpertSaved,
  at: string[],
): { tone: "success" | "info"; partial: boolean; text: string } {
  const later = r.projects.filter((p) => p.code === "later");
  const failed = r.projects.filter((p) => p.code === "failed");
  const partial = failed.length > 0 || r.editSaved === false;
  const rest = [
    ...failed.map((p) => notDone(r, p, "was not changed")),
    ...later.map((p) => notDone(r, p, "gets the change later")),
  ];
  if (partial)
    return {
      tone: "info",
      partial,
      text: [
        "Saved only in part.",
        ...(r.editSaved === false ? ["The edit was not saved."] : []),
        ...rest,
      ].join(" "),
    };
  if (!r.complete)
    return { tone: "info", partial, text: ["Saved, but not everywhere.", ...rest].join(" ") };
  return { tone: "success", partial, text: at.length ? `Saved for ${joinNames(at)}.` : "Saved." };
}

function Info({
  label,
  mobile,
  children,
}: {
  label: string;
  mobile: boolean;
  children: ComponentChildren;
}) {
  const ref = useRef<HTMLButtonElement>(null);
  const [top, setTop] = useState<number | null>(null);
  const toggle = () => {
    const b = ref.current;
    const field = b?.closest(".px-exp-at");
    if (!b || !field || top !== null) return setTop(null);
    setTop(b.getBoundingClientRect().bottom - field.getBoundingClientRect().top + 4);
  };
  return (
    <>
      <IconButton
        ref={ref}
        icon="info"
        label={label}
        size={mobile ? "touch" : "sm"}
        class="px-exp-at__i"
        aria-expanded={top !== null}
        onClick={toggle}
      />
      {top !== null && (
        <div class="px-exp-at__pop" style={{ top: `${top}px` }}>
          <Popover label={label} opener={ref} onClose={() => setTop(null)}>
            <p>{children}</p>
          </Popover>
        </div>
      )}
    </>
  );
}

export type PlaceRow = Choice & { project: string; why: string | null; locked: boolean };

export function Projects({
  rows,
  global,
  error,
  mobile,
  writable,
  onSet,
  onAll,
}: {
  rows: PlaceRow[];
  global: boolean;
  error: string | null;
  mobile: boolean;
  writable: boolean;
  onSet(project: string, c: Choice): void;
  onAll(): void;
}) {
  const id = useId();
  const allOn = rows.every((r) => r.on || r.why !== null);
  return (
    // biome-ignore lint/a11y/useSemanticElements: a fieldset brings its own frame and legend.
    <div
      class="px-exp-at"
      role="group"
      aria-labelledby={id}
      aria-describedby={error ? `${id}-e` : undefined}
    >
      <div class="px-exp-at__head">
        <span class="px-exp-at__label" id={id}>
          Applies to
        </span>
        <Info label="About Commit to git" mobile={mobile}>
          <strong>Commit to git.</strong> On: the expert is saved in the project's repo. Off: it
          stays on this computer, only its chats on items go to the repo.
        </Info>
        <Button
          variant="ghost"
          size={mobile ? "touch" : "sm"}
          disabled={!writable}
          // Not `disabled`: the button would lose the focus when its own press ticks the last row.
          aria-disabled={allOn || undefined}
          onClick={allOn ? undefined : onAll}
        >
          Select all
        </Button>
      </div>
      {global && (
        <p class="px-exp-at__now">
          <Computer />
          <span>{GLOBAL_NOW}</span>
        </p>
      )}
      {error && (
        <p class="px-exp-at__error" id={`${id}-e`} role="alert">
          {error}
        </p>
      )}
      <ul class="px-exp-at__rows">
        {rows.map((r) => {
          const off = !writable || r.locked;
          const why = r.why && <span class="px-sr-only">, can't be changed now: {r.why}</span>;
          return (
            <li key={r.project} class="px-exp-at__row">
              <Checkbox
                label={
                  <span class="px-exp-at__name">
                    {r.project}
                    {why}
                  </span>
                }
                checked={r.on}
                disabled={off}
                onChange={(on) => onSet(r.project, { on, git: r.git })}
              />
              {r.on && (
                <Checkbox
                  label={
                    <span>
                      Commit to git<span class="px-sr-only"> for {r.project}</span>
                      {why}
                    </span>
                  }
                  checked={r.git}
                  disabled={off}
                  onChange={(git) => onSet(r.project, { on: true, git })}
                />
              )}
              {r.why && (
                <Info label={`Why ${r.project} can't be changed`} mobile={mobile}>
                  Can't be changed now: {r.why}.
                </Info>
              )}
            </li>
          );
        })}
      </ul>
    </div>
  );
}
