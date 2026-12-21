import "./network.css";
import { useEffect, useRef, useState } from "preact/hooks";
import type { ListenEntry, ListenView, PairLink } from "../api";
import type { Fail, Result } from "../client/http";
import { newKey } from "../client/key";
import { addListen, listen, pair, removeListen } from "../client/listen";
import { useLive } from "../live";
import { loader } from "../pages/lazy";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { CodeBlock } from "../ui/CodeBlock";
import { copyText } from "../ui/copy";
import { open } from "../ui/Dialog";
import { Icon } from "../ui/Icon";
import { Select } from "../ui/Select";
import { Skeleton } from "../ui/Skeleton";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { STATE_TEXT, tailscaleCandidate } from "./net";
import { Qr } from "./Qr";
import { Group, Line, Row } from "./Row";

const dialog = loader(() => import("../item/ConfirmDialog"));

export const WARNING =
  "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session.";
export const ALLOW = "Allow unencrypted connections on this address";
export const NEED_ADDR = "Pick or type an address";
export const NEED_TICK = "Tick the box to allow unencrypted connections";
export const FROM_DESK = "Change this on the computer running Pernix.";
export const OLD_DAEMON = "Update pernixd to change network access";
export const FAILED = "Couldn't change network access. Try again.";
const HELP = "The addresses where you can open Pernix, on this computer and on other devices.";
const HELP_OTHER = "The addresses where you can open Pernix.";
const LOAD_FAILED = "Can't load network access.";
const OPEN_FAILED = "Couldn't open. Try again.";
const CUSTOM = "custom";

const host = (e: ListenEntry) => e.url.replace(/^http:\/\//, "");
const failText = (f: Fail) => (f.type === "api" ? f.error.message : FAILED);

type Panel = { addr: string; link: PairLink | null; error: string | null; expired?: boolean };

export function Network({
  mobile,
  tick,
  onRead,
}: {
  mobile: boolean;
  tick: unknown;
  onRead?: () => void;
}) {
  const { writable } = useLive();
  const [view, setView] = useState<ListenView | null>(null);
  const [note, setNote] = useState<{ text: string; retry: boolean } | null>(null);
  const [pick, setPick] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [ticked, setTicked] = useState<string | null>(null);
  // `at` is "" for the add form, "remove" for the confirmation.
  const [refusal, setRefusal] = useState<{ at: string; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [panel, setPanel] = useState<Panel | null>(null);
  const [adding, setAdding] = useState(false);
  const [ask, setAsk] = useState<string | null>(null);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [openFail, setOpenFail] = useState<string | null>(null);
  const [focus, setFocus] = useState<{ sel: string } | null>(null);
  const expiry = useRef<ReturnType<typeof setTimeout>>(undefined);
  const minted = useRef(0);
  // The pair panel lives only while its row is serving.
  const show = (v: ListenView) => {
    setView(v);
    setPanel((p) =>
      p && v.addrs.some((e) => e.addr === p.addr && e.state === "serving") ? p : null,
    );
  };
  const read = () =>
    listen().then((r) => {
      if (r.ok) {
        show(r.value);
        setNote(null);
      } else
        setNote(
          r.fail.type === "http" || (r.fail.type === "api" && r.fail.status === 404)
            ? { text: OLD_DAEMON, retry: false }
            : { text: LOAD_FAILED, retry: true },
        );
      onRead?.();
    });
  useEffect(() => {
    void read();
  }, [tick]);
  useEffect(() => () => clearTimeout(expiry.current), []);

  const size = mobile ? "touch" : "md";
  const bsize = mobile ? "touch" : "sm";
  const addr = (pick === CUSTOM ? text : (pick ?? "")).trim();
  const warn = addr !== "" && !tailscaleCandidate(addr, view?.candidates ?? []);
  const allow = warn && ticked === addr;
  const reason = !addr ? NEED_ADDR : warn && !allow ? NEED_TICK : null;

  const write = async (send: (key: string) => Promise<Result<ListenView>>, at = "") => {
    setBusy(true);
    setRefusal(null);
    const r = await send(newKey());
    setBusy(false);
    if (!r.ok) {
      setRefusal({ at, text: failText(r.fail) });
      return false;
    }
    show(r.value);
    return true;
  };
  const leave = () => {
    setAdding(false);
    setPick(null);
    setText("");
    setTicked(null);
    setRefusal(null);
    setFocus({ sel: "[data-add]" });
  };
  const add = async () => {
    if (reason || busy) return;
    if (await write((k) => addListen(addr, allow, k))) leave();
  };
  const openForm = () => {
    setAdding(true);
    setFocus({ sel: ".px-select" });
  };
  // A menu above the form takes this Escape, so only the menu closes.
  const onFormKey = (e: KeyboardEvent) => {
    if (e.key === "Escape" && !busy && open.length === 0) leave();
  };
  const askRemove = (a: string) =>
    dialog.load().then(
      (m) => {
        setOpenFail(null);
        setMod(m);
        setAsk(a);
      },
      () => setOpenFail(a),
    );
  const drop = async (a: string) => {
    if (await write((k) => removeListen(a, k), "remove")) {
      setAsk(null);
      setFocus({ sel: "[data-add]" });
    }
  };
  const cancelRemove = (a: string) => {
    setAsk(null);
    setRefusal(null);
    setFocus({ sel: `[data-remove="${a}"]` });
  };
  const mint = async (a: string) => {
    setPanel({ addr: a, link: null, error: null });
    const n = ++minted.current;
    const r = await pair(a, newKey());
    if (n !== minted.current) return; // a newer Pair or New link owns the panel
    const next = r.ok
      ? { addr: a, link: r.value, error: null }
      : { addr: a, link: null, error: failText(r.fail) };
    // The row may have left serving while pair() was in flight.
    setPanel((p) => (p?.addr === a ? next : p));
    clearTimeout(expiry.current);
    if (r.ok)
      expiry.current = setTimeout(
        () => setPanel((p) => (p?.link === r.value ? { ...p, expired: true } : p)),
        r.value.expiresAt - Date.now(),
      );
  };
  const closePanel = (a: string) => {
    setPanel(null);
    setFocus({ sel: `[data-pair="${a}"]` });
  };
  const choose = (v: string) => {
    setPick(v);
    setRefusal(null);
  };

  const desk = view?.desk === true;
  const addrRow = (e: ListenEntry) => (
    <Row
      key={e.addr}
      name={e.iface || <span class="px-set__mono">{host(e)}</span>}
      help={e.iface && <span class="px-set__mono">{host(e)}</span>}
      control={
        <span class="px-set__netact">
          {e.allowUnencrypted && <span class="px-set__caution">Not encrypted</span>}
          {desk && e.state === "serving" && (
            <Button
              size={bsize}
              data-pair={e.addr}
              aria-label={`Pair a device with ${e.addr}`}
              disabled={!writable}
              onClick={() => void mint(e.addr)}
            >
              Pair a device
            </Button>
          )}
          {desk && (
            <Button
              size={bsize}
              variant="ghost"
              data-remove={e.addr}
              aria-label={`Remove ${e.addr}`}
              disabled={!writable || busy}
              onClick={() => void askRemove(e.addr)}
            >
              Remove
            </Button>
          )}
        </span>
      }
    >
      {e.state !== "serving" && <p class="px-set__help">{STATE_TEXT[e.state]}</p>}
      {openFail === e.addr && (
        <Line tone="error" alert>
          {OPEN_FAILED}
        </Line>
      )}
      {desk && panel?.addr === e.addr && (
        <div class="px-set__pair">
          {panel.error && (
            <Line tone="error" alert>
              {panel.error}
            </Line>
          )}
          {panel.expired && <p class="px-set__help">Link expired</p>}
          {panel.link && !panel.expired && <CodeBlock>{panel.link.url}</CodeBlock>}
          <span class="px-set__netact">
            {panel.link && !panel.expired && (
              <Button
                variant="primary"
                size={bsize}
                aria-label={`Copy link for ${e.addr}`}
                onClick={() =>
                  panel.link &&
                  copyText(panel.link.url).then((ok) =>
                    ok
                      ? toast("success", "Link copied.")
                      : toast("error", "Couldn't copy the link."),
                  )
                }
              >
                Copy link
              </Button>
            )}
            <Button
              size={bsize}
              aria-label={`New link for ${e.addr}`}
              disabled={!writable}
              onClick={() => void mint(e.addr)}
            >
              New link
            </Button>
            <Button
              variant="ghost"
              size={bsize}
              aria-label={`Close link for ${e.addr}`}
              onClick={() => closePanel(e.addr)}
            >
              Close
            </Button>
          </span>
          {panel.link && !panel.expired && (
            <>
              <p class="px-set__help">Works once, for 60 seconds.</p>
              <Qr rows={panel.link.qr} />
            </>
          )}
        </div>
      )}
    </Row>
  );

  return (
    <Group
      id="px-set-net"
      title="Network access"
      help={view?.desk === false ? HELP_OTHER : HELP}
      busy={!view && !note}
      focus={focus}
    >
      <ul class="px-set__list">
        {view ? (
          <>
            <Row
              name={desk ? "This computer" : "Computer running Pernix"}
              help={<span class="px-set__mono">{view.loopback}</span>}
              control={<span class="px-set__word">Always on</span>}
            />
            {view.addrs.map(addrRow)}
            {desk && (
              <li class="px-set__add">
                {adding ? (
                  <form
                    aria-label="Add an address"
                    class="px-set__form"
                    onSubmit={(e) => e.preventDefault()}
                    onKeyDown={onFormKey}
                  >
                    <Select
                      label="Address"
                      size={size}
                      placeholder="Choose an address"
                      options={[
                        ...view.candidates.map((c) => ({
                          value: c.addr,
                          label: `${c.iface} — ${c.addr}`,
                        })),
                        { value: CUSTOM, label: "Custom address" },
                      ]}
                      value={pick}
                      onChange={choose}
                    />
                    {pick === CUSTOM && (
                      <TextField
                        label="Custom address"
                        size={size}
                        value={text}
                        placeholder="192.168.1.20"
                        onInput={(ev) => {
                          setText(ev.currentTarget.value);
                          setRefusal(null);
                        }}
                      />
                    )}
                    {warn && (
                      <>
                        <p class="px-set__help px-set__warn">
                          <Icon name="alert" />
                          {WARNING}
                        </p>
                        <Checkbox
                          label={ALLOW}
                          checked={allow}
                          onChange={(on) => setTicked(on ? addr : null)}
                        />
                      </>
                    )}
                    {refusal?.at === "" && (
                      <Line tone="error" alert>
                        {refusal.text}
                      </Line>
                    )}
                    {reason && <p class="px-set__help">{reason}</p>}
                    <span class="px-set__netact">
                      <Button
                        variant="primary"
                        size={bsize}
                        aria-label="Add address"
                        disabled={!writable || !!reason}
                        aria-busy={busy || undefined}
                        onClick={add}
                      >
                        Add
                      </Button>
                      <Button
                        variant="ghost"
                        size={bsize}
                        aria-label="Cancel adding an address"
                        disabled={busy}
                        onClick={leave}
                      >
                        Cancel
                      </Button>
                    </span>
                  </form>
                ) : (
                  <Button size={bsize} data-add disabled={!writable} onClick={openForm}>
                    Add an address
                  </Button>
                )}
              </li>
            )}
            {!desk && (
              <li class="px-set__lock">
                <Icon name="lock" />
                {FROM_DESK}
              </li>
            )}
          </>
        ) : (
          !note && (
            <>
              <Row name={<Skeleton />} control={<Skeleton />} />
              <Row name={<Skeleton />} control={<Skeleton />} />
            </>
          )
        )}
      </ul>
      {mod && ask && (
        <mod.Confirm
          title={`Remove ${ask}?`}
          body="Devices that use this address lose the connection."
          confirm="Remove"
          busyLabel="Removing…"
          tone="danger"
          busy={busy}
          error={refusal?.at === "remove" ? [refusal.text] : null}
          onConfirm={() => void drop(ask)}
          onClose={() => !busy && cancelRemove(ask)}
        />
      )}
      {note && (note.text === OLD_DAEMON || writable) && (
        <Line
          tone="error"
          alert
          actions={
            note.retry ? (
              <Button size={bsize} aria-label="Retry network access" onClick={() => void read()}>
                Retry
              </Button>
            ) : undefined
          }
        >
          {note.text}
        </Line>
      )}
    </Group>
  );
}
