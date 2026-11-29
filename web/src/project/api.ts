import type { ProjectCommand, ProjectEventView, ProjectView, ProjectWriteResult } from "../api";
import { call } from "../client/http";

export const read = (name: string) =>
  call<ProjectView>("GET", "/api/project", { query: { project: name } });

export const history = (name: string, before?: string) =>
  call<ProjectEventView[]>("GET", "/api/project/history", {
    query: { project: name, before: before ?? null },
  });

export const send = (name: string, cmd: ProjectCommand, key: string) =>
  call<ProjectWriteResult>("POST", "/api/project/commands", {
    query: { project: name },
    json: cmd,
    key,
    mutate: true,
  });
