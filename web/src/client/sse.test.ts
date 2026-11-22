import { expect, test } from "vitest";
import { type Frame, parser } from "./sse";

const run = (chunks: string[]) => {
  const out: Frame[] = [];
  const feed = parser((f) => out.push(f));
  for (const c of chunks) feed(c);
  return out;
};

const stream =
  '﻿: hi\n\nid: 1a-1\nevent: ev\ndata: {"a":1}\n\nevent: resync\r\ndata: one\r\ndata:two\r\n\r\nid: 1a-2\rdata\r\r';
const expected: Frame[] = [
  { comment: true },
  { event: "ev", data: '{"a":1}', id: "1a-1" },
  { event: "resync", data: "one\ntwo", id: null },
  { event: "message", data: "", id: "1a-2" },
];

test("whole stream: BOM, comment, LF, CRLF, CR, multi-line data, field without colon", () => {
  expect(run([stream])).toEqual(expected);
});

test("split at every byte offset", () => {
  for (let i = 0; i <= stream.length; i++) {
    expect(run([stream.slice(0, i), stream.slice(i)])).toEqual(expected);
  }
});

test("one char per chunk", () => {
  expect(run([...stream])).toEqual(expected);
});

test("id without event, unknown field ignored, no dispatch without fields", () => {
  expect(run(["id: 0-3\n\n", "retry: 10\n\n", "\n\n"])).toEqual([
    { event: "message", data: "", id: "0-3" },
  ]);
});

test("only one leading space stripped", () => {
  expect(run(["data:  x\n\n"])).toEqual([{ event: "message", data: " x", id: null }]);
});
