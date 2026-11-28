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
  | "project"
  | "system"
  | "item-new"
  | "item"
  | "item-tab"
  | "item-edit"
  | "annotate"
  | "not-found";
export type Route = {
  key: RouteKey;
  path: string;
  title: (p: Params) => string;
  nav: "board" | "needs-you" | "project" | "system" | null;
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
};

const named = (name: string) => () => `${name} · Pernix`;
const byId = (p: Params) => `${p.id} · Pernix`;
const none = () => null;
const needs = lazyPage(
  () => import("./needs/NeedsPage"),
  (m) => m.NeedsPage,
  { skeleton: "Needs you" },
);
const project = lazyPage(
  () => import("./project/ProjectPage"),
  (m) => m.ProjectPage,
  { skeleton: "Project" },
);
const system = lazyPage(
  () => import("./system/SystemPage"),
  (m) => m.SystemPage,
  { skeleton: "System status" },
);

export const PREFETCH: Record<NonNullable<Route["nav"]>, () => void> = {
  board: () => {},
  "needs-you": needs.prefetch,
  project: project.prefetch,
  system: system.prefetch,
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
    key: "project",
    path: "/project",
    title: named("Project"),
    nav: "project",
    header: "root",
    page: project.Route,
  },
  {
    key: "system",
    path: "/system",
    title: named("System status"),
    nav: "system",
    header: "root",
    page: system.Route,
  },
  {
    key: "item-new",
    path: "/items/new",
    title: named("New item"),
    nav: "board",
    header: "form",
    page: FormRoute,
    loads: true,
  },
  {
    key: "item-edit",
    path: "/items/:id/edit",
    title: byId,
    nav: "board",
    header: "form",
    page: FormRoute,
    loads: true,
  },
  {
    key: "annotate",
    path: "/items/:id/attachments/:at",
    title: byId,
    nav: "board",
    header: "detail",
    page: ItemRoute,
    loads: true,
  },
  {
    key: "item",
    path: "/items/:id",
    title: byId,
    nav: "board",
    header: "detail",
    page: ItemRoute,
    loads: true,
  },
  {
    key: "item-tab",
    path: "/items/:id/:tab",
    title: byId,
    nav: "board",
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
