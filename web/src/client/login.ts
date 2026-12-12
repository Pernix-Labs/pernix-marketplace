import type { LoginBound, LoginRequest } from "../api";
import { call } from "./http";

// System route only: in routes.ts it would grow the entry chunk.
export const login = (b: LoginRequest, key: string) =>
  call<LoginBound>("POST", "/api/repos/login", { json: b, key, mutate: true });
