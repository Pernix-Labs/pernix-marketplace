import { render } from "preact";
import { useEffect, useRef, useState } from "preact/hooks";
import type { AttachmentView } from "../api";
import { attachmentUrl } from "../client/attachments";
import { useRoute } from "../router";
import { Button } from "../ui/Button";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";

const FAILED = "Couldn't load this image.";

/** Preact clears a replaced element's ref after its replacement has set it, so a null is ignored. */
const keep =
  <T,>(r: { current: T | null }) =>
  (el: T | null) => {
    if (el) r.current = el;
  };

type Pt = { x: number; y: number };
type Shown = { scale: number; x: number; y: number };

const gap = (t: TouchList) => Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY);
const mid = (t: TouchList): Pt => ({
  x: (t[0].clientX + t[1].clientX) / 2,
  y: (t[0].clientY + t[1].clientY) / 2,
});
const centre = (el: HTMLElement): Pt => {
  const r = el.getBoundingClientRect();
  return { x: r.left + r.width / 2, y: r.top + r.height / 2 };
};

/** Opens the image in its own root on `body`, so a layout change does not close it (D1). */
export function openImage(thumb: HTMLElement, item: string, a: AttachmentView) {
  if (!thumb.isConnected || document.querySelector(".px-imgview")) return;
  const host = document.body.appendChild(document.createElement("div"));
  const close = () => {
    render(null, host);
    host.remove();
    const back = thumb.isConnected
      ? thumb
      : document.querySelector<HTMLElement>(
          `button:has(> img[src="${attachmentUrl(item, a.id)}"])`,
        );
    back?.focus();
  };
  render(<ImageView item={item} a={a} onClose={close} />, host);
}

function ImageView({ item, a, onClose }: { item: string; a: AttachmentView; onClose: () => void }) {
  const mobile = useMobile();
  const url = useRoute().url;
  const first = useRef(url);
  const area = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  const shown = useRef<Shown>({ scale: 0, x: 0, y: 0 });
  const open = useRef(1);
  const drag = useRef<{ x: number; y: number; sx: number; sy: number; on: boolean } | null>(null);
  const moved = useRef(false);
  const pinch = useRef<{ d: number; s: number } | null>(null);
  const down = useRef<EventTarget | null>(null);
  const up = useRef<EventTarget | null>(null);
  const [zoomed, setZoomed] = useState(false);
  const [over, setOver] = useState(false);
  const [failed, setFailed] = useState(false);

  const cur = () => shown.current.scale || open.current;

  const record = () => {
    const el = area.current;
    if (!el) return;
    shown.current = { ...shown.current, x: el.scrollLeft, y: el.scrollTop };
    setZoomed(shown.current.scale > 0);
    setOver(el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight);
  };

  const size = (scale: number) => {
    const i = img.current;
    if (!i) return;
    const k = scale > open.current ? Math.min(scale, 2) : 0;
    shown.current.scale = k;
    i.style.visibility = "visible";
    i.style.width = k ? `${k * i.naturalWidth}px` : "";
    i.style.maxWidth = i.style.maxHeight = k ? "none" : "";
    i.style.cursor = k ? "zoom-out" : "";
  };

  const show = (scale: number, x: number, y: number) => {
    size(scale);
    const el = area.current;
    if (el) {
      el.scrollLeft = x;
      el.scrollTop = y;
    }
    record();
  };

  const measure = () => {
    const i = img.current;
    if (!i) return;
    i.removeAttribute("style");
    open.current = i.getBoundingClientRect().width / i.naturalWidth;
  };

  const zoom = (scale: number, from: Pt, to: Pt) => {
    const i = img.current;
    const el = area.current;
    if (!i || !el || !i.naturalWidth) return;
    const r0 = i.getBoundingClientRect();
    const fx = (from.x - r0.left) / r0.width;
    const fy = (from.y - r0.top) / r0.height;
    size(scale);
    const r1 = i.getBoundingClientRect();
    el.scrollLeft += r1.left + fx * r1.width - to.x;
    el.scrollTop += r1.top + fy * r1.height - to.y;
    record();
  };

  const toggle = (at: Pt) => zoom(shown.current.scale ? 0 : open.current > 1 / 1.5 ? 2 : 1, at, at);

  const onLoad = () => {
    measure();
    show(shown.current.scale, shown.current.x, shown.current.y);
  };

  const onClick = (e: MouseEvent) => {
    if (!moved.current) toggle({ x: e.clientX, y: e.clientY });
  };

  const onDown = (e: PointerEvent) => {
    moved.current = false;
    if (e.pointerType !== "mouse" || e.button !== 0 || !area.current) return;
    drag.current = {
      x: e.clientX,
      y: e.clientY,
      sx: area.current.scrollLeft,
      sy: area.current.scrollTop,
      on: false,
    };
  };

  const onMove = (e: PointerEvent) => {
    const d = drag.current;
    const el = area.current;
    if (!d || !el) return;
    // The release may have happened outside the area, where no pointerup reaches it.
    if (!(e.buttons & 1)) {
      drag.current = null;
      return;
    }
    const dx = e.clientX - d.x;
    const dy = e.clientY - d.y;
    if (!d.on) {
      if (Math.hypot(dx, dy) < 4) return;
      d.on = true;
      moved.current = true;
      el.setPointerCapture(e.pointerId);
    }
    el.scrollLeft = d.sx - dx;
    el.scrollTop = d.sy - dy;
  };

  const onWheel = (e: WheelEvent) => {
    if (!e.ctrlKey) return;
    e.preventDefault();
    const d = Math.max(-10, Math.min(10, e.deltaY));
    const at = { x: e.clientX, y: e.clientY };
    zoom(cur() * Math.exp(-d / 100), at, at);
  };

  const onTouchStart = (e: TouchEvent) => {
    if (e.touches.length === 2) pinch.current = { d: gap(e.touches), s: cur() };
  };

  const onTouchMove = (e: TouchEvent) => {
    if (e.touches.length !== 2) return;
    e.preventDefault();
    const g = gap(e.touches);
    const p = pinch.current;
    if (!p?.d) {
      pinch.current = { d: g, s: cur() };
      return;
    }
    const at = mid(e.touches);
    zoom((p.s * g) / p.d, at, at);
  };

  const onTouchEnd = (e: TouchEvent) => {
    if (e.touches.length < 2) pinch.current = null;
  };

  useEffect(() => {
    if (url !== first.current) onClose();
  }, [url]);

  useEffect(() => {
    const onResize = () => {
      if (!img.current?.naturalWidth) return;
      measure();
      show(shown.current.scale, shown.current.x, shown.current.y);
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    const el = area.current;
    if (!el) return;
    let base = 1;
    const start = (e: Event) => {
      e.preventDefault();
      base = cur();
    };
    const change = (e: Event) => {
      if (pinch.current) return;
      e.preventDefault();
      const g = e as Event & { scale: number; clientX: number; clientY: number };
      const at = { x: g.clientX, y: g.clientY };
      zoom(base * g.scale, at, at);
    };
    const end = (e: Event) => e.preventDefault();
    el.addEventListener("gesturestart", start, { passive: false });
    el.addEventListener("gesturechange", change, { passive: false });
    el.addEventListener("gestureend", end, { passive: false });
    return () => {
      el.removeEventListener("gesturestart", start);
      el.removeEventListener("gesturechange", change);
      el.removeEventListener("gestureend", end);
    };
  }, [mobile]);

  useEffect(() => {
    const onDown = (e: Event) => {
      down.current = e.target;
    };
    const onUp = (e: Event) => {
      up.current = e.target;
    };
    // A move that starts or ends inside the dialog is not a click outside it (R4.2, R4.3).
    const onClick = (e: Event) => {
      const scrim = area.current?.closest(".px-scrim");
      if (e.target === scrim && (down.current !== scrim || up.current !== scrim)) {
        e.stopPropagation();
      }
    };
    document.addEventListener("pointerdown", onDown, true);
    document.addEventListener("pointerup", onUp, true);
    document.addEventListener("click", onClick, true);
    return () => {
      document.removeEventListener("pointerdown", onDown, true);
      document.removeEventListener("pointerup", onUp, true);
      document.removeEventListener("click", onClick, true);
    };
  }, [mobile]);

  return (
    <Overlay
      title={a.name}
      heading={<span class="px-imgview__name">{a.name}</span>}
      size="fit"
      onClose={onClose}
      closeOnOutside
      footer={
        <div class="px-imgview__bar">
          {!failed && (
            <Button
              variant="ghost"
              size={mobile ? "touch" : "sm"}
              onClick={() => {
                const el = area.current;
                if (el) toggle(centre(el));
              }}
            >
              {zoomed ? "Zoom out" : "Zoom in"}
            </Button>
          )}
        </div>
      }
    >
      <div
        ref={keep(area)}
        class="px-imgview"
        tabIndex={over ? 0 : -1}
        {...(over ? { role: "group", "aria-label": "Zoomed image" } : {})}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={() => {
          drag.current = null;
        }}
        onPointerCancel={() => {
          drag.current = null;
        }}
        onScroll={record}
        onWheel={onWheel}
        onTouchStart={onTouchStart}
        onTouchMove={onTouchMove}
        onTouchEnd={onTouchEnd}
      >
        {failed ? (
          <p class="px-imgview__err" role="alert">
            {FAILED}
          </p>
        ) : (
          // biome-ignore lint/a11y/useKeyWithClickEvents: the Zoom button is the keyboard route
          <img
            ref={keep(img)}
            src={attachmentUrl(item, a.id)}
            alt={a.name}
            draggable={false}
            onLoad={onLoad}
            onError={() => setFailed(true)}
            onClick={onClick}
          />
        )}
      </div>
    </Overlay>
  );
}
