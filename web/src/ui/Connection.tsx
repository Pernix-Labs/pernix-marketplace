export type ConnectionState = "connected" | "reconnecting" | "offline";

const WORD: Record<ConnectionState, string> = {
  connected: "pernixd",
  reconnecting: "Reconnecting…",
  offline: "pernixd offline",
};

export function Connection({ state }: { state: ConnectionState }) {
  return (
    <span class={`px-conn px-conn--${state}`}>
      <span class="px-conn__dot" aria-hidden="true" />
      {WORD[state]}
    </span>
  );
}
