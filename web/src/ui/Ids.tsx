import { Copyable } from "./Copyable";
import { TermLink } from "./TermLink";

// Item id, terminal handle or short commit (7 hex, a digit and a letter).
const TOKEN = "it_[0-9a-f]{10}|term_[0-9a-f-]{1,43}|(?=[0-9a-f]*\\d)(?=[0-9a-f]*[a-f])[0-9a-f]{7}";
const ID = new RegExp(`(?<!\\w)(${TOKEN})(?!\\w)`);
const WHOLE = new RegExp(`^(?:${TOKEN})$`);
const QUOTED = /(“[^”]*”)/;

export function Ids({ text }: { text: string }) {
  const parts = text.split(QUOTED).flatMap((seg, i) => (i % 2 ? [seg] : seg.split(ID)));
  return (
    <>
      {parts.map((p, k) =>
        !WHOLE.test(p) ? (
          p
        ) : p.startsWith("term_") ? (
          <TermLink key={k} handle={p} />
        ) : (
          <Copyable key={k} text={p}>
            {p}
          </Copyable>
        ),
      )}
    </>
  );
}
