import type { AgentMatrixView, InProgressView, SetLimit } from "../api";
import { call } from "./http";
import { newKey } from "./key";

export const agents = () => call<AgentMatrixView>("GET", "/api/agents");
export const limit = () => call<InProgressView>("GET", "/api/limit");
export const setLimit = (body: SetLimit, key: string) =>
  call<InProgressView>("PUT", "/api/limit", { json: body, key, mutate: true });

/** One idempotency key per JSON body, reused until a 200 drops it (A -> B -> A is a new command). */
export class Keys {
  private m = new Map<string, string>();
  for(cmd: unknown): string {
    const k = JSON.stringify(cmd);
    let v = this.m.get(k);
    if (v === undefined) {
      v = newKey();
      this.m.set(k, v);
    }
    return v;
  }
  done(cmd: unknown): void {
    this.m.delete(JSON.stringify(cmd));
  }
}
