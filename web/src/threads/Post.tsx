import type { ComponentChildren, ComponentType } from "preact";
import { useState } from "preact/hooks";
import type { AttachmentView, PostView } from "../api";
import { display } from "../attach/display";
import { bytes, OPEN_FAILED } from "../attach/text";
import { attachmentUrl } from "../client/attachments";
import { useBoard } from "../live";
import { Link } from "../router";
import { hhmm } from "../time";
import { Avatar, LOGOS } from "../ui/Avatar";
import { Copyable } from "../ui/Copyable";
import { Icon } from "../ui/Icon";
import { MarkdownHtml } from "../ui/MarkdownHtml";
import { TermLink } from "../ui/TermLink";
import { toast } from "../ui/toasts";
import { authorText } from "./text";

type View = ComponentType<{ item: string; a: AttachmentView; onClose(): void }>;

const DAY = { day: "numeric", month: "short" } as const;

/** 05 post time: "14:05" today, else "15 Nov 11:02". Not from item/HistoryList: that pulls the item chunk into this group. */
export function timeText(ms: number, now: number): string {
  const d = new Date(ms);
  const hm = hhmm(ms);
  return d.toDateString() === new Date(now).toDateString()
    ? hm
    : `${d.toLocaleDateString("en-GB", DAY)} ${hm}`;
}

function Image({ item, a }: { item: string; a: AttachmentView }) {
  const [V, setV] = useState<View | null>(null);
  return (
    <span class="px-post__image">
      <button
        type="button"
        class="px-post__thumb"
        onClick={() =>
          import("../attach/upload").then(
            (m) => setV(() => m.ImageView),
            () => toast("error", OPEN_FAILED),
          )
        }
      >
        <img src={attachmentUrl(item, a.id)} alt={a.name} loading="lazy" />
      </button>
      <span class="px-post__cap">
        {a.name} · {bytes(a.size)}
      </span>
      {V && <V item={item} a={a} onClose={() => setV(null)} />}
    </span>
  );
}

export function Post({
  p,
  item,
  attachments,
  now,
  mobile,
  unread,
}: {
  p: PostView;
  item: string;
  attachments: AttachmentView[];
  now: number;
  mobile: boolean;
  unread?: boolean;
}) {
  const board = useBoard();
  const a = p.author;
  const time = timeText(p.at, now);
  const name = authorText(a);
  const agent = typeof a === "object" ? a.agent : null;
  const kind = agent ? "agent" : a;
  let meta: ComponentChildren = time;
  if (a === "system") meta = `${time} · daemon`;
  else if (agent && !mobile)
    meta = (
      <>
        <TermLink handle={agent.handle} />
        {` · ${time}`}
      </>
    );
  return (
    <article
      class={`px-post px-post--${kind}${unread ? " px-post--unread" : ""}`}
      aria-label={`${name}, ${time}`}
    >
      <header class="px-post__head">
        {a !== "system" && (
          <span class="px-post__avatar" aria-hidden="true">
            <Avatar name={agent ? agent.agent : name} size="sm" agent={agent?.agent} />
          </span>
        )}
        {a !== "system" && (
          // K26: a logo already names the agent, so only the model shows beside it.
          <span class="px-post__name">
            {agent && LOGOS.has(agent.agent) ? (agent.model ?? name) : name}
          </span>
        )}
        <span class="px-post__meta">{meta}</span>
        {agent && !p.needsReply && <span class="px-post__mark">No reply needed</span>}
        {unread && <span class="px-sr-only">Unread</span>}
      </header>
      <MarkdownHtml html={p.bodyHtml} />
      {p.cites.length > 0 && (
        <p class="px-post__cites">
          {p.cites.map((id) => {
            const e = board?.entries.find((x) => x.id === id);
            return (
              <Copyable key={id} text={id}>
                <Link class="px-cite" href={`/items/${id}`}>
                  <Icon name="link" />
                  {id}
                  {e && <span class="px-post__cite">{e.title}</span>}
                </Link>
              </Copyable>
            );
          })}
        </p>
      )}
      {p.images.length > 0 && (
        <p class="px-post__images">
          {p.images.map((id) => {
            const at = attachments.find((x) => x.id === id);
            if (!at) return null;
            return display(at) === "image" ? (
              <Image key={id} item={item} a={at} />
            ) : (
              <a key={id} href={attachmentUrl(item, id)} download={at.name}>
                {at.name}
              </a>
            );
          })}
        </p>
      )}
    </article>
  );
}
