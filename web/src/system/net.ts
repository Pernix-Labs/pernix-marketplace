import type { ListenState } from "../api";

const V4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})$/;

/** Engine `is_tailscale` ranges (100.64.0.0/10, fd7a:115c:a1e0::/48); `null` when `text` is not an IP literal. Display only: the daemon decides (R1.11). */
export function isTailscale(text: string): boolean | null {
  const v4 = V4.exec(text);
  if (v4) {
    const [a, b, c, d] = v4.slice(1).map(Number);
    if ([a, b, c, d].some((n) => n > 255)) return null;
    return a === 100 && (b & 0xc0) === 64;
  }
  if (!text.includes(":")) return null;
  let host: string;
  try {
    host = new URL(`http://[${text}]/`).hostname.slice(1, -1);
  } catch {
    return null;
  }
  const [head, tail] = host.split("::");
  const segs = head ? head.split(":") : [];
  if (tail !== undefined && segs.length < 3) {
    const rest = tail ? tail.split(":") : [];
    segs.push(...Array(8 - segs.length - rest.length).fill("0"), ...rest);
  }
  return segs.slice(0, 3).join(":") === "fd7a:115c:a1e0";
}

export const STATE_TEXT: Record<ListenState, string> = {
  serving: "Serving",
  absent: "No network on this computer has this address now",
  "addr-in-use": "Port in use, retrying",
  "permission-denied": "Not permitted to listen here, retrying",
  "bind-failed": "Couldn't listen here, retrying",
};
