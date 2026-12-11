import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type { InProgressView } from "../api";
import { setLimit } from "../client/assign";
import { newKey } from "../client/key";
import { useLive } from "../live";
import { loader } from "../pages/lazy";
import { ruleText } from "../text/rules";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { LIMIT_ERROR, limitValue, retryOnce } from "./model";

const dialog = loader(() => import("../item/ConfirmDialog"));
const SET_FAILED = "Couldn't set the limit. Try again.";
const OPEN_FAILED = "Couldn't open.";

type Ask = { n: number; key: string; busy: boolean; error: string | null };

export function Limit({
  view,
  mobile,
  onSet,
}: {
  view: InProgressView;
  mobile: boolean;
  onSet(v: InProgressView): void;
}) {
  const { writable } = useLive();
  const [text, setText] = useState(String(view.limit));
  const [refused, setRefused] = useState(false);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [lost, setLost] = useState(false);
  const [ask, setAsk] = useState<Ask | null>(null);
  const head = useRef<HTMLHeadingElement>(null);
  const focusHead = useRef(false);
  // Reset the field at render time only when view.limit changes: a mount effect ran after paint and wiped early typing.
  const [seen, setSeen] = useState(view.limit);
  if (seen !== view.limit) {
    setSeen(view.limit);
    setText(String(view.limit));
  }
  // R14.3: runs after the dialog's unmount restore; a success leaves Set limit disabled.
  useLayoutEffect(() => {
    if (ask || !focusHead.current) return;
    focusHead.current = false;
    head.current?.focus();
  }, [ask]);
  const n = limitValue(text);
  const size = mobile ? "touch" : "md";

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
    const r = await retryOnce(() => setLimit({ inProgressLimit: ask.n }, ask.key));
    if (r.ok) {
      focusHead.current = true;
      setAsk(null);
      setRefused(false);
      onSet(r.value);
      toast("success", `In-progress item limit set to ${r.value.limit}.`);
      return;
    }
    const e = r.fail.type === "api" ? r.fail.error : null;
    if (e?.kind === "bad-request") {
      setAsk(null);
      setRefused(true);
      return;
    }
    const rule = e && "rule" in e.detail ? e.detail.rule : null;
    setAsk({ ...ask, busy: false, error: rule ? ruleText(rule, { limit: true }) : SET_FAILED });
  };

  return (
    <section class="px-sys__card" aria-labelledby="px-sys-limit">
      <header class="px-sys__chead">
        <h2 ref={head} id="px-sys-limit" class="px-sys__ctitle" tabindex={-1}>
          In-progress item limit
        </h2>
      </header>
      <dl class="px-sys__kvs">
        <div class="px-sys__kv">
          <dt>In progress</dt>
          <dd>{`${view.count} of ${view.limit} items`}</dd>
        </div>
      </dl>
      <TextField
        label="Limit"
        inputmode="numeric"
        size={size}
        value={text}
        helper="1 to 99. The foreman starts items only while fewer are in progress."
        error={n === null || refused ? LIMIT_ERROR : undefined}
        onInput={(e) => {
          setText(e.currentTarget.value);
          setRefused(false);
        }}
      />
      <div class="px-sys__limitact">
        <Button size={size} disabled={!writable || n === null || n === view.limit} onClick={open}>
          Set limit
        </Button>
        {!writable && <p class="px-sys__hint">{RECONNECT}</p>}
        {writable && n === view.limit && <p class="px-sys__hint">Change the value to save</p>}
        {lost && (
          <p class="px-sys__hint" role="alert">
            {OPEN_FAILED}
          </p>
        )}
      </div>
      {mod && ask && (
        <mod.Confirm
          title={`Set the in-progress item limit to ${ask.n}?`}
          body={`The foreman starts new items only while fewer than ${ask.n} are in progress. Items already in progress keep running.`}
          confirm="Set limit"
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
