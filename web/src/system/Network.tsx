import { useEffect, useRef, useState } from "preact/hooks";
import type { ListenEntry, ListenView, PairLink } from "../api";
import type { Fail, Result } from "../client/http";
import { newKey } from "../client/key";
import { addListen, listen, pair, removeListen } from "../client/listen";
import { useLive } from "../live";
import { Button } from "../ui/Button";
import { Checkbox } from "../ui/Checkbox";
import { CodeBlock } from "../ui/CodeBlock";
import { Select } from "../ui/Select";
import { TextField } from "../ui/TextField";
import { toast } from "../ui/toasts";
import { STATE_TEXT, tailscaleCandidate } from "./net";
import { Qr } from "./Qr";

export const WARNING =
  "Traffic on this network is not encrypted. Anyone on the same Wi-Fi could read it and take over your session.";
export const ALLOW = "Allow unencrypted connections on this address";
export const NEED_ADDR = "Pick or type an address";
export const NEED_TICK = "Tick the box to allow unencrypted connections";
export const FROM_DESK = "Change network access from the computer running Pernix.";
export const OLD_DAEMON = "Update pernixd to change network access";
export const FAILED = "Couldn't change network access. Try again.";
const CUSTOM = "custom";

const host = (e: ListenEntry) => e.url.replace(/^http:\/\//, "");
const failText = (f: Fail) => (f.type === "api" ? f.error.message : FAILED);

type Panel = { addr: string; link: PairLink | null; error: string | null; expired?: boolean };

export function Network({ mobile, tick }: { mobile: boolean; tick: unknown }) {
  const { writable } = useLive();
  const [view, setView] = useState<ListenView | null>(null);
  const [note, setNote] = useState<string | null>(null);
  const [pick, setPick] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [ticked, setTicked] = useState<string | null>(null);
  // `at` is the row a refused Remove belongs to, "" for the add form.
  const [refusal, setRefusal] = useState<{ at: string; text: string } | null>(null);
  const [busy, setBusy] = useState(false);
  const [panel, setPanel] = useState<Panel | null>(null);
  const expiry = useRef<ReturnType<typeof setTimeout>>(undefined);
  const minted = useRef(0);
  // The pair panel lives only while its row is serving.
  const show = (v: ListenView) => {
    setView(v);
    setPanel((p) =>
      p && v.addrs.some((e) => e.addr === p.addr && e.state === "serving") ? p : null,
    );
  };
  useEffect(() => {
    void listen().then((r) => {
      if (r.ok) {
        show(r.value);
        setNote(null);
      } else
        setNote(
          r.fail.type === "http" || (r.fail.type === "api" && r.fail.status === 404)
            ? OLD_DAEMON
            : "Couldn't read network access.",
        );
    });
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
  const add = async () => {
    if (reason || busy) return;
    if (await write((k) => addListen(addr, allow, k))) {
      setPick(null);
      setText("");
      setTicked(null);
    }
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
  const choose = (v: string) => {
    setPick(v);
    setRefusal(null);
  };

  const desk = view?.desk === true;
  return (
    <section class="px-sys__card" aria-labelledby="px-sys-net">
      <header class="px-sys__chead">
        <h2 id="px-sys-net" class="px-sys__ctitle">
          Network access
        </h2>
      </header>
      {view && (
        <>
          <ul class="px-sys__net">
            <li>
              <span class="px-sys__mono">{view.loopback}</span>
              <span class="px-sys__sub">always on</span>
            </li>
            {view.addrs.map((e) => (
              <li key={e.addr}>
                <span class="px-sys__mono">{e.iface ? `${e.iface} — ${host(e)}` : host(e)}</span>
                {e.state !== "serving" && <span class="px-sys__sub">{STATE_TEXT[e.state]}</span>}
                {e.allowUnencrypted && (
                  <span class="px-sys__sub">Unencrypted connections allowed</span>
                )}
                {desk && (
                  <span class="px-sys__netact">
                    {e.state === "serving" && (
                      <Button size={bsize} disabled={!writable} onClick={() => void mint(e.addr)}>
                        Pair a device
                      </Button>
                    )}
                    <Button
                      size={bsize}
                      aria-label={`Remove ${e.addr}`}
                      disabled={!writable || busy}
                      onClick={() => write((k) => removeListen(e.addr, k), e.addr)}
                    >
                      Remove
                    </Button>
                  </span>
                )}
                {refusal?.at === e.addr && (
                  <p class="px-sys__hint" role="alert">
                    {refusal.text}
                  </p>
                )}
                {desk && panel?.addr === e.addr && (
                  <div class="px-sys__pair">
                    {panel.error && (
                      <p class="px-sys__hint" role="alert">
                        {panel.error}
                      </p>
                    )}
                    {panel.expired && <p class="px-sys__caption">Link expired</p>}
                    {panel.link && !panel.expired && (
                      <>
                        <CodeBlock>{panel.link.url}</CodeBlock>
                        <Qr rows={panel.link.qr} />
                        <p class="px-sys__caption">Works once, for 60 seconds</p>
                      </>
                    )}
                    <span class="px-sys__netact">
                      {panel.link && !panel.expired && (
                        <Button
                          size={bsize}
                          onClick={() =>
                            panel.link &&
                            Promise.resolve()
                              .then(() => navigator.clipboard.writeText(panel.link?.url ?? ""))
                              .then(
                                () => toast("success", "Link copied."),
                                () => toast("error", "Couldn't copy the link."),
                              )
                          }
                        >
                          Copy link
                        </Button>
                      )}
                      <Button size={bsize} disabled={!writable} onClick={() => void mint(e.addr)}>
                        New link
                      </Button>
                      <Button size={bsize} onClick={() => setPanel(null)}>
                        Close
                      </Button>
                    </span>
                  </div>
                )}
              </li>
            ))}
          </ul>
          {desk ? (
            <div class="px-sys__netadd">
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
                  <p class="px-sys__hint">{WARNING}</p>
                  <Checkbox
                    label={ALLOW}
                    checked={allow}
                    onChange={(on) => setTicked(on ? addr : null)}
                  />
                </>
              )}
              {refusal?.at === "" && (
                <p class="px-sys__hint" role="alert">
                  {refusal.text}
                </p>
              )}
              <div class="px-sys__limitact">
                <Button size={size} disabled={!writable || !!reason || busy} onClick={add}>
                  Add
                </Button>
                {reason && <p class="px-sys__hint">{reason}</p>}
              </div>
            </div>
          ) : (
            <p class="px-sys__hint">{FROM_DESK}</p>
          )}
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
