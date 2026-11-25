import type { Field, ItemView, LwwLoss } from "../api";
import { fieldLabel } from "../text/rules";

const HM = { hour: "2-digit", minute: "2-digit", hour12: false } as const;

export function fieldsText(fs: Field[]): string {
  const ls = fs.map((f) => fieldLabel(f).toLowerCase());
  return ls.length < 2 ? (ls[0] ?? "") : `${ls.slice(0, -1).join(", ")} and ${ls[ls.length - 1]}`;
}

// Newest is by API order (D4), never by `at`.
export function lwwNotice(v: ItemView): { title: string; body: string } | null {
  const ops = v.history.map((h) => (typeof h.op === "string" ? h.op : Object.keys(h.op)[0]));
  const i = ops.lastIndexOf("lww");
  if (i <= ops.lastIndexOf("status")) return null;
  const op = v.history[i].op;
  const loss = typeof op === "object" && "lww" in op ? op.lww : null;
  return { title: "Edited on two machines", body: loss ? lwwBody(loss) : TODAY };
}

const TODAY = "The newer change won. The other value is in History.";

function lwwBody({ fields, wonOn, lostOn, wonAt }: LwwLoss): string {
  if (!fields?.length) return TODAY;
  const f = fieldsText(fields);
  const hm = new Date(wonAt).toLocaleTimeString("en-GB", HM);
  if (!wonOn) return `Kept the newer ${f} at ${hm}. The other value is in history.`;
  const other = lostOn
    ? `The other value, from ${lostOn}, is in history.`
    : "The other value is in history.";
  return `Kept the ${f} from ${wonOn} at ${hm}. ${other}`;
}

export function lwwLine({ fields, wonOn }: LwwLoss): string | null {
  if (!fields?.length || !wonOn) return null;
  const f = fieldsText(fields);
  return `${f[0].toUpperCase()}${f.slice(1)} kept from ${wonOn}`;
}
