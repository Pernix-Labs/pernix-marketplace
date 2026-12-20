---
status: approved
createdAt: 2026-12-20T12:43:30Z
updatedAt: 2026-12-20T15:25:00Z
approvedAt: 2026-12-20T15:24:27Z
---

# Design: Read the details of a tall or large image

**Spec ID:** 2026-12-20-image-zoom
**Requirements:** [requirements.md](./requirements.md)

## Overview

- Image area = native scroll container. Zoom = bigger `width` on the `<img>`. Browser gives wheel, trackpad, touch, arrow keys and edges. Own code: mouse drag, pinch, scroll position after zoom.
- Controls sit in existing `footer` slot of `Overlay`. No change in `Dialog.tsx`, `BottomSheet.tsx`, `icons.ts`, `ui.css` or any other entry module.
- Dialog gets its own Preact root beside the app, so it survives phone rotation (D1).
- Built as throwaway prototype on a scratch copy of `web/`, driven in headless Chromium, desktop and phone project. "Measured" below = seen there.

```mermaid
flowchart LR
  P["Post.tsx Image<br/>el, a, files of the post"] -- "import() on click" --> O
  C["AttachmentsCard.tsx Thumb<br/>el, a"] -- "import() on click" --> O
  O["openImage()<br/>own root in body"] --> V[ImageView]
  V --> W["Overlay: Dialog or BottomSheet<br/>useModal: focus, Tab, Escape"]
  V --> A["image area: scroll container"]
  V --> B["footer: Previous, position, Next, Zoom"]
```

## Decisions

- **D1. Own root.** Today crossing 640 px closes the dialog: `ItemPage.tsx:196` and `ThreadsTab.tsx:114` build another tree for phone, so thumbnail and dialog unmount (measured on unfixed code, both callers). Nearly every phone crosses 640 px when rotated, so R2.9 fails. With own root dialog stays, zoom and spot too (measured 1440 → 700 → 600 → 320 → 1440). Other way, one tree for both layouts, changes item page and threads tab.
  - **Price of own root:** image and app make each other inert. App modal that opens over an open image (`Discard changes?`, `Your session ended`) is inert and hidden, only Escape recovers (measured). So image closes when another modal opens, focus goes into that modal (C1). Image is the one to go: it holds no input, the modal needs an answer.
- **D2. Controls in footer**, not title row. Title row has only the `heading` slot, which is inside `<h2>`: buttons would become part of the heading, and at 320 px about 60 px remain for the name. Cost: image limited by height opens 48 px lower than today (714 → 666 at 900 px window height, about 989 → 941 in the attached case). Still own size or fit in 90 %.
- **D3. Post with 2+ images: image area has one fixed size** (all the dialog may use). Else dialog jumps with each image, Next leaves the pointer, and a second click lands on the scrim and closes. Also no jump while loading. One image: dialog wraps the image as today.
- **D4. Text button "Zoom in" / "Zoom out"**, not icon. No new icon, name = visible text.
- **D5. Ghost buttons only.** `secondary` edge `--control` is 1.5:1 on white, under 3:1. Ghost has no edge.

## Code reuse

- **`Overlay`** (`web/src/ui/Overlay.tsx:5`): `title`, `heading`, `footer`, `size="fit"`, `closeOnOutside`. `title` stays full name for `aria-label`, `heading` is same name cut by ellipsis.
- **`useModal`** (`web/src/ui/Dialog.tsx:38-91`): focus, Tab loop, Escape, inert page. Unchanged.
- **`IconButton`** with `chevron-left`, `chevron-right` (`web/src/ui/icons.ts:14`, `:31`). **`Button`** ghost. Sizes `sm`, on phone `touch` (44 px).
- **`useMobile`**, **`useRoute`**, **`display`**, **`attachmentUrl`**, `.px-sr-only`, `:focus-visible` ring (`web/src/ui/base.css:63`).

## Files that change

| File | Change |
| --- | --- |
| `web/src/attach/ImageView.tsx` | all new code, about 290 lines |
| `web/src/attach/upload.css` | replace `.px-imgview` |
| `web/src/attach/upload.tsx` | line 27 only: `export { openImage } from "./ImageView";` |
| `web/src/threads/Post.tsx` | hand-over, `View` type and state go |
| `web/src/attach/AttachmentsCard.tsx` | `Thumb`: same, state goes |
| `web/src/attach/card.test.tsx:107`, `web/src/threads/threads.test.tsx:250` | regex expects `setV(() => m.ImageView)`, becomes `m.openImage(...)` |
| `web/e2e/image-dialog.spec.ts` | tests below |
| `web/scripts/size-limits.mjs` | one line, after coordinator's yes (see Bundle size) |

`web/e2e/fake`: no change.

## Components and interfaces

### C1. `openImage` (`ImageView.tsx`, exported)

```tsx
export function openImage(thumb: HTMLElement, item: string, a: AttachmentView, all = [a]) {
  // The code loaded after the page was left, after a second click, or after another modal opened.
  if (!thumb.isConnected || thumb.closest("[inert]")) return;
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
  render(<ImageView item={item} a={a} all={all} onClose={close} />, host);
  // Another modal makes this tree inert. It could not take the focus, the app was inert too.
  new MutationObserver(() => {
    close();
    const top = modals.at(-1);
    (
      top?.querySelector<HTMLElement>("[class*=__foot] .px-btn--primary:not(:disabled)") ??
      top?.querySelector<HTMLElement>("button:not(.px-copy)")
    )?.focus();
  }).observe(host, { attributeFilter: ["inert"] });
}
```

`modals` = existing export `open` of `Dialog.tsx`: `import { open as modals } from "../ui/Dialog"`. No change in `Dialog.tsx`.

- Another modal (F1 of review): `useModal` calls `inertOutside`, which sets `inert` on `host`. Every app modal goes through `useModal`, so one observer covers all, not only the two known cases. Observer runs before next paint.
- Focus: same choice as `useModal`, footer primary, else first button that is no copy button. `Discard` then puts focus on Keep editing itself.
- Observer fires again when the modal closes (`inert` goes off `host`). `close()` is safe to repeat and puts focus on the thumbnail (R4.5). Thumbnail gone: the page heading keeps or gets the focus.
- Swap Dialog ↔ BottomSheet of the image changes `inert` outside `host` only, so it does not count as another modal.
- `thumb.closest("[inert]")` replaces the `.px-imgview` check. Covers second click, and a modal that opened while the code loads: no image opens over it.

Measured, desktop and phone project:

| Case | Result |
| --- | --- |
| Discard opens over image | image gone, modal visible, focus on Keep editing, Tab stays inside |
| Keep editing by click or tap, or Escape | focus on thumbnail, no `inert` left |
| Discard by click or tap | overview page, focus on its heading, no `inert` left |
| session ends over image | image gone, focus on Copy pernix open (dialog has no sign-in button), Tab stays inside |
| Copy, then Close, or Escape, or session is back | focus on thumbnail, no `inert` left |
| modal closes first (observer off) | image usable again, then Escape: focus on thumbnail, no `inert` left |
| `inert` on and off in one task | image closes, focus on thumbnail, no `inert` left |
| image 1440 → 600 → 1440 → 320 → 1440 | image stays open (desktop project) |
| session dialog 1440 → 600 → 1440 after image closed | dialog stays, focus inside. After Escape: page heading, no `inert` left (desktop project) |

- Focus return (R4.5): `thumb` that opened the dialog, while it is in the document. Gone after the swap at 640 px: thumbnail is found again by its image. `a` = image that was opened, not the one shown last.
- Accepted limit: if two thumbnails show the same attachment, search after a swap takes the first one.
- Callers read `e.currentTarget` before `import()`. Failed load: toast `OPEN_FAILED` as today.
- `Post`: `files = p.images.flatMap((id) => attachments.find((x) => x.id === id) ?? [])`. List is drawn from `files`, and `files` goes to `openImage`. `ImageView` keeps only images (`display`), so R5.2 stays out of threads group. Card passes no list (R5.7).
- `ImageView` closes when `useRoute().url` changes: Back on phone leaves the page, own root would stay (measured).
- Whole app is inert behind it, also toasts. Today toasts stay reachable behind an image dialog. Accepted.

### C2. Zoom state (`ImageView`)

- `view` ref `{ scale, x, y, w }` = what is shown: scale to own size (0 = opening size), scroll position, width of image in pixels. Written after each zoom and on `scroll`, not while image without inline width is in place (loading would write 0).
- Size is set direct on the element, then scroll position, in one step: no state round trip between two pinch events. Zoomed: `visibility:visible;width:<px>;max-width:none;max-height:none;cursor:zoom-out`. Opening: `visibility:visible`, limits come from CSS.
- Opening scale = `clientWidth / naturalWidth` with inline size removed. CSS stays only place for the limits.
- One function `show(scale, spot)`: at or below opening scale → opening size, else `min(scale, 2)`. Sets size, scroll, `view`, and states `zoomed` (button name) and `over` (image larger than area).
- Click, button, pinch go through `zoom(scale, from, to)`: image point under `from` ends under `to`. Button: centre to centre. Browser limits scroll at edges. Measured: clicked point at 25.0 % / 20.0 % ends at 24.9 % / 19.9 % under the pointer.
- Detail: `opening > 1/1.5 ? 2 : 1`.
- No animation anywhere (R7.5).

### C3. Who handles which input

| Input | Handled by | Evidence |
| --- | --- | --- |
| click, tap | `onClick` on `<img>`, skipped after a drag | measured |
| mouse drag | own: `pointerdown` (mouse, button 0), after 4 px `setPointerCapture`, then `scrollBy`. Capture only after 4 px, so a plain click still hits the image. `draggable={false}`, `user-select: none` | measured |
| wheel, two-finger trackpad | browser | measured, both directions, all edges |
| one-finger touch | browser, `touch-action: pan-x pan-y` | measured |
| arrows, Page Up/Down, Home, End | browser, area focused | arrows measured |
| trackpad pinch Chromium, Firefox; ctrl+wheel | own `wheel` handler, only with `ctrlKey`, `preventDefault`. Factor `exp(-deltaY / 100)`, delta cut to ±10 | Chromium measured |
| trackpad pinch Safari | own `gesturestart`, `gesturechange`, `gestureend`, `preventDefault`. Skipped while two touches count, iOS sends both | only with made-up events |
| touch pinch | own `touchstart`, `touchmove` with two touches, `preventDefault`. Factor = distance ratio, anchor = middle of fingers. Also when second finger joins a running scroll | sent touches in Chromium: ×1.5 gives ×1.5, stops at 2 and at opening size |
| edge (R3.4) | `overscroll-behavior: contain` | measured: page behind stays, also when image does not overflow |

- Page zoom (R2.6): `touch-action` without `pinch-zoom` and the `preventDefault` calls. Measured: `visualViewport.scale` stays 1. Pinch on title or scrim zooms the page as today, outside R2.6.
- Swipe back/forward: covered by `contain` per CSS spec, headless cannot show it.
- `wheel`, `touch*` by JSX on area: not passive there. `gesture*` by `addEventListener` with `passive: false`.

### C4. Closing guard (R4.1-R4.3)

Works without change in `Dialog.tsx` or `BottomSheet.tsx`. `ImageView` listens on `document` in capture phase, so it runs before scrim's own `onClick`:

```ts
const click = (e: Event) => {
  const scrim = area.current?.closest(".px-scrim");
  if (e.target === scrim && (down !== scrim || up !== scrim)) e.stopPropagation();
};
```

`down`, `up` = targets of last `pointerdown`, `pointerup`. Looked up at event time, so it holds after Dialog ↔ BottomSheet swap.

| Press | Release | Today | Prototype, opening size and zoomed |
| --- | --- | --- | --- |
| image | scrim | closes (F7) | stays |
| title | scrim | closes (measured) | stays |
| scrim | image | closes (F7) | stays |
| scrim | title | closes (F7) | stays |
| scrim | scrim, also another spot | closes | closes |

Row 1, measured on main: press on image, release outside did not close the old dialog, so T2 row 1 is green there.

Tap outside on phone closes. A pinch gives no click.

### C5. Focus (R6)

- Area: `tabIndex={over ? 0 : -1}`. With 0 it matches `FOCUSABLE` (`Dialog.tsx:6`) and gets `role="group"`, `aria-label="Zoomed image"`. With -1 it is no Tab stop, but keeps focus if zoom ends while it has it, so focus never drops to `body`.
- Order: Close, area, Previous, Next, Zoom, then Close again. Measured forward, backward and round. Area is never first or last, so loop in `useModal` needs nothing new. First focus on open: Close, as today.
- Keyboard users zoom by the button and move with arrows. Click on image has no key handler, the button does the same.
- Status text: one `role="status"` `.px-sr-only` in the footer, inside the dialog because all else is inert. Empty at opening, set only by Previous/Next: `direction-B.png, 2 of 3`.
- axe on the open dialog: no violations.

### C6. Previous/Next (R5)

State `at` = index. `go(step)`: `(at + step + n) % n`, clear `failed`, set status text. Buttons stay mounted, so focus stays (measured). `<img key={a.id}>`: new element per image, never old image under new name.

| Moment | What happens |
| --- | --- |
| click | title, position, status text change at once. Old image gone, new one hidden until loaded. Area keeps size (D3). `view` keeps old scale and spot |
| loaded, same width | `show(view.scale, view.x, view.y)`. Browser limits spot to lowest part (R5.5). Result goes back to `view` (R5.10). Not above opening scale → opening size (R5.9) |
| loaded, other width, or was not zoomed | opening size (R5.8, R5.9) |
| next click before load | nothing loaded, so `view` still is the last shown spot |
| load fails | "Couldn't load this image." in area, `role="alert"`. Zoom button not shown. Previous, Next, Close work. `view` kept |

Measured, 2080 px wide, spot 300/1500: 2737 → 2823 high: same spot. → 1100 high: bottom edge at bottom, x stays 300. → 40 px wide: opening size. Held back by network: spot right after load.

Dialog ↔ BottomSheet swap mounts a new `<img>`: same path, so zoom and spot return.

### C7. Layout (R7)

| | 640 px or wider | Phone | 320 px, measured |
| --- | --- | --- | --- |
| top | name, Close 28 px | grip, name, Close 44 px | name x 16-260, cut by ellipsis. Close x 268-312 |
| middle | image area | image area | 288 px wide |
| footer left | Previous, "2 of 3", Next, 28 px | same, 44 px | x 16-147 |
| footer right | Zoom, 28 px high | Zoom, 44 px high | 102 px wide, x 202-304 |

```css
.px-imgview { display: flex; overflow: auto; overscroll-behavior: contain; touch-action: pan-x pan-y; user-select: none; }
/* Same size for every image of the post, so the buttons stay under the pointer. */
.px-imgview--set { width: 90vw; max-width: 100%; height: calc(90dvh - 9rem); }
/* 9rem: dialog or sheet without the image. */
.px-imgview img { flex: none; margin: auto; max-width: min(100%, 90vw); max-height: calc(90dvh - 9rem); cursor: zoom-in; visibility: hidden; }
.px-imgview p { margin: auto; }
.px-imgview__name { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.px-imgview__bar { display: flex; flex: 1; align-items: center; gap: var(--space-1); color: var(--ink-2); font: var(--type-label-13); }
/* Beats .px-sheet__foot .px-btn, which is full width. */
.px-imgview__bar .px-btn { width: auto; margin-left: auto; }
```

- Dialog head and footer do not scroll: area shrinks first (`overflow: auto` in the flex column), so controls stay visible at any zoom (R2.7). Measured: dialog 1296 × 810 at most in 1440 × 900, sheet within 852 px.
- `dvh`, not `vh`: on iOS `vh` counts the space under browser bars.
- `resize` listener: `show` with kept scale and spot. Opening scale now at or above zoom → opening size.
- Controls never on the image (R7.2). Existing tokens: `--ink-2` on footer 7.2:1 light, 7.9:1 dark. Focus mark `--accent-solid`.

## Data and wire changes

None.

## Error handling

| Case | Result |
| --- | --- |
| dialog code does not load | toast `OPEN_FAILED`, as today |
| image does not load | C6 |
| second click on thumbnail while code loads | one dialog (measured) |
| page left while code loads | no dialog (measured) |
| URL changes while open | dialog closes, page no longer inert (measured) |
| app opens another modal while image is open | image closes, focus in that modal. Modal closes: focus on thumbnail (C1, measured) |
| another modal opens while code loads | no image dialog (measured) |
| zoom before image is loaded | nothing happens |

## Bundle size

gzip 9, measured with `web/scripts/check-size.mjs`. Limit = recorded + 1024.

| Part | Recorded | main now | Prototype | vs main | Limit |
| --- | --- | --- | --- | --- | --- |
| entry | 49837 | 49828 | 49840 | +12 | ok |
| `src/attach/upload.tsx` | 3192 | 4157 | 6115 | **+1958** | **over, +2923** |
| `src/threads/ThreadsTab.tsx` | 12336 | 13298 | 13312 | +14 | ok, 48 B left |
| `src/attach/AttachmentsCard.tsx` | 4738 | 5532 | 5520 | -12 | ok |

- `ENTRY_MODULES`, `ENTRY_PRELOADS`, `LAZY_IMPORTS`: no change. No source file of entry changes. 12 B = hashed names.
- `upload.tsx` line must change once, to the number the build names. main already uses 965 of 1024, so any zoom code goes over. it_41b769506c changes the same group: merge main first, then measure. `ThreadsTab` has 48 B left, so main's growth can push it over too.
- Close on another modal (C1): `upload.tsx` 6273 → 6385 (+112), limit 7500 from coordinator, 7297 in the script. No size line changes. Entry: no source change, size check passes.

## Unit tests

- `card.test.tsx`, `threads.test.tsx`: regex follows `openImage`. No new unit tests: behaviour needs real layout.
- `upload.test.tsx:385` stays as is. It forbids the text `.type ===` in `ImageView.tsx`: use one handler per event.

## Integration tests

All in `web/e2e/image-dialog.spec.ts`, both projects unless named. `expect.poll`, no fixed waits. Existing fit, small image, outside click and focus test stays.

- **T1 zoom and move**: tall image from a post. Click at a point: own size, point still under pointer, button "Zoom out". Drag keeps zoom. Wheel, arrows move, page behind stays. Ctrl+wheel stops at 2 and at opening size. Phone project: tap, and pinch by CDP `Input.dispatchTouchEvent`, `visualViewport.scale` is 1. Covers R2.1-R2.6, R3.1-R3.4, R6.4.
- **T2 closing**: the five rows of C4, zoomed. Escape zoomed. Desktop. Covers R4.1-R4.4.
- **T3 several images**: two of same width and other height, one other width, one broken. Spot kept, short image at bottom edge, opening size for other width, wrap both ways, name, position, status text, focus on Next, text for broken one, focus back on first thumbnail. Tab reaches area when zoomed. Covers R4.5, R5.1-R5.10, R6.2, R6.5, R6.6.
- **T4 window size**: zoomed, 1440 → 320 px wide. Dialog stays, zoom stays, controls at least 44 px, inside window, no overlap, page not wider than window. Escape: focus on thumbnail. Desktop. Covers R2.9-R2.11, R3.5, R4.5, R7.3, R7.4.
- **T5 another modal**: reach threads tab by in-app navigation, type a reply, open image, `history.back()`. Image gone, focus on Keep editing. Click or tap it: draft kept, focus on thumbnail, no `[inert]`. Open image again, `fake.endSessions()`: image gone, focus on Copy pernix open. Close by click or tap: focus on thumbnail, no `[inert]`. Covers R4.5, R6.1. Red on branch head dcfa3694, and red without the focus line.

T2 press on title and T4 are red on unfixed code.

## Unverified

- Pinch on a real iPhone or Android phone. Headless sends clean touches only.
- Safari: gesture events, arrow keys in area, focus after mouse click on Previous/Next (Safari does not focus clicked buttons).
- Firefox: pinch, drag.
- Trackpad swipe back/forward at image edge.
- Screen reader speech itself. Only DOM text is checked.

PR must list these.

## Open questions

None for the human. For coordinator: yes to one changed size line (Bundle size).

## Changelog

- 2026-12-20: first version.
- 2026-12-20: C1 focus returns to the thumbnail that opened the dialog, search by image only when it is gone.
- 2026-12-20: D1, C1, Error handling, T5: image closes when the app opens another modal (review F1). C4: row 1 as measured on main.
