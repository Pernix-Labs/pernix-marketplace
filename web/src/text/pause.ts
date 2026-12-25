import type { AgentSeen, PauseView } from "../api";
import { age } from "../time";
import { assertNever } from "./never";

export const joinNames = (xs: string[]) =>
  xs.length > 1 ? `${xs.slice(0, -1).join(", ")} and ${xs[xs.length - 1]}` : (xs[0] ?? "");

const actor = (by: PauseView["by"]) => (by === "human" ? "you" : "the foreman");

// `age` says "now" under a minute; "now ago" would read wrong, so "just now" as in docs/text.ts.
const when = (at: number, now: number) => {
  const a = age(at, now);
  return a === "now" ? "just now" : `${a} ago`;
};

const body = (p: Pick<PauseView, "reason" | "by">, at: number, now: number) => {
  const by = `${actor(p.by)} ${when(at, now)}`;
  return p.reason ? `Reason: ${p.reason} · paused by ${by}` : `Paused by ${by}`;
};

export type Banner = { title: string; lines: string[] };

export function boardPauseBanner(pauses: PauseView[], now: number): Banner {
  const [first] = pauses;
  const title = `Agents paused in ${joinNames(pauses.map((p) => p.name))}`;
  const same = pauses.every((p) => p.reason === first?.reason && p.by === first.by);
  if (first && same)
    return { title, lines: [body(first, Math.min(...pauses.map((p) => p.at)), now)] };
  return { title, lines: pauses.map((p) => `${p.name}: ${body(p, p.at, now)}`) };
}

export function itemPauseBanner(p: PauseView, now: number): Banner {
  return {
    title: `Agents paused in ${p.name}`,
    lines: [`${body(p, p.at, now)}. The agent on this item waits until you resume.`],
  };
}

export const pausedHelper = (p: PauseView) => (p.reason ? `Paused · ${p.reason}` : "Paused");

const stoppingText = (n: number) =>
  n === 1 ? "1 agent is still stopping" : `${n} agents are still stopping`;

export const stoppingHelper = (p: PauseView, n: number) =>
  [pausedHelper(p), stoppingText(n)].join(" · ");

export const resumeBusyName = (n: number) => `Resume agents, ${stoppingText(n)}`;

export function workingText(n: number) {
  if (n === 0) return "No agents working";
  return n === 1 ? "1 agent working" : `${n} agents working`;
}

const who = (a: AgentSeen) => {
  switch (a.who) {
    case "agent":
      return a.title ? `The agent on ${a.title}` : "The agent";
    case "worker":
      return a.title ? `A worker on ${a.title}` : "A worker";
    case "foreman":
      return "The foreman";
    case "other":
      return "An agent in Orca";
    default:
      return assertNever(a.who, "An agent in Orca");
  }
};

const lower = (s: string) => s.charAt(0).toLowerCase() + s.slice(1);

/** Distinct agents: the restart view lists the foreman once per paused project it owes. */
export const agentCount = (xs: AgentSeen[]) =>
  xs.filter((a) => a.who !== "foreman").length + (xs.some((a) => a.who === "foreman") ? 1 : 0);

export function restartSentence(restart: AgentSeen[], scope: PauseView[]): string {
  const inScope = (a: AgentSeen) => scope.some((p) => p.project === a.project);
  const stopping = agentCount(restart.filter((a) => a.state === "working" && inScope(a)));
  if (stopping) {
    return stopping === 1
      ? "1 agent is still finishing its step."
      : `${stopping} agents are still finishing their step.`;
  }
  const waiting = restart.find((a) => a.state === "waiting");
  if (waiting) return `${who(waiting)} waits for an answer. A restart loses it.`;
  const unseen = restart.find((a) => a.state === "unseen");
  if (unseen) return `Pernix can't see what ${lower(who(unseen))} is doing.`;
  // Working entries left here are outside scope: the in-scope ones returned above.
  const elsewhere = agentCount(restart.filter((a) => a.state === "working"));
  if (elsewhere) {
    const rest =
      elsewhere === 1
        ? "1 agent still works in other projects."
        : `${elsewhere} agents still work in other projects.`;
    return `All agents in ${joinNames(scope.map((p) => p.name))} are waiting. ${rest}`;
  }
  return "All agents are waiting. You can restart now.";
}
