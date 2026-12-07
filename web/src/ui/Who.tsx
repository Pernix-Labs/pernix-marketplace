import type { ActorView } from "../api";
import { TermLink } from "./TermLink";

/** C8: the actor's text (`actorText` or `whoText`, passed in to keep imports lazy) with its handle as a TermLink. */
export function Who({ a, text }: { a: ActorView; text: (a: ActorView) => string }) {
  const s = text(a);
  if (typeof a !== "object") return <>{s}</>;
  const h = a.agent.handle;
  return (
    <>
      {s.endsWith(h) ? s.slice(0, s.length - h.length) : `${s} `}
      <TermLink handle={h} />
    </>
  );
}
