import type { ItemView } from "../api";

// DV15: LwwLoss carries no machine or field. Newest is by API order (D4), never by `at`.
export function lwwNotice(v: ItemView): { title: string; body: string } | null {
  const ops = v.history.map((h) => (typeof h.op === "string" ? h.op : Object.keys(h.op)[0]));
  if (ops.lastIndexOf("lww") <= ops.lastIndexOf("status")) return null;
  return {
    title: "Edited on two machines",
    body: "The newer change won. The other value is in History.",
  };
}
