// Regex over the design/build dict lines; a failure names the drifted token or icon.
import { mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { describe, expect, test } from "vitest";
import { ICONS } from "./icons";

// design/** is not pinned to LF, so a Windows checkout may carry CRLF.
const read = (rel: string) =>
  readFileSync(fileURLToPath(new URL(rel, import.meta.url)), "utf8").replace(/\r\n/g, "\n");
const core = read("../../../design/build/core.py");
const sheetsA = read("../../../design/build/sheets_a.py");
const css = read("./tokens.css");

test("read normalises a CRLF checkout to LF", () => {
  const dir = mkdtempSync(join(tmpdir(), "drift-"));
  try {
    const file = join(dir, "core.py");
    writeFileSync(file, core.replace(/\n/g, "\r\n"));
    expect(read(pathToFileURL(file).href)).toBe(core);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

function block(src: string, start: string, close = "\n}") {
  const at = src.indexOf(start);
  if (at < 0) throw new Error(`missing ${start}`);
  return src.slice(at, src.indexOf(close, at));
}

function decls(selector: string) {
  const at = css.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`tokens.css missing ${selector}`);
  const body = css.slice(at + selector.length + 2, css.indexOf("}", at));
  return new Map([...body.matchAll(/--([\w-]+):\s*([^;]+);/g)].map((m) => [m[1], m[2].trim()]));
}

const varName = (k: string) => k.replace(/[/.]/g, "-");

const colors = new Map<string, [string, string]>();
for (const m of block(core, "COLOR = {").matchAll(/^\s*"([\w/-]+)": \("(#\w+)", "(#\w+)"/gm))
  colors.set(m[1], [m[2], m[3]]);
for (const m of block(core, "STATUS = {").matchAll(
  /^\s*"([\w ]+)": \("(#\w+)", "(#\w+)", "(#\w+)", "(#\w+)"\)/gm,
)) {
  const k = m[1].toLowerCase().replace(/ /g, "-");
  colors.set(`status/${k}-wash`, [m[2], m[4]]);
  colors.set(`status/${k}-ink`, [m[3], m[5]]);
}
for (const m of core.matchAll(/^COLOR\["(flag\/[\w-]+)"\] = \("(#\w+)", "(#\w+)"/gm))
  colors.set(m[1], [m[2], m[3]]);

const light = decls(":root");
const darks = [decls(':root[data-theme="dark"]'), decls(':root:not([data-theme="light"])')];

describe("tokens.css matches design/build/core.py", () => {
  test("parsed the design tokens", () => {
    expect(colors.size).toBeGreaterThan(50);
    expect([...colors.keys()]).toContain("status/in-progress-wash");
    expect([...colors.keys()]).toContain("flag/waiting-ink");
  });

  test.each([...colors])("colour %s", (name, [l, d]) => {
    const v = varName(name);
    expect(light.get(v), `--${v} light`).toBe(l.toLowerCase());
    for (const dark of darks) expect(dark.get(v), `--${v} dark`).toBe(d.toLowerCase());
  });

  test("dark blocks carry no extra colours", () => {
    for (const dark of darks) {
      const extra = [...dark.keys()].filter((k) => ![...colors.keys()].map(varName).includes(k));
      expect(extra, "dark tokens unknown to core.py").toEqual([]);
    }
  });

  const space = [...block(core, "SPACE = [", "]\n").matchAll(/\("(space-[\d.]+)", (\d+)\)/g)];
  const radius = [...block(core, "RADIUS = [", "]\n").matchAll(/\("(r-\w+)", (\d+)/g)];
  test("parsed space and radius", () => {
    expect(space.length).toBeGreaterThan(5);
    expect(radius.length).toBe(5);
  });
  test.each([...space, ...radius].map((m) => [m[1], m[2]]))("size %s", (name, px) => {
    expect(light.get(varName(name)), `--${varName(name)}`).toBe(`${px}px`);
  });

  const shadows = [
    ...block(core, "SHADOW = {", "}\n").matchAll(/"shadow-(\d)": \((\d+), (\d+)\)/g),
  ];
  const agents = [...block(core, "AGENT = {", "}").matchAll(/"(\w+)": "(#\w+)"/g)];
  test("parsed agent colours", () => expect(agents.length).toBe(4));
  test.each(agents.map((m) => [m[1], m[2]]))("agent %s", (name, hex) => {
    expect(light.get(`agent-${name}`), `--agent-${name}`).toBe(hex.toLowerCase());
  });

  test("parsed shadows", () => expect(shadows.length).toBe(3));
  test.each(shadows.map((m) => [m[1], m[2], m[3]]))("shadow-%s", (n, y, blur) => {
    expect(light.get(`elevation-${n}`), `--elevation-${n}`).toBe(
      `0 ${y}px ${blur}px var(--shadow-${n})`,
    );
  });
});

describe("icons.ts matches design/build/sheets_a.py ICONS", () => {
  const design = new Map(
    [
      ...block(sheetsA, "ICONS = {").matchAll(
        /^\s*"([\w-]+)": \(((?:\s*"[^"]*")+),\s*(True|False)\)/gm,
      ),
    ].map((m) => [
      m[1],
      { d: [...m[2].matchAll(/"([^"]*)"/g)].map((p) => p[1]).join(""), filled: m[3] === "True" },
    ]),
  );
  test("covers the info icon Toast and Banner use", () =>
    expect(Object.keys(ICONS)).toContain("info"));
  test("covers the icons the atoms and board use", () =>
    expect(Object.keys(ICONS)).toEqual(
      expect.arrayContaining([
        "chevron-down",
        "chevron-right",
        "search",
        "filter",
        "lock",
        "seal",
        "history",
        "arrow-right",
      ]),
    ));
  test.each(Object.entries(ICONS))("icon %s", (name, icon) => {
    expect(design.get(name), `icon ${name}`).toEqual(icon);
  });
});

test("no literal hex colour in ui/*.css outside tokens.css", () => {
  const dir = fileURLToPath(new URL(".", import.meta.url));
  for (const f of readdirSync(dir).filter((n) => n.endsWith(".css") && n !== "tokens.css")) {
    expect(read(`./${f}`).match(/#[0-9a-fA-F]{3,8}\b/g), f).toBeNull();
  }
});
