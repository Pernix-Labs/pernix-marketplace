import type { AgentMatrixView, InProgressView, SetLimit } from "../api";
import { call } from "./http";

export const agents = () => call<AgentMatrixView>("GET", "/api/agents");
export const limit = () => call<InProgressView>("GET", "/api/limit");
export const setLimit = (body: SetLimit, key: string) =>
  call<InProgressView>("PUT", "/api/limit", { json: body, key, mutate: true });
