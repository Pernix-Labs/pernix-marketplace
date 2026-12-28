import { render } from "preact";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "preact/hooks";
import type { AttachmentView } from "../api";
import { useRoute } from "../router";
import { open as modals } from "../ui/Dialog";
import { IconButton } from "../ui/IconButton";
import { useMobile } from "../ui/media";
import { Overlay } from "../ui/Overlay";
import { display } from "./display";

const FAILED = "Couldn't load this image.";
const SWIPE_MIN = 48;

/** Preact clears a replaced element's ref after its replacement has set it, so a null is ignored. */
const keep =
  <T,>(r: { current: T | null }) =>
  (el: T | null) => {
    if (el) r.current = el;
  };

/** `src`: the attachment route, or a file still in the browser, for which the view makes and frees its own object URL. */
type Pic = Pick<AttachmentView, "id" | "name" | "media"> & { src: string | Blob };

type Pt = { x: number; y: number };
type View = { scale: number; x: number; y: number; w: number };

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
export function openImage(thumb: HTMLElement, a: Pic, all = [a]) {
  if (!thumb.isConnected || thumb.closest("[inert]")) return;
  const host = document.body.appendChild(document.createElement("div"));
  const close = () => {
    render(null, host);
    host.remove();
    const back = thumb.isConnected
      ? thumb
      : document.querySelector<HTMLElement>(`[data-pic="${a.id}"]`);
    back?.focus();
  };
  render(<ImageView a={a} all={all} onClose={close} />, host);
  // Another modal inerts this host: close, then focus that modal.
  new MutationObserver(() => {
    close();
    const top = modals.at(-1);
    (
      top?.querySelector<HTMLElement>("[class*=__foot] .px-btn--primary:not(:disabled)") ??
      top?.querySelector<HTMLElement>("button:not(.px-copy)")
    )?.focus();
  }).observe(host, { attributeFilter: ["inert"] });
}

function ImageView({ a, all, onClose }: { a: Pic; all: Pic[]; onClose: () => void }) {
  const mobile = useMobile();
  const url = useRoute().url;
  const first = useRef(url);
  const list = all.filter((x) => display(x) === "image");
  const n = list.length;
  const [at, setAt] = useState(() =>
    Math.max(
      0,
      list.findIndex((x) => x.id === a.id),
    ),
  );
  const pic = list[at] ?? a;
  const src = useMemo(
    () => (typeof pic.src === "string" ? pic.src : URL.createObjectURL(pic.src)),
    [pic],
  );
  // Layout effect: it runs in the commit, so a close right after a step still frees the new URL.
  useLayoutEffect(
    () => () => {
      if (src !== pic.src) URL.revokeObjectURL(src);
    },
    [src],
  );
  const area = useRef<HTMLDivElement>(null);
  const img = useRef<HTMLImageElement>(null);
  const view = useRef<View>({ scale: 0, x: 0, y: 0, w: 0 });
  const open = useRef(1);
  const drag = useRef<{ x: number; y: number; sx: number; sy: number; on: boolean } | null>(null);
  const moved = useRef(false);
  const pinch = useRef<{ d: number; s: number } | null>(null);
  const swipe = useRef<Pt | null>(null);
  const down = useRef<EventTarget | null>(null);
  const up = useRef<EventTarget | null>(null);
  const [zoomed, setZoomed] = useState(false);
  const [over, setOver] = useState(false);
  const [failed, setFailed] = useState(false);
  const [status, setStatus] = useState("");

  const cur = () => view.current.scale || open.current;

  const record = () => {
    const el = area.current;
    if (!el) return;
    // Without inline width the image is not zoomed, so its scroll position is no spot to keep.
    if (img.current?.style.width)
      view.current = { ...view.current, x: el.scrollLeft, y: el.scrollTop };
    setZoomed(view.current.scale > 0);
    setOver(el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight);
  };

  const size = (scale: number) => {
    const i = img.current;
    if (!i) return;
    const k = scale > open.current ? Math.min(scale, 2) : 0;
    view.current.scale = k;
    view.current.w = i.naturalWidth;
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
    if (!i || !el || !i.complete || !i.naturalWidth) return;
    const r0 = i.getBoundingClientRect();
    const fx = (from.x - r0.left) / r0.width;
    const fy = (from.y - r0.top) / r0.height;
    size(scale);
    const r1 = i.getBoundingClientRect();
    el.scrollLeft += r1.left + fx * r1.width - to.x;
    el.scrollTop += r1.top + fy * r1.height - to.y;
    record();
  };

  const toggle = (at: Pt) => zoom(view.current.scale ? 0 : open.current > 1 / 1.5 ? 2 : 1, at, at);

  const onLoad = () => {
    measure();
    const v = view.current;
    if (img.current?.naturalWidth === v.w) show(v.scale, v.x, v.y);
    else show(0, 0, 0);
    // Focus only once shown: an image that is not loaded is hidden, and hidden takes no focus.
    if (document.activeElement === area.current) img.current?.focus({ preventScroll: true });
  };

  const go = (step: number) => {
    // The step unmounts the image (new key): park focus on the area, never on the body, until the next image loads.
    const f = document.activeElement;
    if (f === img.current || f === area.current) area.current?.focus({ preventScroll: true });
    const next = (at + step + n) % n;
    setAt(next);
    setFailed(false);
    setStatus(`${list[next].name}, ${next + 1} of ${n}`);
  };

  const onClick = (e: MouseEvent) => {
    if (!moved.current) toggle({ x: e.clientX, y: e.clientY });
  };

  const onImgKey = (e: KeyboardEvent) => {
    if (e.key !== "Enter" && e.key !== " ") return;
    e.preventDefault();
    if (img.current) toggle(centre(img.current));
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
    const t = e.touches[0];
    if (e.touches.length === 2) pinch.current = { d: gap(e.touches), s: cur() };
    const el = area.current;
    const panning = !!el && (el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight);
    swipe.current =
      e.touches.length === 1 && t && n > 1 && !panning ? { x: t.clientX, y: t.clientY } : null;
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
    const s = swipe.current;
    swipe.current = null;
    const t = e.changedTouches[0];
    if (!s || !t || e.touches.length) return;
    const dx = t.clientX - s.x;
    const dy = t.clientY - s.y;
    if (Math.abs(dx) >= SWIPE_MIN && Math.abs(dx) > Math.abs(dy)) go(dx < 0 ? 1 : -1);
  };

  useEffect(() => {
    if (url !== first.current) onClose();
  }, [url]);

  useEffect(() => {
    const onResize = () => {
      // A partly sent image is measured by onLoad, which applies the same width check (C6).
      const i = img.current;
      if (!i?.complete || !i.naturalWidth) return;
      measure();
      show(view.current.scale, view.current.x, view.current.y);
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

  // Window level and layout effect: keys work with focus on the body, from the commit on.
  const step = useRef(go);
  step.current = go;
  useLayoutEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (n < 2 || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
      if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return;
      const el = area.current;
      // A zoomed image larger than its area moves under the arrows (native scroll).
      if (el && (el.scrollWidth > el.clientWidth || el.scrollHeight > el.clientHeight)) return;
      e.preventDefault();
      step.current(e.key === "ArrowLeft" ? -1 : 1);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [n]);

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
      title={pic.name}
      heading={<span class="px-imgview__name">{pic.name}</span>}
      size="fit"
      onClose={onClose}
      closeOnOutside
      footer={
        n > 1 && (
          <div class="px-imgview__bar">
            <IconButton
              icon="chevron-left"
              label="Previous image"
              size={mobile ? "touch" : "sm"}
              onClick={() => go(-1)}
            />
            <span>{`${at + 1} of ${n}`}</span>
            <IconButton
              icon="chevron-right"
              label="Next image"
              size={mobile ? "touch" : "sm"}
              onClick={() => go(1)}
            />
            <span class="px-sr-only" role="status">
              {status}
            </span>
          </div>
        )
      }
    >
      <div
        ref={keep(area)}
        class={`px-imgview${n > 1 ? " px-imgview--set" : ""}`}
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
          // biome-ignore lint/a11y/useSemanticElements: the image keeps its size and alt, a button would not
          <img
            key={pic.id}
            ref={keep(img)}
            src={src}
            alt={pic.name}
            // biome-ignore lint/a11y/noNoninteractiveElementToInteractiveRole: the image is the zoom toggle
            role="button"
            aria-label="Zoom image"
            aria-pressed={zoomed}
            tabIndex={0}
            draggable={false}
            onLoad={onLoad}
            onError={() => {
              setOver(false);
              setFailed(true);
            }}
            onClick={onClick}
            onKeyDown={onImgKey}
          />
        )}
      </div>
    </Overlay>
  );
}
