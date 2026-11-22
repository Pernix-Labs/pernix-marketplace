/** Exhaustiveness end of every text switch: `tsc` fails on a new variant; at runtime an unknown one gets `fallback`. */
export function assertNever(_x: never, fallback: string): string {
  return fallback;
}
