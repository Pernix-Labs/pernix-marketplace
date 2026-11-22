export type Frame = { event: string; data: string; id: string | null } | { comment: true };

/** Incremental `text/event-stream` parser; feed decoded chunks split at any offset. */
export function parser(on: (f: Frame) => void): (chunk: string) => void {
  let buf = "";
  let first = true;
  let event = "";
  let data: string[] = [];
  let id: string | null = null;
  let seen = false;

  const line = (l: string) => {
    if (l === "") {
      if (seen) on({ event: event || "message", data: data.join("\n"), id });
      event = "";
      data = [];
      id = null;
      seen = false;
      return;
    }
    if (l[0] === ":") return on({ comment: true });
    const c = l.indexOf(":");
    const name = c < 0 ? l : l.slice(0, c);
    let value = c < 0 ? "" : l.slice(c + 1);
    if (value[0] === " ") value = value.slice(1);
    if (name === "event") event = value;
    else if (name === "data") data.push(value);
    else if (name === "id") id = value;
    else return;
    seen = true;
  };

  let skipLf = false;
  return (chunk) => {
    buf += chunk;
    if (first && buf.length > 0) {
      first = false;
      if (buf[0] === "\uFEFF") buf = buf.slice(1);
    }
    let start = 0;
    for (let i = 0; i < buf.length; i++) {
      const ch = buf[i];
      // The LF of a CRLF whose CR ended the previous line, possibly in an earlier chunk.
      if (skipLf && ch === "\n") {
        skipLf = false;
        start = i + 1;
        continue;
      }
      skipLf = false;
      if (ch !== "\n" && ch !== "\r") continue;
      line(buf.slice(start, i));
      skipLf = ch === "\r";
      start = i + 1;
    }
    buf = buf.slice(start);
  };
}
