import { useEffect, useRef, useState } from "preact/hooks";
import type { AutoMergeDefault as View } from "../api";
import type { Fail, Result } from "../client/http";
import {
  autoApproveDefault,
  autoMergeDefault,
  setAutoApproveDefault,
  setAutoMergeDefault,
} from "../client/settings";
import { useLive } from "../live";
import { Button } from "../ui/Button";
import { Skeleton } from "../ui/Skeleton";
import { Segs } from "../ui/TermLink";
import { Switch } from "../ui/Toggle";
import type { Got } from "./poll";
import { Line, Row } from "./Row";
import { failedText, useSave } from "./save";

export const OLD_DAEMON = "Update pernixd to set the Auto Merge default";
export const APPROVE_OLD_DAEMON = "Update pernixd to set the Auto Approve default";

const gone = (f: Fail) => "status" in f && f.status === 404;

type Card = {
  name: string;
  id: string;
  help: string;
  oldDaemon: string;
  read(): Promise<Result<View>>;
  write(on: boolean, key: string): Promise<Result<View>>;
};

const MERGE: Card = {
  name: "Auto Merge",
  id: "px-set-merge",
  help: "Pull requests the foreman approved merge without waiting for you.",
  oldDaemon: OLD_DAEMON,
  read: autoMergeDefault,
  write: setAutoMergeDefault,
};
const APPROVE: Card = {
  name: "Auto Approve",
  id: "px-set-approve",
  help: "The foreman approves requirements, design, test cases and tasks for you.",
  oldDaemon: APPROVE_OLD_DAEMON,
  read: autoApproveDefault,
  write: setAutoApproveDefault,
};

function DefaultRow({ c, mobile, tick }: { c: Card; mobile: boolean; tick: Got | null }) {
  const { writable } = useLive();
  const [view, setView] = useState<View | null>(null);
  const [failed, setFailed] = useState(false);
  const [old, setOld] = useState(false);
  const last = useRef(0);
  const btn = useRef<HTMLButtonElement>(null);
  // A read that began before a save ended is older than the save's answer, so it changes nothing (R3.12).
  const read = async () => {
    const n = ++last.current;
    const r = await c.read();
    if (n !== last.current || busy.current) return;
    if (r.ok) {
      setView(r.value);
      setFailed(false);
    } else if (gone(r.fail)) setOld(true);
    else if (!view) setFailed(true);
  };
  useEffect(() => {
    void read();
  }, [tick]);
  const [phase, , send, busy] = useSave<View, boolean>({
    write: c.write,
    read: c.read,
    of: (v) => v.on,
    refused: (f) => {
      if (!gone(f)) return null;
      setOld(true);
      return [c.oldDaemon];
    },
    ended: (v) => {
      last.current++;
      if (v) setView(v);
    },
  });

  const saving = phase?.k === "saving";
  const on = phase?.k === "saving" ? phase.v : view?.on;
  const saved = phase?.k === "saved" && phase.v === view?.on;
  const failure = phase?.k === "failed" && phase.v !== view?.on ? phase : null;
  const size = mobile ? "touch" : "md";
  const bsize = mobile ? "touch" : "sm";
  const helpId = `${c.id}-help`;
  const retry = () => {
    setFailed(false);
    void read();
  };

  const control = old ? undefined : on === undefined ? (
    failed && writable ? undefined : (
      <Skeleton />
    )
  ) : (
    <div class="px-set__switch">
      <span class="px-set__word" aria-hidden="true">
        {on ? "On" : "Off"}
      </span>
      <Switch
        btn={btn}
        labelledBy={c.id}
        describedBy={helpId}
        checked={on}
        disabled={!writable}
        readOnly={saving}
        size={size}
        onChange={(v) => void send(v)}
      />
    </div>
  );

  return (
    <Row
      id={c.id}
      name={c.name}
      help={c.help}
      helpId={helpId}
      mark={saving ? "saving" : saved ? "saved" : null}
      say={saving ? `${c.name}: Saving…` : saved ? `${c.name}: Saved` : ""}
      control={control}
    >
      {old && (
        <Line tone="error" alert name={c.name}>
          {c.oldDaemon}
        </Line>
      )}
      {!old && failed && !view && writable && (
        <Line
          tone="error"
          alert
          name={c.name}
          actions={
            <Button size={bsize} aria-label={`Retry ${c.name}`} onClick={retry}>
              Retry
            </Button>
          }
        >
          {`Can't load ${c.name}.`}
        </Line>
      )}
      {!old && failure && (
        <Line
          tone="error"
          alert
          name={c.name}
          actions={
            <Button
              size={bsize}
              disabled={!writable}
              aria-label={`Try again ${c.name}`}
              onClick={() => {
                void send(failure.v);
                btn.current?.focus();
              }}
            >
              Try again
            </Button>
          }
        >
          <Segs segs={failedText(failure, `${c.name} is still ${view?.on ? "on" : "off"}.`)} />
        </Line>
      )}
    </Row>
  );
}

// Called, not rendered, so the hooks belong to the caller (the tests call these directly).
export const AutoMergeDefault = (p: { mobile: boolean; tick: Got | null }) =>
  DefaultRow({ c: MERGE, ...p });
export const AutoApproveDefault = (p: { mobile: boolean; tick: Got | null }) =>
  DefaultRow({ c: APPROVE, ...p });
