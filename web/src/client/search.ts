import type { SearchHits } from "../api";
import { call } from "./http";

export const boardSearch = (text: string) =>
  call<SearchHits>("GET", "/api/board/search", { query: { text } });
