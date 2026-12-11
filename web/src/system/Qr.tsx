/** QR rows (`'1'` = dark, no quiet zone) as one inline SVG; CSP blocks `data:` images (DD10). */
export function Qr({ rows }: { rows: string[] }) {
  const n = rows.length + 8;
  let d = "";
  rows.forEach((r, y) => {
    for (let x = 0; x < r.length; x++) if (r[x] === "1") d += `M${x + 4} ${y + 4}h1v1h-1z`;
  });
  return (
    <svg
      class="px-sys__qr"
      viewBox={`0 0 ${n} ${n}`}
      role="img"
      aria-label="QR code for the pairing link"
      shape-rendering="crispEdges"
    >
      <rect class="px-sys__qrbg" width={n} height={n} />
      <path fill="currentColor" d={d} />
    </svg>
  );
}
