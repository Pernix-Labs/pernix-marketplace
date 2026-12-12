import type {
  AutoApproveDefault,
  AutoMergeDefault,
  CardsPerColumn,
  SetAutoApproveDefault,
  SetAutoMergeDefault,
} from "../api";
import { call } from "./http";

// Lazy importers only (System route, form): never import from an entry module (RL4).
const PATH = "/api/settings/auto-merge";
const APPROVE = "/api/settings/auto-approve";
const CARDS = "/api/settings/cards-per-column";

export const autoMergeDefault = () => call<AutoMergeDefault>("GET", PATH);
export const setAutoMergeDefault = (on: boolean, key: string) =>
  call<AutoMergeDefault>("PUT", PATH, {
    json: { on } satisfies SetAutoMergeDefault,
    key,
    mutate: true,
  });
export const autoApproveDefault = () => call<AutoApproveDefault>("GET", APPROVE);
export const setAutoApproveDefault = (on: boolean, key: string) =>
  call<AutoApproveDefault>("PUT", APPROVE, {
    json: { on } satisfies SetAutoApproveDefault,
    key,
    mutate: true,
  });
export const cardsPerColumn = () => call<CardsPerColumn>("GET", CARDS);
export const setCardsPerColumn = (n: number, key: string) =>
  call<CardsPerColumn>("PUT", CARDS, {
    json: { cardsPerColumn: n } satisfies CardsPerColumn,
    key,
    mutate: true,
  });
