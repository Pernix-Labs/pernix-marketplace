import "./status.css";
import type { Status } from "../api";

/** Square wash, no dot, so a status never reads as a flag (03.1, K26). */
export function StatusChip({ status, label }: { status: Status; label: string }) {
  return <span class={`px-status px-status--${status}`}>{label}</span>;
}
