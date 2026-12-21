import type { ComponentChildren, RefObject } from "preact";
import { useRef, useState } from "preact/hooks";
import type { ProjectCommand } from "../api";
import { newKey } from "../client/key";
import { useLive } from "../live";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Radio } from "../ui/Radio";
import { Segs } from "../ui/TermLink";
import { Textarea } from "../ui/Textarea";
import { TextField } from "../ui/TextField";
import type { Write } from "./CharterEditor";
import type { Refusal } from "./text";

type Props = { write: Write; onClose(): void };

function useSend(write: Write, fields: string[]) {
  const [key] = useState(() => newKey());
  const [busy, setBusy] = useState(false);
  const [err, setErr] = useState<Refusal | null>(null);
  const send = async (cmd: ProjectCommand) => {
    setBusy(true);
    setErr(null);
    const x = await write(cmd, key);
    if (!x) return;
    setErr(x);
    setBusy(false);
  };
  const under = (f: string) => (err?.field === f ? <Segs segs={err.text} /> : undefined);
  const top = err && !fields.includes(err.field ?? "") ? <Segs segs={err.text} /> : null;
  return { busy, send, under, top };
}

function Shell(p: {
  title: string;
  ready: boolean;
  busy: boolean;
  top: ComponentChildren;
  onSave(): void;
  onClose(): void;
  children: ComponentChildren;
  go?: RefObject<HTMLButtonElement | null>;
}) {
  const { writable } = useLive();
  const size = useMobile() ? "touch" : "md";
  return (
    <Overlay
      size="sm"
      title={p.title}
      onClose={() => !p.busy && p.onClose()}
      footer={[
        <Button key="c" size={size} disabled={p.busy} onClick={p.onClose}>
          Cancel
        </Button>,
        <Button
          key="s"
          ref={p.go}
          variant="primary"
          size={size}
          disabled={!p.ready || p.busy || !writable}
          aria-busy={p.busy || undefined}
          onClick={p.onSave}
        >
          {p.busy ? "Saving…" : "Save"}
        </Button>,
      ]}
    >
      <div class="px-proj__form">
        {p.children}
        {p.top && (
          <p class="px-proj__error" role="alert">
            {p.top}
          </p>
        )}
        {!writable && <p class="px-proj__meta">{RECONNECT}</p>}
      </div>
    </Overlay>
  );
}

export function AddRuling({ write, onClose }: Props) {
  const size = useMobile() ? "touch" : "md";
  const [quote, setQuote] = useState("");
  const [item, setItem] = useState("");
  const s = useSend(write, ["quote", "item"]);
  const id = item.trim();
  const go = useRef<HTMLButtonElement>(null);
  return (
    <Shell
      go={go}
      title="Add a standing ruling"
      ready={quote.trim() !== ""}
      busy={s.busy}
      top={s.top}
      onClose={onClose}
      onSave={() => s.send({ kind: "add-ruling", quote, ...(id ? { item: id } : {}) })}
    >
      <Textarea
        label="Ruling"
        helper="Exactly as it was given."
        error={s.under("quote")}
        size={size}
        required
        submit={go}
        value={quote}
        onInput={(e) => setQuote(e.currentTarget.value)}
      />
      <TextField
        label="Item (optional)"
        helper="The item the ruling was given on."
        error={s.under("item")}
        size={size}
        value={item}
        onInput={(e) => setItem(e.currentTarget.value)}
      />
    </Shell>
  );
}

export function AddContext({ write, onClose }: Props) {
  const size = useMobile() ? "touch" : "md";
  const [kind, setKind] = useState<"path" | "link">("path");
  const [target, setTarget] = useState("");
  const [why, setWhy] = useState("");
  const s = useSend(write, ["path", "link", "why"]);
  return (
    <Shell
      title="Add context"
      ready={target.trim() !== "" && why.trim() !== ""}
      busy={s.busy}
      top={s.top}
      onClose={onClose}
      onSave={() =>
        s.send({ kind: "add-context", [kind]: target.trim(), why: why.trim() } as ProjectCommand)
      }
    >
      <Radio
        label="Points to"
        options={[
          { value: "path", label: "Path in the repo" },
          { value: "link", label: "Link" },
        ]}
        value={kind}
        onChange={(v) => setKind(v as "path" | "link")}
      />
      <TextField
        label={kind === "path" ? "Path" : "Link"}
        error={s.under(kind)}
        size={size}
        required
        value={target}
        onInput={(e) => setTarget(e.currentTarget.value)}
      />
      <TextField
        label="Why"
        helper="One line."
        error={s.under("why")}
        size={size}
        required
        value={why}
        onInput={(e) => setWhy(e.currentTarget.value)}
      />
    </Shell>
  );
}
