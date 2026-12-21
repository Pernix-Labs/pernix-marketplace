import "./message.css";
import { useEffect, useId, useLayoutEffect, useRef, useState } from "preact/hooks";
import type { ForemanState, MessageKind, Messages, SystemStatus } from "../api";
import type { Upload } from "../attach/upload";
import { projectNames } from "../board/filters";
import { decode, lastQuery } from "../board/query";
import { call } from "../client/http";
import { newKey } from "../client/key";
import { MarkdownEditor } from "../editor/MarkdownEditor";
import { messageDialog } from "../form/lazy";
import { onResync, useLive } from "../live";
import { Link } from "../router";
import { useStore } from "../store";
import { RECONNECT } from "../threads/title";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { Segs } from "../ui/TermLink";
import { draftOf, drafts, edit, send } from "./draft";
import {
  CREATE_MANUALLY,
  MESSAGE,
  NOTICES,
  PROJECT,
  RETRY,
  SENDING,
  START_FOREMAN,
  SUBMIT,
  SUMMARIES,
  TITLES,
  UPLOAD_FAILED,
} from "./text";

type UploadMod = typeof import("../attach/upload");
let up: UploadMod | null = null;

const putUpload = (kind: MessageKind, u: Upload) =>
  edit(kind, { uploads: draftOf(kind).uploads.map((x) => (x.id === u.id ? u : x)) });

async function addFiles(kind: MessageKind, files: File[]) {
  const us: Upload[] = files.map((file) => ({ id: newKey(), file, state: "uploading" }));
  edit(kind, { uploads: [...draftOf(kind).uploads, ...us], error: undefined });
  try {
    up ??= await import("../attach/upload");
  } catch {
    const uploads = draftOf(kind).uploads.filter((u) => !us.includes(u));
    return edit(kind, { uploads, error: [UPLOAD_FAILED] });
  }
  const m = up;
  for (const u of us) void m.start(null, u.file, (x) => putUpload(kind, x), u.id);
}

function boardProject(system: SystemStatus | null): string | undefined {
  const { projects } = decode(lastQuery() ?? "").f;
  return projects.length === 1 ? projectNames(projects, system)[0] : undefined;
}

function useForeman(): ForemanState {
  const [state, setState] = useState<ForemanState>("running");
  useEffect(() => {
    let last = 0;
    const read = async () => {
      const mine = ++last;
      const r = await call<Messages>("GET", "/api/messages", { query: { open: "1" } });
      if (r.ok && mine === last) setState(r.value.foreman);
    };
    void read();
    addEventListener("px-message", read);
    const off = onResync(() => void read());
    return () => {
      last = -1;
      removeEventListener("px-message", read);
      off();
    };
  }, []);
  return state;
}

function useKeyboardRoom() {
  useLayoutEffect(() => {
    const v = window.visualViewport;
    if (!v) return;
    const css = document.documentElement.style;
    const resize = () => {
      // Pinch zoom shrinks the visual viewport too: the dialog keeps its size then.
      if (v.scale > 1.01) return;
      css.setProperty("--px-message-top", `${v.offsetTop}px`);
      css.setProperty("--px-message-height", `${v.height}px`);
    };
    resize();
    v.addEventListener("resize", resize);
    v.addEventListener("scroll", resize);
    return () => {
      v.removeEventListener("resize", resize);
      v.removeEventListener("scroll", resize);
      css.removeProperty("--px-message-top");
      css.removeProperty("--px-message-height");
    };
  }, []);
}

export function MessageDialog({ kind }: { kind: MessageKind }) {
  const d = useStore(drafts)[kind];
  const { writable, system } = useLive();
  const mobile = useMobile();
  const box = useRef<HTMLDivElement>(null);
  const go = useRef<HTMLButtonElement>(null);
  const alert = useRef<HTMLParagraphElement>(null);
  const hint = useId();
  const notice = NOTICES[useForeman()];
  useKeyboardRoom();
  // After the modal's own initial focus (child effects first), and again when a rotation swaps dialog and sheet.
  useLayoutEffect(() => box.current?.querySelector("textarea")?.focus(), [mobile]);
  useLayoutEffect(() => alert.current?.scrollIntoView({ block: "nearest" }), [d.error]);
  useLayoutEffect(() => {
    requestAnimationFrame(() => setTimeout(() => performance.mark("pernix:form-paint"), 0));
  }, []);

  const close = () => messageDialog.set(null);
  const ro = !!d.sent;
  const sending = d.state === "sending";
  const isNew = kind === "new-item";
  const project = d.sent ? d.sent.json.project : isNew ? boardProject(system) : undefined;
  const off = writable ? undefined : hint;
  const blocked = !d.body.trim() || d.uploads.some((u) => u.state !== "done");
  const submit = async (button: HTMLButtonElement) => {
    const had = document.activeElement === button;
    // Preact queues its render when the state is set, so the new state is in the DOM after this await.
    await send(kind, up ? d.uploads.map(up.toNew) : [], project);
    // The button is disabled during the send, which leaves focus on the body.
    const at = document.activeElement;
    if (!had || (at && at !== document.body && at !== button)) return;
    (button.disabled ? box.current?.querySelector("textarea") : button)?.focus();
  };
  return (
    <Overlay
      size="lg"
      title={TITLES[kind]}
      summary={SUMMARIES[kind]}
      onClose={close}
      footer={
        <div class="px-message__actions">
          {isNew && (
            <Link href="/items/new" class="px-message__link" onClick={close}>
              {CREATE_MANUALLY}
            </Link>
          )}
          {off && (
            <span id={hint} class="px-message__hint">
              {RECONNECT}
            </span>
          )}
          <Button
            ref={go}
            variant="primary"
            size={mobile ? "touch" : "md"}
            disabled={!writable || sending || (!ro && blocked)}
            aria-busy={sending || undefined}
            aria-describedby={off}
            onClick={(e) => void submit(e.currentTarget)}
          >
            {sending ? SENDING : ro ? RETRY : SUBMIT}
          </Button>
        </div>
      }
    >
      <div class="px-message" ref={box}>
        <div role="status" class="px-message__notice">
          {notice && (
            <>
              {notice}{" "}
              <Link href="/settings#start-a-foreman" class="px-message__link" onClick={close}>
                {START_FOREMAN}
              </Link>
            </>
          )}
        </div>
        {project && (
          <p class="px-message__project">
            <span class="px-field__label">{PROJECT}</span>
            {project}
          </p>
        )}
        <MarkdownEditor
          submit={go}
          value={d.body}
          item={null}
          label={MESSAGE}
          readOnly={ro}
          onInput={(body) => edit(kind, { body, error: undefined })}
          onFiles={ro ? undefined : (fs) => void addFiles(kind, fs)}
        />
        {up &&
          d.uploads.map((u) => {
            const m = up as UploadMod;
            return (
              <m.UploadRow
                key={u.id}
                u={u}
                ro={ro}
                off={off}
                onRetry={() => void m.start(null, u.file, (x) => putUpload(kind, x), u.id)}
                onRemove={() =>
                  edit(kind, { uploads: draftOf(kind).uploads.filter((x) => x.id !== u.id) })
                }
              />
            );
          })}
        {d.error && (
          <p ref={alert} class="px-message__err" role="alert">
            <Segs segs={d.error} />
          </p>
        )}
        <span role="status" class="px-sr-only">
          {sending && SENDING}
        </span>
      </div>
    </Overlay>
  );
}

export const openMessage = (kind: MessageKind) => messageDialog.set({ kind, View: MessageDialog });
