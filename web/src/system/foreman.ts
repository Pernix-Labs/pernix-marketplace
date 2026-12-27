import type { AgentEntryView } from "../api";
import { agentLabel } from "../text/labels";

export const FOREMAN_HASH = "#start-a-foreman";
export const PLUGIN_URL = "https://github.com/Pernix-Labs/pernix-marketplace#install";
export const CODEX_WHY = "Can't be a foreman: it gets no wake messages.";
export const READ_FAILED = "Can't load the agent list";
export const NONE_CAN = "No agent here can be a foreman";
export const INSTALL_HINT = "Install Claude, OpenCode or Antigravity, then open this page again.";
export const ORCA_DOWN = "Orca is not answering";
export const ORCA_DOWN_HINT = "Open Orca to see which agents are installed.";
export const STALE_HINT = "Orca is not answering. Showing the agent list from the last Orca read.";
export const typeOn = (host: string | null) =>
  `Type this on ${host ?? "the computer running Pernix"}, not on this device:`;

const COMMANDS = new Map<string, { cmd: string; note?: string }>([
  ["claude", { cmd: "claude --agent pernix:pernix-foreman" }],
  ["opencode", { cmd: "opencode", note: "Then type /agents and pick pernix-foreman." }],
  ["agy", { cmd: "agy --agent pernix-foreman" }],
  // Orca reports the agent as `antigravity`; the executable is `agy`.
  ["antigravity", { cmd: "agy --agent pernix-foreman" }],
]);

export const commandOf = (agent: string | null) => (agent ? COMMANDS.get(agent) : undefined);

export type Option = {
  value: string;
  label: string;
  avatar?: string;
  disabled?: boolean;
  helper?: string;
};

export function options(agents: AgentEntryView[]): Option[] {
  const ok = agents
    .filter((a) => COMMANDS.has(a.name))
    .map((a) => ({ value: a.name, label: agentLabel(a.name), avatar: a.name }));
  const codex = agents
    .filter((a) => a.name === "codex")
    .map((a) => ({
      value: a.name,
      label: agentLabel(a.name),
      avatar: a.name,
      disabled: true,
      helper: CODEX_WHY,
    }));
  return [...ok, ...codex];
}

export function chosen(agents: AgentEntryView[], kept: string | null): string | null {
  const ok = agents.filter((a) => COMMANDS.has(a.name));
  if (kept && ok.some((a) => a.name === kept)) return kept;
  return (ok.find((a) => a.isDefault) ?? ok[0])?.name ?? null;
}

const USER_INPUT = ["wheel", "touchstart", "keydown", "pointerdown"] as const;

export function follow(card: HTMLElement, root: HTMLElement): () => void {
  const place = () => scrollY + card.getBoundingClientRect().top;
  let y = 0;
  let at = 0;
  const scroll = () => {
    card.scrollIntoView({ block: "start" });
    y = scrollY;
    at = place();
  };
  card.focus();
  scroll();
  const ro = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(scroll);
  ro?.observe(root);
  // The person scrolled, also by a scrollbar drag that fires no input event: the position changed and the card kept its place in the page. Scroll anchoring and a page that got shorter change both.
  const away = () => {
    if (scrollY !== y && Math.abs(place() - at) < 1) stop();
  };
  const stop = () => {
    ro?.disconnect();
    for (const t of USER_INPUT) removeEventListener(t, stop);
    removeEventListener("scroll", away);
  };
  addEventListener("scroll", away, { passive: true });
  // Not passive: the browser then holds a wheel or touch scroll until stop has run, so a resize between the scroll and its event cannot pull the page back.
  for (const t of USER_INPUT) addEventListener(t, stop, { passive: false });
  return stop;
}
