---
status: approved
createdAt: 2026-12-20T12:25:37Z
updatedAt: 2026-12-20T12:28:50Z
approvedAt: 2026-12-20T12:30:15Z
---

# Requirements: Read the details of a tall or large image

**Spec ID:** 2026-12-20-image-zoom
**Item:** it_2093156d87

## Introduction

Image dialog scales every image to fit the window. Tall image with small text stays unreadable, dialog has no way to enlarge it. This spec adds zoom inside the dialog, and Previous/Next for images of one post.

"(decided here)" marks a trivial point the item does not fix.

Terms:

- **Opening size**: size at which dialog shows image first (own size, or scaled down to fit).
- **Own size**: 1 image pixel = 1 CSS pixel.
- **Detail size**: size one click or one button press zooms to. Own size if that is at least 1.5 × opening size, else 2 × own size (decided here: otherwise a click on a small or almost fitting image would change little).
- **Zoomed**: image larger than opening size.
- **Image area**: part of the dialog that shows the image.
- **Phone**: app's phone layout, window narrower than 640 px (F5).

## Facts

- **F1.** Dialog is `Overlay` with `size="fit"` and `closeOnOutside`, holds one `<img>`, no other control (`web/src/attach/ImageView.tsx:17-20`).
- **F2.** Image limited to `min(100%, 90vw)` × `calc(90vh - 6rem)` (`web/src/attach/upload.css:23-28`). Wide-screen dialog limited to 90vw × 90vh (`web/src/ui/ui.css:298-302`). Phone sheet has full window width, height up to full window (`ui.css:337-347`).
- **F3.** Thread post: each image has own button and own dialog, knows nothing of the other images (`web/src/threads/Post.tsx:31-53`). Post lists images in order, non-image files are download links (`Post.tsx:123-137`).
- **F4.** Attachments card opens same dialog from a thumbnail (`web/src/attach/AttachmentsCard.tsx:36-56`). Both callers load it on click through `web/src/attach/upload.tsx:27`.
- **F5.** `Overlay` shows `BottomSheet` on phone, `Dialog` otherwise (`web/src/ui/Overlay.tsx:5-10`). Phone = `max-width: 639.98px` (`web/src/ui/media.ts:3`).
- **F6.** Close button: 28 px in `Dialog` (`web/src/ui/Dialog.tsx:133`, `ui.css:80-83`), 44 px in `BottomSheet` (`web/src/ui/BottomSheet.tsx:41`, `ui.css:88-91`).
- **F7.** Outside click = `click` whose target is the scrim (`Dialog.tsx:119`, `BottomSheet.tsx:24`). Browsers send `click` to the common parent when press and release hit different elements. So press on image, release on scrim closes the dialog. Moving a zoomed image by mouse would hit this.
- **F8.** Escape, Tab loop and focus return live in `useModal` (`Dialog.tsx:38-91`). On open, first focusable element gets focus (`Dialog.tsx:57-60`).
- **F9.** Dialog name = image name (`Dialog.tsx:126`, `BottomSheet.tsx:31`).
- **F10.** Raw image URL is served `inline`, so a tab can show it (`crates/pernix-api/src/routes.rs:1365-1372`). Images up to 10 MiB (`crates/pernix-model/src/attachment.rs:12`).
- **F11.** Images are only PNG, JPEG, GIF, WebP (`web/src/attach/display.ts:5-20`).
- **F12.** First page (entry) already holds `Dialog.tsx`, `BottomSheet.tsx`, `Overlay.tsx`, `icons.ts`, `ui.css` (`web/scripts/size-limits.mjs:148`, `:156`, `:166`, `:172`, `:177`). Any growth there grows the first page. Parts a PR does not touch still move by up to 59 B (`size-limits.mjs:4-5`). Build fails on an entry module or preload missing from the lists (`size-limits.mjs:84-88`, `:182-186`). Recorded: entry 49837 B, `upload.tsx` group 3192 B, slack 1024 B (`size-limits.mjs:8`, `:16`, `:32`).
- **F13.** `icons.ts` has chevrons and a search glass, no zoom icon (`web/src/ui/icons.ts:14`, `:31-35`).
- **F14.** Browser test today: fit, small image at own size, click on image keeps dialog open, outside click closes, focus returns (`web/e2e/image-dialog.spec.ts:50-104`). Escape: `web/e2e/a11y.spec.ts:611-621`.
- **F15.** Attached case: window about 2542 × 1206 CSS px (screenshot 5084 × 2412, read as a 2x screen). Image shown about 755 × 993. Height is the limit, over half of the window width stays unused. Post holds three layouts to compare, same width, different heights: `direction-A.png` 2080 × 2737, `direction-B.png` 2080 × 2823, `direction-C.png` 2080 × 2087 (it_9dccbb884b).

## Comparison

### Reading details

| Direction | For | Against |
|---|---|---|
| **O1.** Click-to-zoom in the dialog | Overview first, detail at the clicked spot. Place in thread stays. Works for tall, wide and large images. Opening size stays as decided. | Needs moving around and protection against closing by mistake. |
| **O2.** Viewer over the whole window | Most space. | Gains at most about 10 % per side plus the header. Attached image would grow from 993 to at most 1206 px high, still too small. Needs zoom anyway. Loses the outside click. |
| **O3.** Open at readable width, scroll down | Tall image readable at once, no extra step. | No overview first, bad for comparing layouts. Wide image stays small. On phone, width is already the limit for most images, so nothing gained. Changes the decided opening size. |
| **O4.** Original in a new tab | Least code. Browser zooms. | Leaves thread and dialog. Each image is one more tab. No way back by Escape. Behaviour differs per browser, weak on phone and by keyboard. |

### Several images of one post

| Direction | For | Against |
|---|---|---|
| **S1.** One at a time, close and open next (today) | No code. | Two steps per image, zoom and spot are lost. Hard to compare. |
| **S2.** Previous/Next in the dialog | One step per image. Same spot of A, B, C seen one after the other at same zoom. Works on phone. | Two more controls. |
| **S3.** Side by side | Direct comparison. | Each image gets smaller, the opposite of the goal. No room on phone. |
| **S4.** All images in one scrolling strip | Simple to scroll through. | Images far apart, no common spot. Conflicts with moving a zoomed image. |

### Recommendation

**O1 + S2: zoom inside the dialog, with Previous/Next for images of the same post.**

1. Fit alone cannot solve it. O2 and O3 fail for some image shapes, zoom works for all.
2. Overview then detail is how the attached case is used: see layout, then read one part.
3. Human stays in the thread, answers there.
4. Keeping zoom and spot on Next for images of the same width turns three layouts into a real comparison. Attached images have one width and three heights (F15).
5. Fewest changes to earlier decisions.

### Earlier decisions (it_ebb8630666)

| Decision | Result |
|---|---|
| Opens at own size | Stays |
| Scaled down to fit 90 % of the window | **Changed for zoomed image only.** Image may be larger than that. Dialog on a wide screen still stays within 90 % of window width and height (R2.10), sheet on phone within the window as today (R2.11). Reason: the limit is what makes details unreadable. At opening nothing changes. |
| Small image not enlarged | **Changed for zoom only.** Still opens at own size. Human may enlarge it himself. Reason: small image can hold small text too. |
| Click outside closes | Stays, also while zoomed. A move that ends outside is not a click outside (R4). |
| Escape closes, focus returns | Stays, also while zoomed: one Escape closes. |

New: click on the image zooms. Before, it did nothing.

## Goals

- **G1.** Human reads small details of any image he opens, on wide screen and phone, without leaving the page.
- **G2.** Human compares images of one post at the same spot without closing the dialog.
- **G3.** Everything works by mouse, trackpad, touch, keyboard alone and screen reader.

## Non-goals

- **NG1.** Image editing, drawing, notes on images, rotate, download button.
- **NG2.** New dependency.
- **NG3.** Whole-window mode, side by side, thumbnail strip, slideshow, swipe to next image, minimap.
  - Note 2026-12-28 (it_07c4c879c4): "swipe to next image" is outdated by it_0ca207c4b8 (human's phone test of 2026-12-26 in it_0184b09fb3, PR #290 merged 2026-12-27): on a phone a swipe left shows the next picture, a swipe right the previous one.
- **NG4.** Zoom percent display, size presets, more than one zoom button, zoom shortcut keys.
- **NG5.** Previous/Next in the Attachments card. Its files come from many places, they are no set to compare. Zoom works there.
- **NG6.** Images inside markdown text. They do not open the dialog today.
- **NG7.** Remembering zoom after the dialog closes.
- **NG8.** Changes to other dialogs, thumbnails, daemon or CLI.

## Requirements

### Requirement 1: opening

1. WHEN human opens an image from a thread post or the Attachments card THEN dialog SHALL show it at own size, scaled down only to fit within 90 % of window width and height, proportions kept.
2. Dialog SHALL NOT enlarge a small image at opening.
3. WHEN dialog opens THEN image SHALL NOT be zoomed, also if it was zoomed before closing.

### Requirement 2: zoom

1. WHEN human clicks or taps the image at opening size THEN dialog SHALL show it at detail size, with the clicked point still in view.
2. WHEN human clicks or taps a zoomed image THEN dialog SHALL return it to opening size.
3. Dialog SHALL have one visible zoom button. At opening size it zooms to detail size around the image centre, when zoomed it returns to opening size.
4. WHEN human pinches on a touch screen or trackpad over the image THEN image SHALL grow or shrink with the gesture, around the point of the gesture.
5. WHILE human pinches, size SHALL stay between opening size and 2 × own size.
6. WHEN human pinches over the image THEN page and dialog controls SHALL keep their size.
7. WHILE image is zoomed, dialog SHALL use the space it needs up to the limit in R2.10 or R2.11, and title and all controls SHALL stay visible and usable.
8. Mouse pointer over the image SHALL show whether a click zooms in or out.
9. WHEN window size or phone orientation changes THEN image at opening size SHALL follow R1.1, dialog SHALL follow R2.10 or R2.11, and controls SHALL stay reachable.
10. WHERE window is 640 px wide or more, dialog SHALL be at most 90 % of window width and at most 90 % of window height, zoomed or not.
11. WHERE window is narrower than 640 px (phone), sheet SHALL have full window width and at most full window height, zoomed or not. No part of it SHALL lie outside the window.

### Requirement 3: moving a zoomed image

1. WHILE image is zoomed and larger than the image area, human SHALL be able to reach every edge and corner of it by each of: mouse drag, wheel or two-finger trackpad scroll, one-finger touch drag, keyboard.
2. WHILE image area has focus, arrow keys SHALL move the zoomed image in that direction.
3. WHEN human drags the image THEN the drag SHALL NOT count as a click: zoom stays as it is.
4. WHEN image reaches its edge THEN page behind SHALL NOT scroll and browser SHALL NOT go back or forward.
5. Page SHALL NOT scroll sideways at any size of image or window, down to 320 px width.

### Requirement 4: closing

1. WHEN human presses and releases outside the dialog THEN dialog SHALL close, zoomed or not.
2. IF a press, drag or pinch starts inside the dialog and ends outside THEN dialog SHALL stay open.
3. IF a press starts outside and ends inside the dialog THEN dialog SHALL stay open.
4. WHEN human presses Escape once THEN dialog SHALL close, zoomed or not.
5. WHEN dialog closes THEN focus SHALL return to the thumbnail that opened it, also after Previous/Next.

### Requirement 5: several images of one post

1. WHERE dialog was opened from a post with two or more images, it SHALL show Previous and Next buttons and the position, for example "2 of 3".
2. Order SHALL be the order in the post. Files that only download SHALL NOT count.
3. WHEN human uses Next on the last image THEN first image SHALL show. Previous on the first SHALL show the last. (decided here: button never turns off under the focus, and A/B switching needs one button)
4. IF current image is zoomed and new image has the same width in pixels, whatever its height, THEN zoom and spot SHALL stay. Zoom stays = same size relative to own size. Spot stays = same image pixel at the top left of the image area.
5. IF new image is too short for that spot THEN it SHALL show its lowest part, bottom edge of image at bottom edge of image area, left-right spot unchanged. IF whole height fits in the image area THEN whole height SHALL show.
6. WHEN image changes THEN title SHALL show the new name and focus SHALL stay on the button used.
7. WHERE post has one image, or dialog was opened from the Attachments card, Previous, Next and position SHALL NOT show.
8. IF new image has another width in pixels THEN it SHALL show at opening size. (decided here: another width means another layout, for example phone beside wide screen, so the same spot shows something else)
9. IF current image is not zoomed, or the kept zoom would show new image at or below its opening size, THEN new image SHALL show at opening size.
10. WHEN human goes on from an image moved by R5.5 THEN the spot now shown SHALL count, not the earlier one. (decided here: no hidden memory of old spots)

### Requirement 6: keyboard and screen reader

1. Every function except free zoom steps SHALL work by keyboard alone: zoom in, zoom out, move, Previous, Next, close.
2. Tab SHALL stay inside the dialog and reach every control. While image is larger than the image area, Tab SHALL reach the image area too.
3. Focus SHALL be visible on every control and on the image area.
4. Zoom button SHALL be named "Zoom in" at opening size and "Zoom out" when zoomed. Other buttons SHALL be named "Previous image", "Next image", "Close".
5. Dialog and image SHALL carry the name of the image shown. Focusable image area SHALL have a name.
6. WHEN image changes by Previous/Next THEN screen reader SHALL be told new name and position once, for example "direction-B.png, 2 of 3".

### Requirement 7: look

1. Text SHALL reach contrast 4.5:1, icons, control edges and focus marks 3:1, in light and dark.
2. Contrast of a control SHALL NOT depend on the image: controls SHALL NOT lie directly on it.
3. On phone every control in the dialog SHALL have a touch area of at least 44 × 44 px.
4. At 320 px width all controls SHALL be visible without overlap. A long name may be cut in the visible title, spoken name stays whole.
5. IF system asks for reduced motion THEN zoom and image change SHALL happen without animation.

### Requirement 8: first page and size

1. First page SHALL NOT load added code. Pass = `ENTRY_MODULES` and `ENTRY_PRELOADS` in `web/scripts/size-limits.mjs` gain no line, build's size check passes, and PR diff changes no source file listed in `ENTRY_MODULES`. Entry bytes are reported (R8.3), a move without a source change is no failure (F12).
2. All code for zoom, move, Previous/Next and position SHALL load only with the image dialog, on demand as today. Group that opens the dialog (`src/threads/ThreadsTab.tsx`) MAY gain only the hand-over: list of the post's images and which one was opened.
3. PR SHALL report gzip bytes before and after for entry, `src/attach/upload.tsx`, `src/threads/ThreadsTab.tsx` and `src/attach/AttachmentsCard.tsx` groups.

## Constraints

- Changes to `web/src/attach/upload.tsx`, `web/scripts/size-limits.mjs` and `web/e2e/fake` stay small: it_41b769506c changes them too. Take main into the branch before the PR.
- Growth of a lazy group over its slack (F12): report numbers to coordinator before changing a recorded size. Never cut a function for size.
- Only needed tests. None depends on time. Extend `web/e2e/image-dialog.spec.ts` where it fits.
- Headless checks run in Chromium only (`web/playwright.config.ts:15`). Pinch on a real iPhone or Android phone stays unverified by agents, PR must say so.

## Changelog

- 2026-12-20: first version.
- 2026-12-20: coordinator changes: zoom and spot stay for same width (R5.4, R5.5, R5.8-R5.10), separate limits for dialog and phone sheet (R2.10, R2.11), checkable first-page rule (R8.1), hand-over allowed in the threads group (R8.2).
- 2026-12-28: note under NG3: swipe to next image outdated by it_0ca207c4b8 (it_07c4c879c4).
