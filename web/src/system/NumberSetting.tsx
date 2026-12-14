import type { ComponentChildren } from "preact";
import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type { Result } from "../client/http";
import { newKey } from "../client/key";
import { useLive } from "../live";
import { loader } from "../pages/lazy";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { LIMIT_ERROR, limitValue, retryOnce } from "./model";

const dialog = loader(() => import("../item/ConfirmDialog"));
const OPEN_FAILED = "Couldn't open.";

type Ask = { n: number; key: string; busy: boolean; error: Seg[] | null };

export type NumberSettingProps<T> = {
  id: string;
  title: string;
  label: string;
  helper: string;
  current: number | undefined;
  mobile: boolean;
  ctx: { limit?: true };
  setLabel: string;
  setFailed: string;
  confirm: (n: number) => { title: string; body: string; button: string };
  toastText: (v: T) => string;
  write(n: number, key: string): Promise<Result<T>>;
  onSaved?(v: T): void;
  children?: ComponentChildren;
  hideReconnect?: boolean;
};

export function NumberSetting<T>(p: NumberSettingProps<T>) {
  const { writable } = useLive();
  const [text, setText] = useState(p.current === undefined ? "" : String(p.current));
  const [refused, setRefused] = useState(false);
  const [lost, setLost] = useState(false);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [ask, setAsk] = useState<Ask | null>(null);
  const head = useRef<HTMLHeadingElement>(null);
  const focusHead = useRef(false);
  // Reset the field at render time only when p.current changes: a mount effect ran after paint and wiped early typing.
  const [seen, setSeen] = useState(p.current);
  if (seen !== p.current) {
    setSeen(p.current);
    setText(p.current === undefined ? "" : String(p.current));
  }
  // R14.3: runs after the dialog's unmount restore; a success leaves the set button disabled.
  useLayoutEffect(() => {
    if (ask || !focusHead.current) return;
    focusHead.current = false;
    head.current?.focus();
  }, [ask]);
  const n = limitValue(text);
  const loaded = p.current !== undefined;
  const size = p.mobile ? "touch" : "md";

  const open = () => {
    if (n === null) return;
    setLost(false);
    dialog.load().then(
      (m) => {
        setMod(m);
        setAsk({ n, key: newKey(), busy: false, error: null });
      },
      () => setLost(true),
    );
  };
  const send = async () => {
    if (!ask || ask.busy) return;
    setAsk({ ...ask, busy: true, error: null });
    const r = await retryOnce(() => p.write(ask.n, ask.key));
    if (r.ok) {
      focusHead.current = true;
      setAsk(null);
      setRefused(false);
      p.onSaved?.(r.value);
      toast("success", p.toastText(r.value));
      return;
    }
    const e = r.fail.type === "api" ? r.fail.error : null;
    if (e?.kind === "bad-request") {
      setAsk(null);
      setRefused(true);
      return;
    }
    const rule = e && "rule" in e.detail ? e.detail.rule : null;
    setAsk({ ...ask, busy: false, error: rule ? ruleSegs(rule, p.ctx) : [p.setFailed] });
  };

  return (
    <section class="px-sys__card" aria-labelledby={p.id}>
      <header class="px-sys__chead">
        <h2 ref={head} id={p.id} class="px-sys__ctitle" tabindex={-1}>
          {p.title}
        </h2>
      </header>
      {p.children}
      <TextField
        label={p.label}
        inputmode="numeric"
        size={size}
        value={text}
        disabled={!loaded}
        helper={p.helper}
        error={loaded && (n === null || refused) ? LIMIT_ERROR : undefined}
        onInput={(e) => {
          setText(e.currentTarget.value);
          setRefused(false);
        }}
      />
      <div class="px-sys__limitact">
        <Button
          size={size}
          disabled={!writable || !loaded || n === null || n === p.current}
          onClick={open}
        >
          {p.setLabel}
        </Button>
        {!writable && !p.hideReconnect && <p class="px-sys__hint">{RECONNECT}</p>}
        {writable && loaded && n === p.current && (
          <p class="px-sys__hint">Change the value to save</p>
        )}
        {lost && (
          <p class="px-sys__hint" role="alert">
            {OPEN_FAILED}
          </p>
        )}
      </div>
      {mod && ask && (
        <mod.Confirm
          title={p.confirm(ask.n).title}
          body={p.confirm(ask.n).body}
          confirm={p.confirm(ask.n).button}
          busyLabel="Setting…"
          tone="primary"
          busy={ask.busy}
          error={ask.error}
          onConfirm={send}
          onClose={() => !ask.busy && setAsk(null)}
        />
      )}
    </section>
  );
}
