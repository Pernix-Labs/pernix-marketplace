import type { ComponentType } from "preact";
import { BoardPage } from "./board/BoardPage";
import { FormRoute } from "./form/lazy";
import { ItemRoute } from "./item/lazy";
import { lazyPage } from "./pages/lazy";
import { NotFound } from "./pages/NotFound";
import { Open } from "./pages/Open";

export type Params = Record<string, string>;
export type RouteKey =
  | "root"
  | "open"
  | "board"
  | "needs-you"
  | "projects"
  | "project"
  | "project-legacy"
  | "system"
  | "settings"
  | "item-new"
  | "item"
  | "item-tab"
  | "item-edit"
  | "annotate"
  | "not-found";
export type Nav = "board" | "needs-you" | "projects" | "system" | "settings";
export type Route = {
  key: RouteKey;
  path: string;
  title: (p: Params) => string;
  /** "origin": the nav of the entry this one was pushed from (C2). */
  nav: Nav | "origin" | null;
  header: "root" | "detail" | "form" | "none";
  page: ComponentType<{ params: Params }>;
  /** Page renders its own loading state while `starting` (DS11). */
  loads?: boolean;
};

/** Every `:name` segment must pass its check, else the path is not found (R2.3). */
export const PARAM: Record<string, RegExp> = {
  id: /^it_[0-9a-f]{10}$/,
  at: /^at_[0-9a-f]{10}$/,
  tab: /^(docs|threads|reports|history|assignments)$/,
  // One decoded byte per char or %XX; the daemon caps an Orca project id at 256 bytes.
  key: /^(?:[A-Za-z0-9._~-]|%[0-9A-Fa-f]{2}){1,256}$/,
};

const named = (name: string) => () => `${name} · Pernix`;
const byId = (p: Params) => `${p.id} · Pernix`;
const none = () => null;
const needs = lazyPage(
  () => import("./needs/NeedsPage"),
  (m) => m.NeedsPage,
  { skeleton: "Needs you" },
);
// One chunk for `/projects`, `/projects/:key` and `/project`; ProjectRoute picks the page by route key.
const project = lazyPage(
  () => import("./project/ProjectPage"),
  (m) => m.ProjectRoute,
  { skeleton: "Project" },
);
const system = lazyPage(
  () => import("./system/SystemPage"),
  (m) => m.SystemPage,
  { skeleton: "System" },
);
// Settings shares the System chunk: no new preload path on the entry.
const settings = lazyPage(
  () => import("./system/SystemPage"),
  (m) => m.SettingsPage,
  { skeleton: "Settings" },
);

export const PREFETCH: Record<Nav, () => void> = {
  board: () => {},
  "needs-you": needs.prefetch,
  projects: project.prefetch,
  system: system.prefetch,
  settings: settings.prefetch,
};

/** Order is match precedence. */
export const routes: Route[] = [
  { key: "root", path: "/", title: named("Board"), nav: null, header: "none", page: none },
  { key: "open", path: "/open", title: named("Open"), nav: null, header: "none", page: Open },
  {
    key: "board",
    path: "/board",
    title: named("Board"),
    nav: "board",
    header: "root",
    page: BoardPage,
    loads: true,
  },
  {
    key: "needs-you",
    path: "/needs-you",
    title: named("Needs you"),
    nav: "needs-you",
    header: "root",
    page: needs.Route,
  },
  {
    key: "projects",
    path: "/projects",
    title: named("Projects"),
    nav: "projects",
    header: "root",
    page: project.Route,
  },
  {
    key: "project",
    path: "/projects/:key",
    title: named("Project"),
    nav: "projects",
    header: "root",
    page: project.Route,
  },
  {
    key: "project-legacy",
    path: "/project",
    title: named("Projects"),
    nav: "projects",
    header: "root",
    page: project.Route,
  },
  {
    key: "system",
    path: "/system",
    title: named("System"),
    nav: "system",
    header: "root",
    page: system.Route,
  },
  {
    key: "settings",
    path: "/settings",
    title: named("Settings"),
    nav: "settings",
    header: "root",
    page: settings.Route,
  },
  {
    key: "item-new",
    path: "/items/new",
    title: named("New item"),
    nav: "origin",
    header: "form",
    page: FormRoute,
    loads: true,
  },
  {
    key: "item-edit",
    path: "/items/:id/edit",
    title: byId,
    nav: "origin",
    header: "form",
    page: FormRoute,
    loads: true,
  },
  {
    key: "annotate",
    path: "/items/:id/attachments/:at",
    title: byId,
    nav: "origin",
    header: "detail",
    page: ItemRoute,
    loads: true,
  },
  {
    key: "item",
    path: "/items/:id",
    title: byId,
    nav: "origin",
    header: "detail",
    page: ItemRoute,
    loads: true,
  },
  {
    key: "item-tab",
    path: "/items/:id/:tab",
    title: byId,
    nav: "origin",
    header: "detail",
    page: ItemRoute,
    loads: true,
  },
];

export const notFound: Route = {
  key: "not-found",
  path: "",
  title: named("Page not found"),
  nav: null,
  header: "root",
  page: NotFound,
};
