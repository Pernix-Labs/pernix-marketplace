import type { PauseRequest, Pauses, ResumeRequest } from "../api";
import { call } from "./http";

// Lazy importers only (pause dialogs): never import from an entry module.
export const pause = (body: PauseRequest, key: string) =>
  call<Pauses>("POST", "/api/pauses", { json: body, key, mutate: true });
export const resume = (body: ResumeRequest, key: string) =>
  call<Pauses>("POST", "/api/pauses/resume", { json: body, key, mutate: true });
