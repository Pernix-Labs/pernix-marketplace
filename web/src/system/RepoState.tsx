import { useLayoutEffect, useRef, useState } from "preact/hooks";
import type { RepoRow } from "../api";
import type { Fail } from "../client/http";
import { newKey } from "../client/key";
import { login as bindLogin } from "../client/login";
import { useLive } from "../live";
import { loader } from "../pages/lazy";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Radio } from "../ui/Radio";
import { TextField } from "../ui/TextField";
import { type RepoCells, retryOnce, type Word } from "./model";

const dialog = loader(() => import("../item/ConfirmDialog"));
const OTHER = "";
const OPENING: Word = { word: "Opening…", tone: "info" };
const PUSHES =
  "If this account owns the repo on GitHub, Pernix may push its data branch, named pernix, to that repo.";

/** A repo waiting for its first fetch: the wire says `local-commits-only`, with a login, no fetch and no items. Page only; Copy report keeps the wire state. */
export const opening = (r: RepoRow) =>
  r.state === "local-commits-only" && r.login !== null && r.lastFetch === null && r.items === 0;

export const State = ({ w }: { w: Word }) => (
  <span class={`px-sys__word px-sys__word--${w.tone}`}>{w.word}</span>
);

function closedText(reason: string): string {
  if (reason.includes("first fetch pending"))
    return "This repo is still opening. Try again in a moment.";
  if (reason.includes("needs a login")) return "This repo needs a login.";
  if (reason.includes("not a git checkout"))
    return "This folder is not a git checkout, so Pernix does not open it.";
  if (reason.includes("cannot be read")) return "This repo cannot be read.";
  return "This repo is not open.";
}

export function loginError(f: Fail): string {
  if (f.type === "network" || f.type === "offline")
    return "Couldn't reach Pernix. Try to log in again.";
  if (f.type === "http") return "Couldn't log in. Try again.";
  const d = f.error.detail;
  if ("bad-request" in d && d["bad-request"].field === "login")
    return "That is not a valid GitHub account name.";
  if ("unavailable" in d) return closedText(d.unavailable.reason);
  if ("store" in d) return "Couldn't open this repo. The reason is shown above.";
  return "Couldn't log in. Try again.";
}

export function RepoState({
  r,
  c,
  logins,
  onDone,
  onRetry,
}: {
  r: RepoRow;
  c: RepoCells;
  logins: string[];
  onDone(): void;
  onRetry(): void;
}) {
  const { writable } = useLive();
  const mobile = useMobile();
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  // The accounts as the dialog opened: a later status must not change what it shows or sends.
  const [offer, setOffer] = useState<string[]>([]);
  // null: nothing chosen yet. One known account is shown preselected; several are never guessed.
  const [pick, setPick] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [tried, setTried] = useState(false);
  // The row a login succeeded from, until a newer status has the login.
  const [sent, setSent] = useState<RepoRow | null>(null);
  const last = useRef(r);
  last.current = r;
  const [error, setError] = useState<string | null>(null);
  const word = useRef<HTMLDivElement>(null);
  const focusWord = useRef(false);
  useLayoutEffect(() => {
    if (asking || !focusWord.current) return;
    focusWord.current = false;
    word.current?.focus();
  }, [asking]);

  const needs = r.state === "needs-login";
  const unreadable = typeof r.state === "object" && "unreadable" in r.state;
  const waits = sent !== null && (needs || (unreadable && r === sent));
  // Cleared, or a repo that needs a login again later would read "Opening…" with no action.
  if (sent && !waits) setSent(null);
  // Only when the row changes: a login can fail before the status that shows what it left.
  useLayoutEffect(() => {
    if (needs || unreadable) return;
    setTried(false);
    setError(null);
  }, [r]);
  // A failed login can leave the repo unreadable; the action stays so it can be used again.
  const action = !waits && (needs || (tried && unreadable));
  const choice = pick ?? (offer.length > 1 ? null : (offer[0] ?? OTHER));
  const login = (choice === OTHER ? text : (choice ?? "")).trim();
  const size = mobile ? "touch" : "md";

  const open = () => {
    setError(null);
    dialog.load().then(
      (m) => {
        setMod(m);
        setOffer(logins);
        if (pick && !logins.includes(pick)) setPick(null);
        setAsking(true);
      },
      () => setError("Couldn't open."),
    );
  };
  const send = async () => {
    if (busy || !login) return;
    setBusy(true);
    const key = newKey();
    const res = await retryOnce(() => bindLogin({ repo: r.repo, login }, key));
    setBusy(false);
    setTried(!res.ok);
    if (res.ok) {
      focusWord.current = true;
      setSent(last.current);
    } else setError(loginError(res.fail));
    setAsking(false);
    onDone();
  };

  return (
    <>
      <div ref={word} tabindex={-1}>
        <State w={waits || opening(r) ? OPENING : c.state} />
      </div>
      {c.state.detail && !needs && !waits && <span class="px-sys__sub">{c.state.detail}</span>}
      {unreadable && !waits && (
        <div class="px-sys__login">
          <Button
            size={mobile ? "touch" : "sm"}
            aria-label={`Try again to read ${r.name}`}
            disabled={!writable}
            onClick={onRetry}
          >
            Try again
          </Button>
        </div>
      )}
      {c.state.command && <code class="px-sys__mono px-sys__sub">{c.state.command}</code>}
      {action && (
        <div class="px-sys__login">
          {error && (
            <p class="px-sys__hint" role="alert">
              {error}
            </p>
          )}
          <Button
            size={mobile ? "touch" : "sm"}
            aria-label={`Log in to ${r.name}`}
            disabled={!writable}
            onClick={open}
          >
            Log in
          </Button>
        </div>
      )}
      {c.ci && <span class="px-sys__sub">{c.ci}</span>}
      {mod && asking && (
        <mod.Confirm
          title={`Log in to ${r.name}`}
          body={PUSHES}
          confirm="Log in"
          busyLabel="Logging in…"
          tone="primary"
          blocked={!login}
          busy={busy}
          error={null}
          onConfirm={send}
          onClose={() => !busy && setAsking(false)}
        >
          <Radio
            label="GitHub account"
            options={[
              ...offer.map((l) => ({ value: l, label: l })),
              { value: OTHER, label: "Another account" },
            ]}
            value={choice}
            onChange={setPick}
          />
          {choice === OTHER && (
            <TextField
              label="GitHub account name"
              size={size}
              value={text}
              autocapitalize="none"
              autocomplete="off"
              spellcheck={false}
              onInput={(e) => setText(e.currentTarget.value)}
            />
          )}
        </mod.Confirm>
      )}
    </>
  );
}
