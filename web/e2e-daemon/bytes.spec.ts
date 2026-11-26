import { existsSync, readdirSync, readFileSync } from "node:fs";
import { request as get, type IncomingHttpHeaders } from "node:http";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { brotliDecompressSync, gunzipSync } from "node:zlib";
import { expect, test, ui } from "./test";

const dist = fileURLToPath(new URL("../dist", import.meta.url));

// Same selection as the embed: no dot entries (.vite), siblings only as codings of their base.
function files(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    if (e.name.startsWith(".")) return [];
    const p = join(dir, e.name);
    if (e.isDirectory()) return files(p);
    return /\.(br|gz)$/.test(e.name) && existsSync(p.slice(0, -3)) ? [] : [p];
  });
}

type Got = { status: number; headers: IncomingHttpHeaders; body: Buffer };

// Raw node:http so nothing decodes the body for us.
function fetchRaw(path: string, headers: Record<string, string>): Promise<Got> {
  return new Promise((resolve, reject) => {
    const req = get(new URL(path, ui()), { headers }, (res) => {
      const chunks: Buffer[] = [];
      res.on("data", (c: Buffer) => chunks.push(c));
      res.on("end", () =>
        resolve({ status: res.statusCode ?? 0, headers: res.headers, body: Buffer.concat(chunks) }),
      );
      res.on("error", reject);
    });
    req.on("error", reject);
    req.end();
  });
}

const codings = [
  { accept: "br", ext: ".br", encoding: "br", decode: brotliDecompressSync },
  { accept: "gzip", ext: ".gz", encoding: "gzip", decode: gunzipSync },
  { accept: "", ext: "", encoding: undefined, decode: (b: Buffer) => b },
];

test("every dist file decodes to its bytes in every coding, with ETag and cache rules", async () => {
  const all = files(dist);
  expect(all).toContain(join(dist, "index.html"));
  for (const file of all) {
    const url = `/${relative(dist, file).split(sep).join("/")}`;
    const identity = readFileSync(file);
    const tags = new Set<string>();
    for (const c of codings) {
      const sibling = c.ext !== "" && existsSync(file + c.ext);
      const r = await fetchRaw(url, c.accept ? { "accept-encoding": c.accept } : {});
      expect(r.status, url).toBe(200);
      expect(r.headers["content-encoding"], `${url} ${c.accept}`).toBe(
        sibling ? c.encoding : undefined,
      );
      const body = sibling ? c.decode(r.body) : r.body;
      expect(body.equals(identity), `${url} ${c.accept} bytes`).toBe(true);
      expect(r.headers["cache-control"], url).toBe(
        url.startsWith("/assets/") ? "public, max-age=31536000, immutable" : "no-cache",
      );
      const tag = r.headers.etag ?? "";
      expect(tag, url).not.toBe("");
      tags.add(tag);
      const again = await fetchRaw(url, {
        ...(c.accept ? { "accept-encoding": c.accept } : {}),
        "if-none-match": tag,
      });
      expect(again.status, `${url} ${c.accept} revalidate`).toBe(304);
      expect(again.body.length).toBe(0);
    }
    const expected = 1 + [".br", ".gz"].filter((x) => existsSync(file + x)).length;
    expect(tags.size, `${url} distinct ETags per coding`).toBe(expected);
  }
});
