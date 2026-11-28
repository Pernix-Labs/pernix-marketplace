import { useEffect, useState } from "preact/hooks";
import type { AutoMergeDefault as View } from "../api";
import type { Fail } from "../client/http";
import { autoMergeDefault, setAutoMergeDefault } from "../client/settings";
import { useLive } from "../live";
import { ruleText } from "../text/rules";
import { Radio } from "../ui/Radio";
import { toast } from "../ui/toasts";
import { ago, retryOnce } from "./model";

export const SET_FAILED = "Couldn't set the Auto Merge default. Try again.";
export const OLD_DAEMON = "Update pernixd to set the Auto Merge default";
const READ_FAILED = "Couldn't read the Auto Merge default.";
const OPTIONS = [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
];

export const explain = (on: boolean) =>
  on
    ? "Spec items set to Use default merge without waiting for you."
    : "Spec items set to Use default wait for your merge grant.";

export function changedText(v: View, now: number): string | null {
  if (v.changedAt === undefined) return null;
  const via =
    v.changedBy === "ui" ? " in the web app" : v.changedBy === "cli-human" ? " from the CLI" : "";
  return `Changed ${ago(v.changedAt, now)}${via}`;
}

const gone = (f: Fail) => "status" in f && f.status === 404;

export function AutoMergeDefault({ now = Date.now() }: { now?: number }) {
  const { writable } = useLive();
  const [view, setView] = useState<View | null>(null);
  const [note, setNote] = useState<string | null>(null);
  // The choice being sent shows until the answer; a refusal or failure reverts it (R6.2).
  const [pending, setPending] = useState<boolean | null>(null);
  useEffect(() => {
    void autoMergeDefault().then((r) => {
      if (r.ok) setView(r.value);
      else setNote(gone(r.fail) ? OLD_DAEMON : READ_FAILED);
    });
  }, []);

  const set = async (on: boolean) => {
    if (!view || pending !== null || on === view.on) return;
    setPending(on);
    setNote(null);
    const key = crypto.randomUUID();
    const r = await retryOnce(() => setAutoMergeDefault(on, key));
    setPending(null);
    if (r.ok) {
      setView(r.value);
      toast("success", `Auto Merge default set to ${r.value.on ? "On" : "Off"}.`);
      return;
    }
    const f = r.fail;
    if (gone(f)) setNote(OLD_DAEMON);
    else if (f.type === "api" && "rule" in f.error.detail)
      setNote(ruleText(f.error.detail.rule, {}, f.error.message));
    else toast("error", SET_FAILED);
  };

  const changed = view && changedText(view, now);
  return (
    <section class="px-sys__card" aria-labelledby="px-sys-merge">
      <header class="px-sys__chead">
        <h2 id="px-sys-merge" class="px-sys__ctitle">
          Auto Merge default
        </h2>
      </header>
      {view && (
        <>
          <p class="px-sys__caption">{explain(view.on)}</p>
          <Radio
            label="Auto Merge default"
            helper={changed ?? undefined}
            options={OPTIONS}
            value={(pending ?? view.on) ? "on" : "off"}
            disabled={!writable}
            readOnly={pending !== null}
            onChange={(k) => void set(k === "on")}
          />
        </>
      )}
      {note && (
        <p class="px-sys__hint" role="alert">
          {note}
        </p>
      )}
    </section>
  );
}
