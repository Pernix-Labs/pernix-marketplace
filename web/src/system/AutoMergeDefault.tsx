import { useEffect, useState } from "preact/hooks";
import type { AutoMergeDefault as View } from "../api";
import type { Fail, Result } from "../client/http";
import { newKey } from "../client/key";
import {
  autoApproveDefault,
  autoMergeDefault,
  setAutoApproveDefault,
  setAutoMergeDefault,
} from "../client/settings";
import { useLive } from "../live";
import type { Seg } from "../text/labels";
import { ruleSegs } from "../text/rules";
import { Radio } from "../ui/Radio";
import { Segs } from "../ui/TermLink";
import { toast } from "../ui/toasts";
import { ago, retryOnce } from "./model";

export const SET_FAILED = "Couldn't set the Auto Merge default. Try again.";
export const OLD_DAEMON = "Update pernixd to set the Auto Merge default";
export const APPROVE_SET_FAILED = "Couldn't set the Auto Approve default. Try again.";
export const APPROVE_OLD_DAEMON = "Update pernixd to set the Auto Approve default";
const OPTIONS = [
  { value: "on", label: "On" },
  { value: "off", label: "Off" },
];

export const explain = (on: boolean) =>
  on
    ? "Items set to Use default merge without waiting for you."
    : "Items set to Use default wait for your merge grant.";
export const approveExplain = (on: boolean) =>
  on
    ? "Spec items set to Use default let the foreman approve their requirements, design and tasks."
    : "Spec items set to Use default wait for you to approve each document.";

export function changedText(v: View, now: number): string | null {
  if (v.changedAt === undefined) return null;
  const via =
    v.changedBy === "ui" ? " in the web app" : v.changedBy === "cli-human" ? " from the CLI" : "";
  return `Changed ${ago(v.changedAt, now)}${via}`;
}

const gone = (f: Fail) => "status" in f && f.status === 404;

type Card = {
  name: string;
  id: string;
  explain(on: boolean): string;
  setFailed: string;
  oldDaemon: string;
  read(): Promise<Result<View>>;
  write(on: boolean, key: string): Promise<Result<View>>;
};

function DefaultCard({ c, now }: { c: Card; now: number }) {
  const { writable } = useLive();
  const [view, setView] = useState<View | null>(null);
  const [note, setNote] = useState<Seg[] | null>(null);
  // The choice being sent shows until the answer; a refusal or failure reverts it (R6.2).
  const [pending, setPending] = useState<boolean | null>(null);
  useEffect(() => {
    void c.read().then((r) => {
      if (r.ok) setView(r.value);
      else setNote([gone(r.fail) ? c.oldDaemon : `Couldn't read the ${c.name} default.`]);
    });
  }, []);

  const set = async (on: boolean) => {
    if (!view || pending !== null || on === view.on) return;
    setPending(on);
    setNote(null);
    const key = newKey();
    const r = await retryOnce(() => c.write(on, key));
    setPending(null);
    if (r.ok) {
      setView(r.value);
      toast("success", `${c.name} default set to ${r.value.on ? "On" : "Off"}.`);
      return;
    }
    const f = r.fail;
    if (gone(f)) setNote([c.oldDaemon]);
    else if (f.type === "api" && "rule" in f.error.detail)
      setNote(ruleSegs(f.error.detail.rule, {}, f.error.message));
    else toast("error", c.setFailed);
  };

  const changed = view && changedText(view, now);
  const title = `${c.name} default`;
  return (
    <section class="px-sys__card" aria-labelledby={c.id}>
      <header class="px-sys__chead">
        <h2 id={c.id} class="px-sys__ctitle">
          {title}
        </h2>
      </header>
      {view && (
        <>
          <p class="px-sys__caption">{c.explain(view.on)}</p>
          <Radio
            label={title}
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
          <Segs segs={note} />
        </p>
      )}
    </section>
  );
}

const MERGE: Card = {
  name: "Auto Merge",
  id: "px-sys-merge",
  explain,
  setFailed: SET_FAILED,
  oldDaemon: OLD_DAEMON,
  read: autoMergeDefault,
  write: setAutoMergeDefault,
};
const APPROVE: Card = {
  name: "Auto Approve",
  id: "px-sys-approve",
  explain: approveExplain,
  setFailed: APPROVE_SET_FAILED,
  oldDaemon: APPROVE_OLD_DAEMON,
  read: autoApproveDefault,
  write: setAutoApproveDefault,
};

// Called, not rendered, so the hooks belong to the caller (the card tests call these directly).
export const AutoMergeDefault = ({ now = Date.now() }: { now?: number }) =>
  DefaultCard({ c: MERGE, now });
export const AutoApproveDefault = ({ now = Date.now() }: { now?: number }) =>
  DefaultCard({ c: APPROVE, now });
