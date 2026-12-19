// Seams scan: each piece of logic below lives in one module only (design seams, foreman ruling).
import { readdirSync, readFileSync } from "node:fs";
import { join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";

const root = fileURLToPath(new URL(".", import.meta.url));

function files(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((d) => {
    const p = join(dir, d.name);
    if (d.isDirectory()) return files(p);
    return /\.tsx?$/.test(d.name) && !/\.test\.tsx?$/.test(d.name) ? [p] : [];
  });
}

type Seam = {
  name: string;
  re: RegExp;
  /** The seam itself; a `#fn` suffix limits it to that function's body. */
  home: string;
  /** Other files allowed to match, each with its reason. */
  allow: Record<string, string>;
};

const SEAMS: Seam[] = [
  {
    name: "ciAt",
    re: /\bciAt\b/,
    home: "item/pr.ts",
    allow: { "api/PrState.ts": "generated wire type declares the field" },
  },
  {
    name: '"mismatch"',
    re: /["']mismatch["']/,
    home: "item/seal.ts",
    allow: { "api/SealView.ts": "generated wire type declares the value" },
  },
  {
    name: "lww op matching",
    re: /["']lww["']/,
    home: "item/lww.ts",
    allow: {
      "api/EventKind.ts": "generated wire type declares the kind",
      "api/Op.ts": "generated wire type declares the op",
      "text/history.ts": "text-only mapping of the op to its history line",
    },
  },
  { name: ".moves", re: /\.moves\b/, home: "move/flow.ts", allow: {} },
  {
    name: "BoardEntry.skips",
    re: /\be\.skips\b/,
    home: "move/flow.ts",
    allow: { "board/Card.tsx": "draws no C mark when QA is skipped, no move rule" },
  },
  { name: "repos name lookup", re: /\.repos\b.*\.name\b/, home: "text/labels.ts", allow: {} },
  {
    name: "title text matching",
    re: /\btitle\b[^\n]*\.(toLowerCase|toUpperCase|includes|startsWith|endsWith|indexOf|match|search)\(|\.test\([^)]*\btitle\b/,
    home: "board/filters.ts#matchesText",
    allow: {},
  },
  {
    name: "thread title from its first post",
    re: /\bposts\[0\]/,
    home: "threads/title.ts#titleOf",
    allow: {},
  },
  {
    name: "ThreadView.title",
    re: /\b(t|thread)\.title\b/,
    home: "threads/title.ts#titleOf",
    allow: {},
  },
  { name: ".unread", re: /\.unread\b/, home: "threads/unread.ts", allow: {} },
  { name: ".findings", re: /\.findings\b/, home: "reports/model.ts#roundRow", allow: {} },
  { name: "cap", re: /\b(review|qa)\.cap\b/, home: "reports/model.ts#reviewCap", allow: {} },
  { name: ".caseReviews", re: /\.caseReviews\b/, home: "reports/model.ts#reportRows", allow: {} },
  { name: "data-sl", re: /data-sl/, home: "annotate/blocks.ts", allow: {} },
  {
    name: "field lock derivation",
    re: /\bfunction locksOf\b|\blocksOf\s*=|\.(status|assignee)\b[^\n]*\bnew Set\b/,
    home: "form/locks.ts",
    allow: {},
  },
  {
    name: "system projects lookup",
    re: /\bsystem\b[^\n]*\.projects\b/,
    home: "text/labels.ts",
    allow: {
      "project/ProjectPage.tsx": "DS11 project switcher lists Orca projects",
      "project/ProjectsList.tsx": "web-nav R2.3 lists Orca projects",
      "project/LegacyProject.tsx": "web-nav R2.4 redirects a key or name to its key",
      "system/RoleDefaults.tsx": "default agents: the scope options are Orca projects",
      "board/filters.ts": "web-nav C3 board filters hold keys, entries carry names",
      "board/FilterMenu.tsx": "web-nav C4 project filter options are Orca projects",
      "board/BoardPage.tsx": "web-nav R3.6 legacy board filters map names to keys",
    },
  },
  {
    name: "boardSearch",
    re: /\bboardSearch\b/,
    home: "board/search.ts",
    allow: { "client/search.ts": "lazy client module declares the route" },
  },
  { name: "PR checks and links", re: /\.(checks|runUrl|prUrl)\b/, home: "item/pr.ts", allow: {} },
  { name: ".tampered", re: /\.tampered\b/, home: "item/seal.ts", allow: {} },
  {
    name: "lww won/lost machines",
    re: /\b(wonOn|lostOn)\b/,
    home: "item/lww.ts",
    allow: { "api/LwwLoss.ts": "generated wire type declares the fields" },
  },
  { name: ".locks", re: /\.locks\b/, home: "form/locks.ts", allow: {} },
];

/** `src` with the body of `export function fn` blanked out (to the first line that is a lone `}`). */
function without(src: string, fn: string): string {
  const start = src.indexOf(`export function ${fn}(`);
  if (start < 0) return src;
  const end = src.indexOf("\n}\n", start);
  return src.slice(0, start) + src.slice(end < 0 ? src.length : end + 3);
}

const sources = files(root).map((p) => ({
  rel: relative(root, p).split(sep).join("/"),
  src: readFileSync(p, "utf8"),
}));

for (const s of SEAMS) {
  test(`seam: ${s.name} only in ${s.home}`, () => {
    const [homeFile, fn] = s.home.split("#");
    const hits: string[] = [];
    for (const { rel, src } of sources) {
      if (rel in s.allow) continue;
      const text = rel === homeFile ? (fn ? without(src, fn) : "") : src;
      text.split("\n").forEach((line, i) => {
        if (s.re.test(line)) hits.push(`${rel}:${i + 1}: ${line.trim()}`);
      });
    }
    expect(hits).toEqual([]);
    // The seam must still exist, or the scan proves nothing.
    const home = sources.find((f) => f.rel === homeFile);
    expect(home && s.re.test(home.src), `${s.home} matches`).toBe(true);
    if (fn) expect(home && without(home.src, fn) !== home.src, `${fn} found`).toBe(true);
  });
}

test("seams: every allow-list file exists", () => {
  const rels = new Set(sources.map((f) => f.rel));
  for (const s of SEAMS) for (const f of Object.keys(s.allow)) expect(rels, f).toContain(f);
});

function cssFiles(dir: string): string[] {
  return readdirSync(dir, { withFileTypes: true }).flatMap((d) => {
    const p = join(dir, d.name);
    if (d.isDirectory()) return cssFiles(p);
    return d.name.endsWith(".css") ? [p] : [];
  });
}

// Shell DS4: every class this app styles carries the px- prefix.
test("every CSS class selector starts with px-", () => {
  const bad = cssFiles(root).flatMap((f) => {
    const src = readFileSync(f, "utf8")
      .replace(/\/\*[\s\S]*?\*\//g, "")
      .replace(/@import[^;]*;/g, "");
    const preludes = [...src.matchAll(/([^{}]+)\{/g)].map((m) => m[1]);
    return preludes
      .flatMap((p) => [...p.matchAll(/\.([a-zA-Z][\w-]*)/g)].map((m) => m[1]))
      .filter((c) => !c.startsWith("px-"))
      .map((c) => `${relative(root, f)}: .${c}`);
  });
  expect([...new Set(bad)]).toEqual([]);
});
