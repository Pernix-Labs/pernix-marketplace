import "./changes.css";
import type { ComponentChildren } from "preact";
import { useEffect, useState } from "preact/hooks";
import type { BlobInfo, SealChange, SealChanges } from "../api";
import { sealChanges } from "../client/seal";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { CodeBlock } from "../ui/CodeBlock";
import { Copyable } from "../ui/Copyable";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { PathLink } from "../ui/PathLink";
import { Skeleton } from "../ui/Skeleton";
import { Segs } from "../ui/TermLink";

const CHANGE: Record<SealChange, string> = {
  changed: "Changed",
  added: "Added",
  removed: "Removed",
};
const blob = (side: string, b: BlobInfo | null) =>
  b && (
    <p class="px-changes__meta">
      {`${side} ${b.size} B · `}
      <Copyable text={b.oid}>{b.oid.slice(0, 7)}</Copyable>
    </p>
  );

/** DS3 (DN1): every daemon string is a text child; nothing is parsed as markup (R4.3). */
export function ShowChanges({
  id,
  summary,
  onClose,
}: {
  id: string;
  summary: ComponentChildren;
  onClose(): void;
}) {
  const mobile = useMobile();
  const [s, setS] = useState<SealChanges | { error: Seg[] } | null>(null);
  const [attempt, setAttempt] = useState(0);
  useEffect(() => {
    let alive = true;
    setS(null);
    sealChanges(id).then((r) => {
      if (!alive) return;
      if (r.ok) return setS(r.value);
      const f = r.fail;
      const d = f.type === "api" && f.status < 500 && f.status !== 401 ? f.error : null;
      setS({
        error: d
          ? "rule" in d.detail
            ? ruleSegs(d.detail.rule, {}, d.message)
            : [d.message]
          : ["Couldn't load the changes."],
      });
    });
    return () => {
      alive = false;
    };
  }, [id, attempt]);
  return (
    <Overlay size="md" title="Changes since sealing" summary={summary} onClose={onClose}>
      {!s ? (
        <div class="px-changes" aria-busy="true">
          <Skeleton />
          <Skeleton />
        </div>
      ) : "error" in s ? (
        <Banner
          tone="error"
          role="alert"
          title={<Segs segs={s.error} />}
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button
              variant="secondary"
              size={mobile ? "touch" : "sm"}
              onClick={() => setAttempt((n) => n + 1)}
            >
              Retry
            </Button>
          }
        />
      ) : (
        <div class="px-changes">
          {s.paths.map((p) => (
            <section key={p.path} class="px-changes__path">
              <h3>
                <PathLink path={p.path} />
              </h3>
              <p class="px-changes__meta">{CHANGE[p.change]}</p>
              {p.text !== null ? (
                <CodeBlock>{p.text}</CodeBlock>
              ) : (
                <>
                  {blob("Sealed", p.sealed)}
                  {blob("Current", p.current)}
                </>
              )}
              {p.truncated && <p class="px-changes__meta">Diff shortened</p>}
            </section>
          ))}
        </div>
      )}
    </Overlay>
  );
}
