import type { ItemView } from "../api";

export type SealNotice = {
  title: string;
  body: string;
  files: string[];
  showChanges: string | null;
  restore: boolean;
};

export function sealView(v: ItemView): SealNotice | null {
  if (v.seal !== "mismatch") return null;
  const files = (v.tampered ?? []).map((t) => t.path);
  const title = "Tampered after sealing";
  if (files.length === 0)
    return {
      title,
      body: "This item's files no longer match its seal.",
      files,
      showChanges: null,
      restore: false,
    };
  const body =
    files.length === 1
      ? `1 file differs from the seal: ${files[0]}.`
      : `${files.length} files differ from the seal: ${files.join(", ")}.`;
  return { title, body, files, showChanges: "Show changes", restore: true };
}
