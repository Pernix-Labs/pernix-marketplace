import { readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { expect, test } from "vitest";
import { TOOL_ICONS } from "./icons";

// Same parse as ui/drift.test.ts: design/** may be CRLF on Windows.
const src = readFileSync(
  fileURLToPath(new URL("../../../design/build/sheets_a.py", import.meta.url)),
  "utf8",
).replace(/\r\n/g, "\n");
const at = src.indexOf("ICONS = {");
const design = new Map(
  [
    ...src
      .slice(at, src.indexOf("\n}", at))
      .matchAll(/^\s*"([\w-]+)": \(((?:\s*"[^"]*")+),\s*(True|False)\)/gm),
  ].map((m) => [
    m[1],
    { d: [...m[2].matchAll(/"([^"]*)"/g)].map((p) => p[1]).join(""), filled: m[3] === "True" },
  ]),
);

test.each(Object.entries(TOOL_ICONS))("toolbar icon %s matches sheets_a.py", (name, icon) => {
  expect(design.get(name), `icon ${name}`).toEqual(icon);
});
