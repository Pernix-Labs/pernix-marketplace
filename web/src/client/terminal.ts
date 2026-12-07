import type { FocusTerminal } from "../api";
import { call } from "./http";

/** C4: ask the daemon to bring a terminal to the front; false on any failure, never throws. */
export const focusTerminal = (handle: string, key?: string): Promise<boolean> =>
  call<void>("POST", "/api/terminal/focus", {
    json: { handle } satisfies FocusTerminal,
    key,
    mutate: true,
  }).then((r) => r.ok);
