import type { Rendered, RenderRequest } from "../api";
import { call } from "./http";

// Lazy route module: imported only by the lazy editor chunk, so this route stays off the entry.
export const render = (b: RenderRequest) => call<Rendered>("POST", "/api/render", { json: b });
