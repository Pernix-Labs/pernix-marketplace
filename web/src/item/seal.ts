import type { ItemView } from "../api";

export type SealNotice = {
  title: string;
  body: string;
  files: string[];
  showChanges: string | null;
  restore: boolean;
};

// DV12: no file list, diff or reseal route in the API yet.
export function sealView(v: ItemView): SealNotice | null {
  if (v.seal !== "mismatch") return null;
  return {
    title: "Tampered after sealing",
    body: "This item's files no longer match its seal.",
    files: [],
    showChanges: null,
    restore: false,
  };
}
