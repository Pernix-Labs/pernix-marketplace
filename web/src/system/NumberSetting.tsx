import type { ComponentChildren } from "preact";
import { useRef, useState } from "preact/hooks";
import type { Result } from "../client/http";
import { useLive } from "../live";
import type { RuleCtx } from "../text/rules";
import { Button } from "../ui/Button";
import { Skeleton } from "../ui/Skeleton";
import { Segs } from "../ui/TermLink";
import { LIMIT_ERROR, limitValue } from "./model";
import { Line, Row } from "./Row";
import { failedText, useSave } from "./save";

const NOT_SAVED = "Not saved. Press Enter or Save. 1 to 99.";

export type NumberSettingProps<V> = {
  id: string;
  name: string;
  help: string;
  still: string;
  current: number | undefined;
  loading: boolean;
  mobile: boolean;
  ctx?: RuleCtx;
  write(n: number, key: string): Promise<Result<V>>;
  read(): Promise<Result<V>>;
  of(view: V): number;
  onSaved(view: V): void;
  children?: ComponentChildren;
};

const textOf = (n: number | undefined) => (n === undefined ? "" : String(n));
export const inName = (name: string) => name.charAt(0).toLowerCase() + name.slice(1);

export function NumberSetting<V>(p: NumberSettingProps<V>) {
  const { writable } = useLive();
  const field = useRef<HTMLInputElement>(null);
  const [text, setText] = useState(textOf(p.current));
  const [seen, setSeen] = useState(p.current);
  const n = limitValue(text);
  const [phase, clear, send] = useSave<V, number>({
    write: p.write,
    read: p.read,
    of: p.of,
    refused: (f) => (f.type === "api" && f.error.kind === "bad-request" ? [LIMIT_ERROR] : null),
    ended: (view) => {
      if (!view) return;
      // Seen here, so the render below takes it for our own value and keeps what was typed.
      setSeen(p.of(view));
      if (p.of(view) === n) setText(String(n));
      p.onSaved(view);
    },
    ctx: p.ctx,
  });
  const saving = phase?.k === "saving";
  // Reset the field at render time only when p.current changes: a mount effect ran after paint and wiped early typing.
  if (seen !== p.current) {
    setSeen(p.current);
    if (!saving) {
      setText(textOf(p.current));
      clear();
    }
  }
  const loaded = p.current !== undefined;
  const failed = phase?.k === "failed" && phase.v !== p.current ? phase : null;
  const saved = phase?.k === "saved" && phase.v === p.current;
  const bad = loaded && !saving && (n === null || failed?.kind === "alone");
  const changed = loaded && !saving && !bad && !failed && n !== p.current;

  const size = p.mobile ? "touch" : "md";
  const bsize = p.mobile ? "touch" : "sm";
  const lineId = `${p.id}-line`;
  const what = inName(p.name);
  const save = () => {
    if (n === null || saving || !(changed || failed) || bad) return;
    void send(n);
    field.current?.focus();
  };
  const cancel = () => {
    if (saving) return;
    setText(textOf(p.current));
    clear();
    field.current?.focus();
  };
  const actions = (
    <>
      <Button
        variant="ghost"
        size={bsize}
        disabled={!writable}
        aria-label={`Cancel ${what}`}
        onClick={cancel}
      >
        Cancel
      </Button>
      <Button
        variant={failed && !bad ? "secondary" : "primary"}
        size={bsize}
        disabled={!writable || bad}
        aria-label={`${failed && !bad ? "Try again" : "Save"} ${what}`}
        onClick={save}
      >
        {failed && !bad ? "Try again" : "Save"}
      </Button>
    </>
  );
  const state =
    !loaded || !writable ? "px-field--disabled" : bad || failed ? "px-field--error" : "";
  return (
    <Row
      field
      id={p.id}
      name={p.name}
      help={p.help}
      helpId={`${p.id}-help`}
      mark={saving ? "saving" : saved ? "saved" : null}
      say={
        saving
          ? `${p.name}: Saving…`
          : saved
            ? `${p.name}: Saved`
            : changed
              ? `${p.name}: ${NOT_SAVED}`
              : ""
      }
      control={
        <div
          class={`px-field px-field--${size} px-set__num ${state}${changed ? " px-set__num--changed" : ""}`}
        >
          <div class="px-field__box">
            <input
              ref={field}
              id={p.id}
              class="px-field__input"
              inputmode="numeric"
              autocomplete="off"
              value={text}
              disabled={!loaded || !writable}
              readOnly={saving}
              aria-invalid={bad || failed ? true : undefined}
              aria-describedby={`${p.id}-help${bad || failed || changed ? ` ${lineId}` : ""}`}
              onInput={(e) => {
                setText(e.currentTarget.value);
                clear();
              }}
              onKeyDown={(e) => {
                if (e.key === "Enter") save();
                else if (e.key === "Escape") cancel();
              }}
            />
            {p.loading && <Skeleton />}
          </div>
        </div>
      }
    >
      {p.children}
      {bad ? (
        <Line key="bad" tone="error" alert name={p.name} actions={actions}>
          <span id={lineId}>{LIMIT_ERROR}</span>
        </Line>
      ) : failed ? (
        <Line key="failed" tone="error" alert name={p.name} actions={actions}>
          <span id={lineId}>
            <Segs segs={failedText(failed, `${p.still} is still ${p.current}.`)} />
          </span>
        </Line>
      ) : (
        changed && (
          <Line key="changed" actions={actions}>
            <span id={lineId}>{NOT_SAVED}</span>
          </Line>
        )
      )}
    </Row>
  );
}
