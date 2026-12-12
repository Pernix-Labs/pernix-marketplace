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

export function loginError(f: Fail): string {
  if (f.type === "network" || f.type === "offline")
    return "Couldn't reach Pernix. Try to log in again.";
  if (f.type === "http") return "Couldn't log in. Try again.";
  const d = f.error.detail;
  if ("bad-request" in d && d["bad-request"].field === "login")
    return "That is not a valid GitHub account name.";
  if ("unavailable" in d) return "This repo is still opening. Try again in a moment.";
  if ("store" in d) return `Couldn't open this repo (${d.store.code}). Try to log in again.`;
  return "Couldn't log in. Try again.";
}

export function RepoState({
  r,
  c,
  logins,
  onDone,
}: {
  r: RepoRow;
  c: RepoCells;
  logins: string[];
  onDone(): void;
}) {
  const { writable } = useLive();
  const mobile = useMobile();
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  // null: nothing chosen yet. One known account is shown preselected; several are never guessed.
  const [pick, setPick] = useState<string | null>(null);
  const [text, setText] = useState("");
  const [asking, setAsking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [tried, setTried] = useState(false);
  const [sent, setSent] = useState(false);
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
  // A failed login can leave the repo unreadable; the action stays so it can be used again.
  const action = needs ? !sent : tried && unreadable;
  const choice = pick ?? (logins.length > 1 ? null : (logins[0] ?? OTHER));
  const login = (choice === OTHER ? text : (choice ?? "")).trim();
  const size = mobile ? "touch" : "md";

  const open = () => {
    setError(null);
    dialog.load().then(
      (m) => {
        setMod(m);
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
    setTried(true);
    if (res.ok) {
      focusWord.current = true;
      setSent(true);
    } else setError(loginError(res.fail));
    setAsking(false);
    onDone();
  };

  return (
    <>
      <div ref={word} tabindex={-1}>
        <State w={(sent && needs) || opening(r) ? OPENING : c.state} />
      </div>
      {c.state.detail && !needs && <span class="px-sys__sub">{c.state.detail}</span>}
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
              ...logins.map((l) => ({ value: l, label: l })),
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
