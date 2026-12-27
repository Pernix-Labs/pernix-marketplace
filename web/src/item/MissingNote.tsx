import type { MissingExperts } from "../api";
import { docLabel } from "../text/labels";
import { Banner } from "../ui/Banner";

/** required-consult D4: one note per doc that waits for a required expert's answer. */
export function MissingNote({ list, mobile }: { list?: MissingExperts[]; mobile: boolean }) {
  return (
    <>
      {list?.map((m) => {
        const names = m.experts.map((e) => e.name);
        const doc = docLabel(m.doc).toLowerCase();
        const text =
          names.length === 1
            ? `No answer from ${names[0]} yet. This expert is required for the ${doc}.`
            : `No answer from ${names.slice(0, -1).join(", ")} and ${names.at(-1)} yet. These experts are required for the ${doc}.`;
        return (
          <Banner key={m.doc} tone="warning" title={text} size={mobile ? "mobile" : "desktop"} />
        );
      })}
    </>
  );
}
