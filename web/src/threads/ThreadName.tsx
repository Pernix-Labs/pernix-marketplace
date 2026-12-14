import type { ThreadView } from "../api";
import { Copyable } from "../ui/Copyable";
import { titleOf } from "./model";
import { threadFallback } from "./title";

export function ThreadName({ t }: { t: ThreadView }) {
  return titleOf(t) === threadFallback(t.id) ? (
    <>
      Thread <Copyable text={t.id}>{t.id}</Copyable>
    </>
  ) : (
    titleOf(t)
  );
}
