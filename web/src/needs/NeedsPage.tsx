import "./needs.css";
import { useEffect, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { AgentWait, Category, ItemType } from "../api";
import { ago } from "../assign/model";
import { waitText } from "../board/Card";
import { LineIcon } from "../board/glyphs";
import { useLive } from "../live";
import { loader, takeSkeletonFocus } from "../pages/lazy";
import { Link } from "../router";
import {
  categoryLabel,
  flagLabel,
  NOT_SET,
  repoLabel,
  statusText,
  typeLabel,
} from "../text/labels";
import { RECONNECT } from "../threads/title";
import { age, useNow } from "../time";
import { AgentTag, Assignee } from "../ui/Assignee";
import { Banner } from "../ui/Banner";
import { Button } from "../ui/Button";
import { Copyable } from "../ui/Copyable";
import { CountBadge } from "../ui/CountBadge";
import { EmptyState } from "../ui/EmptyState";
import { FlagChip, waitHref } from "../ui/FlagChip";
import { Icon } from "../ui/Icon";
import { useMobile } from "../ui/media";
import { StatusChip } from "../ui/StatusChip";
import { TermLink } from "../ui/TermLink";
import { Toast, ToastHost } from "../ui/Toast";
import { expire } from "../ui/toasts";
import { type Sent, sendAll, UNDO_MS, type Undo, undoable } from "./bulk";
import { MessagesSection, News, useMessageQuestions } from "./Messages";
import { needsGroups, type Row } from "./model";
import { TITLES } from "./waits";

const dialog = loader(() => import("../item/ConfirmDialog"));

const merges = (n: number) => `${n} merge${n === 1 ? "" : "s"}`;

type Note = { tone: "success" | "error"; text: string; undo?: Undo; retry?: string[] };
type Failed = { n: number; lines: { id: string; error: string }[] };

function WaitLine({ w }: { w: AgentWait }) {
  return (
    <span class="px-needs__wait">
      {waitText(w)}
      <AgentTag who={{ agent: w.agent, model: w.model }} size="sm" state="blocked" />
      <TermLink handle={w.terminal} />
    </span>
  );
}

/** The item's type or category: its mark and word, as on the board cards; no mark when empty. */
function Kind(p: { name?: ItemType | Category; text: string }) {
  return (
    <span class="px-needs__kind">
      {p.name && <LineIcon name={p.name} />}
      {p.text}
    </span>
  );
}

function Check(p: {
  label: string;
  checked: boolean;
  mixed?: boolean;
  disabled?: boolean;
  onChange(on: boolean): void;
}) {
  return (
    <label class="px-check">
      <input
        type="checkbox"
        class="px-sr-only"
        ref={(el) => {
          if (el) el.indeterminate = !!p.mixed;
        }}
        checked={p.checked}
        disabled={p.disabled}
        onChange={(e) => p.onChange(e.currentTarget.checked)}
      />
      <span class="px-check__box" aria-hidden="true">
        <Icon name="check" />
      </span>
      <span class="px-sr-only">{p.label}</span>
    </label>
  );
}

export function NeedsPage() {
  const { board, writable, system } = useLive();
  const questions = useMessageQuestions();
  const read = questions.data;
  const mobile = useMobile();
  const now = useNow();
  const h1 = useRef<HTMLHeadingElement>(null);
  const [sel, setSel] = useState<ReadonlySet<string>>(new Set());
  const seeded = useRef(false);
  const [mod, setMod] = useState<typeof import("../item/ConfirmDialog") | null>(null);
  const [confirming, setConfirming] = useState(false);
  const [lost, setLost] = useState(false);
  const [busy, setBusy] = useState(false);
  const [failed, setFailed] = useState<Failed | null>(null);
  const [note, setNote] = useState<Note | null>(null);
  const focusH1 = useRef(false);
  useLayoutEffect(() => {
    if (takeSkeletonFocus()) h1.current?.focus({ preventScroll: true });
  }, []);
  // R14.3: runs after the dialog's unmount restore, whose opener a success disables or removes.
  useLayoutEffect(() => {
    if (confirming || !focusH1.current) return;
    focusH1.current = false;
    h1.current?.focus();
  }, [confirming]);
  useEffect(
    () => (note && !note.undo && !note.retry ? expire(UNDO_MS, () => setNote(null)) : undefined),
    [note],
  );
  useEffect(() => () => note?.undo?.close(), [note]);

  const groups = board ? needsGroups(board.entries) : [];
  const mergeRows = groups.find((g) => g.group === "merge")?.rows ?? [];
  const selectable = mergeRows.filter((r) => r.entry.writable);
  // DV7: every merge row of the first data starts selected; later arrivals start unselected.
  if (board && !seeded.current) {
    seeded.current = true;
    if (selectable.length) setSel(new Set(selectable.map((r) => r.entry.id)));
  }
  const chosen = selectable.filter((r) => sel.has(r.entry.id));
  const total = groups.reduce((n, g) => n + g.rows.length, 0) + (board?.messageQuestions ?? 0);
  const size = mobile ? "touch" : "md";

  const toggle = (ids: string[], on: boolean) => {
    const next = new Set(sel);
    for (const id of ids) {
      if (on) next.add(id);
      else next.delete(id);
    }
    setSel(next);
  };

  const approve = async () => {
    const ids = chosen.map((r) => r.entry.id);
    setBusy(true);
    const out = await sendAll(ids, "grant-merge");
    const ok = out.filter((o) => o.ok).map((o) => o.id);
    focusH1.current = ok.length > 0;
    setBusy(false);
    setConfirming(false);
    const bad = out.filter((o): o is Extract<Sent, { ok: false }> => !o.ok);
    toggle(ok, false);
    setFailed(
      bad.length ? { n: ids.length, lines: bad.map((o) => ({ id: o.id, error: o.error })) } : null,
    );
    if (!ok.length) return setNote(null);
    const n: Note = {
      tone: "success",
      text: `${merges(ok.length)} approved. The foreman merges: checks are green.`,
    };
    n.undo = undoable(ok, () => setNote((c) => (c === n ? null : c)));
    setNote(n);
  };

  const revoke = async (run: Promise<Sent[]>) => {
    const bad = (await run).filter((o) => !o.ok).map((o) => o.id);
    setNote(
      bad.length
        ? { tone: "error", text: `Couldn't take back ${bad.join(", ")}.`, retry: bad }
        : { tone: "success", text: "Merge approvals taken back." },
    );
  };
  const undo = () => {
    const run = note?.undo?.undo();
    if (run) void revoke(run);
  };

  // DS1: the dialog chunk loads on the gesture; a failed load keeps the gesture for Retry.
  const ask = () => {
    setLost(false);
    dialog.load().then(
      (m) => {
        setMod(m);
        setConfirming(true);
      },
      () => setLost(true),
    );
  };

  const approveBtn = (
    <Button
      variant="primary"
      size={size}
      class="px-needs__approve"
      disabled={!writable || chosen.length === 0}
      onClick={ask}
      onPointerEnter={dialog.prefetch}
      onFocus={dialog.prefetch}
    >
      {`Approve ${merges(chosen.length)}`}
    </Button>
  );

  const rowCheck = (r: Row) => (
    <Check
      label={`Select ${r.entry.id}`}
      checked={sel.has(r.entry.id)}
      disabled={!r.entry.writable}
      onChange={(on) => toggle([r.entry.id], on)}
    />
  );
  const meta = (r: Row) => [
    <Kind key="t" name={r.entry.type} text={typeLabel(r.entry.type)} />,
    <Kind
      key="c"
      name={r.entry.category}
      text={r.entry.category ? categoryLabel(r.entry.category) : NOT_SET}
    />,
    <StatusChip
      key="s"
      status={r.entry.status}
      label={statusText(r.entry.status, r.entry.outcome)}
    />,
    <Assignee key="a" assignee={r.entry.assignee} live={r.entry.liveness} />,
    <FlagChip
      key="f"
      kind="waiting-human"
      label={flagLabel("waiting-human")}
      age={age(r.flag.raisedAt, now)}
      href={waitHref(r.entry.id, r.entry.flags)}
    />,
  ];
  const item = (r: Row) => (
    <>
      <Copyable text={r.entry.id}>
        <Link class="px-needs__id px-needs__idlink" href={r.href}>
          {r.entry.id}
        </Link>
      </Copyable>
      <Link class="px-needs__item" href={r.href}>
        <span class="px-needs__title">{r.entry.title}</span>
      </Link>
    </>
  );

  return (
    <div class="px-needs">
      <header class="px-needs__head">
        <div class="px-needs__titlebar">
          <h1 ref={h1} class="px-page__title" tabindex={-1}>
            Needs you
          </h1>
          {total > 0 && <CountBadge tone="alert" count={total} />}
        </div>
        <p class="px-needs__sub">Everything waiting on you.</p>
      </header>
      <News />
      {questions.failed && (
        <Banner
          tone="error"
          role="alert"
          title="Couldn't load messages to the foreman."
          size={mobile ? "mobile" : "desktop"}
          action={
            <Button variant="secondary" size={size} onClick={questions.reread}>
              Retry
            </Button>
          }
        />
      )}
      {read && read.messages.length > 0 && <MessagesSection data={read} now={now} />}
      {/* Only once the messages are read: before that a question may still be waiting. */}
      {board && (read || questions.failed) && total === 0 && !read?.messages.length && (
        <EmptyState
          icon="inbox"
          size={mobile ? "mobile" : "page"}
          title="Nothing needs you"
          action={
            <Link href="/board" class={`px-btn px-btn--ghost px-btn--${size}`}>
              Open the board
            </Link>
          }
        >
          Approvals, thread turns and merges that wait on you land here.
        </EmptyState>
      )}
      {groups.map(({ group: g, rows }) => {
        const merge = g === "merge";
        const [title, desc] = TITLES[g];
        const all = chosen.length === selectable.length && chosen.length > 0;
        return (
          <section key={g} class="px-needs__group" aria-labelledby={`px-needs-${g}`}>
            <div class="px-needs__gh">
              <div>
                <h2 id={`px-needs-${g}`} class="px-needs__gtitle">
                  {title} <span class="px-needs__count">{rows.length}</span>
                </h2>
                <p class="px-needs__gdesc">{desc}</p>
              </div>
              {merge && !mobile && approveBtn}
            </div>
            {merge && lost && (
              <Banner
                tone="error"
                role="alert"
                title="Couldn't open."
                size={mobile ? "mobile" : "desktop"}
                action={
                  <Button variant="secondary" size={size} onClick={ask}>
                    Retry
                  </Button>
                }
              />
            )}
            {merge && failed && (
              <div class="px-needs__fail" role="alert">
                <p class="px-needs__failtitle">{`${failed.lines.length} of ${merges(failed.n)} not approved`}</p>
                {failed.lines.map((l) => (
                  <p key={l.id}>
                    <Copyable text={l.id}>{l.id}</Copyable>: {l.error}
                  </p>
                ))}
              </div>
            )}
            {mobile ? (
              <ul class="px-needs__list">
                {rows.map((r) => (
                  <li key={r.entry.id} class="px-needs__li">
                    {merge && rowCheck(r)}
                    <div class="px-needs__body">
                      {item(r)}
                      <span class="px-needs__meta">{meta(r)}</span>
                      {r.wait && <WaitLine w={r.wait} />}
                    </div>
                  </li>
                ))}
              </ul>
            ) : (
              <div class="px-needs__scroll">
                <table class="px-needs__table">
                  <thead>
                    <tr>
                      {merge && (
                        <th class="px-needs__sel">
                          <Check
                            label="Select all merges"
                            checked={all}
                            mixed={chosen.length > 0 && !all}
                            disabled={selectable.length === 0}
                            onChange={(on) =>
                              toggle(
                                selectable.map((r) => r.entry.id),
                                on,
                              )
                            }
                          />
                        </th>
                      )}
                      <th>Id</th>
                      <th>Title</th>
                      <th>Repo</th>
                      <th>Type</th>
                      <th>Category</th>
                      <th>Status</th>
                      <th>Assignee</th>
                      <th>Flags</th>
                      <th class="px-needs__upd">Updated</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((r) => {
                      const [t, c, s, a, f] = meta(r);
                      const repo = repoLabel(r.entry.repo, system);
                      return (
                        <tr key={r.entry.id}>
                          {merge && <td class="px-needs__sel">{rowCheck(r)}</td>}
                          <td class="px-needs__id">
                            <Copyable text={r.entry.id}>{r.entry.id}</Copyable>
                          </td>
                          <td>
                            <Link class="px-needs__item" href={r.href}>
                              <span class="px-needs__title">{r.entry.title}</span>
                            </Link>
                            {r.wait && <WaitLine w={r.wait} />}
                          </td>
                          <td class="px-needs__rcell">
                            <span class="px-needs__repo" title={repo}>
                              {repo}
                            </span>
                          </td>
                          <td>{t}</td>
                          <td>{c}</td>
                          <td>{s}</td>
                          <td>{a}</td>
                          <td>{f}</td>
                          <td class="px-needs__upd">{ago(r.entry.statusSince, now)}</td>
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
            {merge && mobile && approveBtn}
            {merge && !writable && <p class="px-needs__hint">{RECONNECT}</p>}
          </section>
        );
      })}
      {mod && confirming && (
        <mod.Confirm
          title={`Approve ${merges(chosen.length)}?`}
          body="The foreman merges each PR: its checks are green."
          confirm={`Approve ${merges(chosen.length)}`}
          busyLabel="Approving…"
          tone="primary"
          busy={busy}
          error={null}
          onConfirm={approve}
          onClose={() => !busy && setConfirming(false)}
        >
          <ul class="px-needs__picked">
            {chosen.map((r) => (
              <li key={r.entry.id}>
                <Copyable text={r.entry.id}>
                  <span class="px-needs__id">{r.entry.id}</span>
                </Copyable>{" "}
                {r.entry.title}
              </li>
            ))}
          </ul>
          <p class="px-needs__note">
            Your permission is recorded in each item's history. Undo stays open for 5 s.
          </p>
        </mod.Confirm>
      )}
      {note?.retry && (
        <div class="px-toasts" role="alert">
          <Toast
            tone="error"
            action={
              <Button
                variant="ghost"
                size="sm"
                disabled={!writable}
                onClick={() => note.retry && revoke(sendAll(note.retry, "revoke-merge"))}
              >
                Retry
              </Button>
            }
          >
            {note.text}
          </Toast>
        </div>
      )}
      <ToastHost>
        {note && !note.retry && (
          <Toast
            tone={note.tone}
            action={
              note.undo && (
                <Button variant="ghost" size="sm" disabled={!writable} onClick={undo}>
                  Undo
                </Button>
              )
            }
          >
            {note.text}
          </Toast>
        )}
      </ToastHost>
    </div>
  );
}
