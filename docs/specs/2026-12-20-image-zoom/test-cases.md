---
status: approved
createdAt: 2026-12-20T12:57:26Z
updatedAt: 2026-12-20T16:12:23Z
approvedAt: 2026-12-20T16:15:01Z
---

# Test cases: Read the details of a tall or large image

**Spec ID:** 2026-12-20-image-zoom

By hand, headless Chromium, on branch head after code review.

**Unverified here, PR must name them:** pinch and rotation on a real phone; Safari; Firefox; trackpad swipe back/forward at an image edge; spoken output of a screen reader (only its DOM text is read).

## Preconditions

Checkout at branch head, clean. `bash`, `node` 22. Hard timeout on every command. No fixed waits: wait on page state.

Never: real `orca`, `claude`, `agy`, `opencode`; installed `pernixd`, its data dir, its service. **`pernix` and `pernixd` fall back to the installed Orca app when no `orca` is on `PATH`** (`crates/pernix-orca/src/cli.rs:292`): start only with `w1`, which puts the fake first and prints `STOP` if another `orca` is found. `STOP` = end the run.

1. `mktemp -d /tmp/pzq.XXXXXX`, note printed path.
2. In checkout, one `bash` for all cases. Builds a copy in scratch, checkout stays clean. `pnpm store path` must print a path under `$X`, else stop.

   ```bash
   export X=<printed path> R=$PWD PATH="$HOME/.cargo/bin:$PATH"
   unset CLAUDE_CONFIG_DIR ORCA_TERMINAL_HANDLE ORCA_PANE_KEY ORCA_WORKTREE_ID ORCA_USER_DATA_PATH
   unset ORCA_AGENT_LAUNCH ORCA_AGENT_LAUNCH_TOKEN
   export W=$X/src K=$X/kit NEW=$X/t-new BASE=$(git merge-base HEAD origin/main)
   export pnpm_config_store_dir=$X/ps pnpm_config_cache_dir=$X/pc pnpm_config_verify_deps_before_run=false
   export PLAYWRIGHT_BROWSERS_PATH=$W/web/.cache/ms-playwright
   mkdir -p $W $X/base $K/rig/src/bin; git archive HEAD | tar -x -C $W; git archive $BASE | tar -x -C $X/base
   for d in 2026-12-18-priority-size 2026-12-19-board-cards 2026-12-20-image-zoom; do
     awk -v x="$X/" '/^```[a-z]+ kit\//{f=x $2; printf "" > f; next} /^```$/{f=""} f{print > f}' docs/specs/$d/test-cases.md
   done
   printf '. $K/more\n. $K/zoom\n' >> $K/lib
   sed "s|@W@|$W|" $K/rig/Cargo.toml > $K/rig/c && mv $K/rig/c $K/rig/Cargo.toml; cp Cargo.lock $K/rig/
   (cd $W/web && pnpm store path && pnpm install --frozen-lockfile && pnpm run build && node scripts/e2e.mjs install)
   CARGO_TARGET_DIR=$K/rig-t cargo build --manifest-path $K/rig/Cargo.toml
   (cd $W && PERNIX_WEB=require CARGO_TARGET_DIR=$NEW cargo build --locked -p pernix-cli --bin pernix \
     -p pernix-daemon --bin pernixd -p pernix-orca --features pernix-orca/fake --bin fake-orca)
   node $K/pics.mjs
   ```

3. One daemon and one item for TC1-TC9, no case changes data:

   ```bash
   export Q=$(mktemp -d $X/c.XXXX); . $K/lib; w1 $NEW
   export I=$(item zoom)
   export ABC=$(posts $I direction-A direction-B direction-C) MIX=$(posts $I direction-A flat other)
   export NAME=$(posts $I $LONG black) ONE=$(posts $I direction-A)
   card $I direction-A wide near small
   ```

   Post page: `/items/$I/threads?thread=<ABC, MIX, NAME or ONE>`. Attachments card: `/items/$I`.

4. Steps file per case: `export default async ({ page }) => {...}`, run `WIDTHS=1440 node $K/ui.mjs <file>`. Phone: `WIDTHS=390`, touch context, 390 x 860. Other windows: `page.setViewportSize`. `PAGE ERROR` line fails the case.
5. `const z = await import(process.env.K + "/z.mjs")`. `z.ready(page, "<name>.png")` after every open, zoom, Next and window change: waits for the loaded, still image, returns the numbers.

   | Value | Meaning |
   | --- | --- |
   | `scale` | 1 = own size |
   | `spot` | image pixel at top left of image area. Negative = empty space beside image |
   | `edges` | `true` = this image edge is inside the image area |
   | `img`, `area`, `dialog`, `controls` | boxes in CSS px |

   `z.under(page, x, y)` = image pixel under a window point, `z.where` the reverse. "Middle" = middle of image area.

Pictures: label `x,y` (12 px text) every 80 px at its own pixel, red frame on all four edges. Pixels: `direction-A` 2080 x 2737, `direction-B` 2080 x 2823, `direction-C` 2080 x 2087, `flat` 2080 x 600, `other` 1200 x 2400, `wide` 6000 x 400, `near` 1300 x 660, `small` 40 x 30, `black` and the long name 2080 x 2737.

**In every reading of every case:** `sideways` 0, `pageZoom` 1, every control inside the dialog, dialog inside the window. Tolerance 2 px, `scale` 0.01, where no other is named. Take a screenshot at each state and look at it.

Cleanup: `stop_all`, then `rm -rf <printed path>`, literal path.

## Cases

### TC1 Read and compare three tall layouts

Covers: R1.1, R2.1, R2.7, R2.10, R5.1, R5.4-R5.6, R5.10

Window 2542 x 1206, post `ABC`.

1. Click thumbnail `direction-A.png`. Try to read the labels.
2. Click the point of image pixel 1000,1200 (`z.where`).
3. Next, Next, Next.
4. Wheel down over the image to its bottom edge, no tick after it: `while (!(await z.ready(page, "direction-A.png")).edges.bottom) await page.mouse.wheel(0, 100)`. Ticks sent past the edge move the next image for about 300 ms. Next, Next, Next.

Expected:

- Step 1: "1 of 3", whole image, about 715 x 941, labels not readable.
- Step 2: `scale` 1, clicked pixel within 30 px of its window point, label `960,1200` readable in a screenshot at device scale 1. Dialog at most 2288 x 1085.
- Step 3: B, C, A with "2 of 3", "3 of 3", "1 of 3", title follows. `scale` 1 and the same `spot` (about y 786) all four times, same label row at the top.
- Step 4: A and B at y 1796. C at y 1146 with its bottom edge at the bottom of the area. Then A at 1146, not 1796. `spot` x never changes.
- Focus is on Next after each Next.

### TC2 Every shape from the Attachments card

Covers: R1.1-R1.3, R2.1-R2.6, R2.8, R5.7

Window 1440 x 900, Attachments card. Each of the four images:

1. Open. Read size and `cursor`.
2. Click the middle. Click again.
3. Press the zoom button. Read its name before and after.
4. `z.trackpad(page, <middle>, 60)`, then `-90`.
5. Click to zoom, Escape, open again.

Then: `wide`, click 900 px right of its left edge. `direction-A` opened fresh, no wheel before (a running wheel scroll moves the image), `z.trackpad(page, <middle>, 5)`, compare `z.under` of the middle before and after. Open the one image of post `ONE`.

Expected:

| Image | Opening, CSS px | After click or button |
| --- | --- | --- |
| `direction-A` | 506 x 666 | `scale` 1 |
| `wide` | 1246 x 83 | `scale` 1 |
| `near` | 1246 x 633 | `scale` 2 |
| `small` | 40 x 30 | `scale` 2 (80 x 60) |

- Second click: opening size again. Button "Zoom in" at opening size, "Zoom out" when zoomed. Pointer `zoom-in`, then `zoom-out`.
- Step 3 keeps the image centre in the middle.
- Step 4 stops at `scale` 2, then at opening size. Controls keep their size.
- Step 5 opens at opening size.
- `wide`: image pixel about 4333 stays under the pointer, its label is readable.
- 5 pinch steps: size x 1.1 or more, pixel under the middle moves less than 15 image pixels.
- No Previous, Next or position, in card and in `ONE`.

### TC3 Move a zoomed image by mouse and wheel

Covers: R3.1, R3.3, R3.4

Window 1440 x 900, `direction-A` in the Attachments card, page scrolled so that it can move both ways.

1. Click the middle. `z.drag` by -200,-150 from the middle.
2. Drag again and again to the bottom right corner, then to the top left one.
3. Wheel down and right to the bottom right corner, then 4 more times each way. Same at the top left.
4. Shrink to opening size, wheel over the image.

Expected: step 1 moves `spot` by +200,+150, `scale` stays 1 after every drag. Each corner reached: both `edges` `true`, red frame visible. `pageY` and `path` never change, also in step 4.

### TC4 Close on purpose only

Covers: R4.1-R4.4

Window 1440 x 900, post `ABC`, `direction-A`. Outside = 40,450 and 40,700. Each row at opening size and zoomed, `z.drag` from press to release:

| Press | Release | Dialog |
| --- | --- | --- |
| image | outside | stays |
| title | outside | stays |
| outside | image | stays |
| outside | title | stays |
| 40,450 | 40,700 | closes |
| plain click 40,450 | | closes |
| Escape, once | | closes |

Expected: as table, and `scale` is the same after each "stays".

### TC5 Post with other shapes and files

Covers: R5.2, R5.3, R5.5, R5.8-R5.10

Window 1440 x 900, post `MIX`, open `direction-A`.

1. Click the middle, drag by +100,-100. Next.
2. Previous. Previous. Next.
3. `z.trackpad(page, <middle>, 5)`, so `scale` is about 0.40. Next.
4. `z.notImage(page, "flat.png")`, load page again, open `direction-A`, Next, Next.
5. `page.unroute("**/api/items/*")`, let the address of `flat.png` fail (`page.route(<src>, r => r.abort())`), load page again, open `direction-A`, Next, Next.

Expected:

- Step 1: `spot` about 317,1134. `flat` then at `scale` 1, whole height visible, x still 317.
- Step 2: A at x 317, y 0. Then `other`, "3 of 3", at opening size 333 x 666. Then A, "1 of 3", at opening size.
- Step 3: `flat` at opening size, 1246 x 359.
- Step 4: "1 of 2", then `other` "2 of 2", then A. `flat.png` is a download link in the post.
- Step 5: a message instead of the image, "2 of 3". Next shows `other`.

### TC6 Keyboard alone

Covers: R2.3, R3.1, R3.2, R4.4, R4.5, R6.1-R6.6

Window 1440 x 900, post `ABC`. No mouse. Read `focus` after every key, screenshot of every focused element.

1. Focus thumbnail `direction-A.png`, Enter. Tab through once round, then Shift+Tab once round.
2. Zoom button by Space. Tab once round.
3. On the image area: each arrow once, then each arrow until its edge.
4. Record each text change of `[role=status]` (MutationObserver). Next by Enter twice, Previous once.
5. Zoom button by Enter. Zoom in again. Escape once.

Expected:

- Step 1: "Close", "Previous image", "Next image", "Zoom in", then "Close" again. Never outside the dialog. Image area is no stop.
- Step 2: button "Zoom out". Image area is a stop now and has a name.
- Step 3: image moves in the direction of the key, all four edges reached.
- Step 4: `direction-B.png, 2 of 3`, `direction-C.png, 3 of 3`, `direction-B.png, 2 of 3`, each once, nothing at opening. Dialog name and `alt` = name shown. Focus stays on the button used.
- Step 5: "Zoom in" and opening size, then zoomed, then closed. Focus on thumbnail `direction-A.png`, though B was shown last.
- Focus mark visible on every stop, also on the image area, not cut off.

### TC7 Phone by touch

Covers: R2.1, R2.2, R2.4-R2.6, R2.11, R3.1, R3.3, R4.1, R4.2, R7.3

`WIDTHS=390`, post `ABC`. Tap = `page.touchscreen.tap`.

1. Tap thumbnail `direction-A.png`. Read all boxes.
2. Tap image pixel 1000,1500. Tap the middle.
3. `z.pinch(page, <middle>, 80, 240)`. Compare `z.under` of the middle before and after.
4. Pinch 40 to 320 twice, then 320 to 40 twice.
5. Tap to zoom. One-finger drags (`z.touch(page, z.line(a, b))`) to right, bottom, left, top edge.
6. From inside the image to y 5, above the sheet: one-finger drag, then a pinch with one finger ending there.
7. Tap 20,20.

Expected:

- Step 1: sheet 390 wide, at most 860 high. Image 351 x 462. Every control at least 44 x 44.
- Step 2: `scale` 1, tapped pixel within 5 image pixels of its window point. Then opening size.
- Step 3: size x 3 (`scale` about 0.51), pixel under the middle moves less than 15 image pixels.
- Step 4: stops at 2, then at opening size.
- Step 5: all four edges reached, `scale` stays 1.
- Step 6: sheet stays open both times. Step 7: closes.

### TC8 Rotate the phone, change the window, down to 320 px

Covers: R2.9-R2.11, R3.5, R4.5, R7.3, R7.4

1. `WIDTHS=390`, post `ABC`, `direction-A`: tap to zoom, pinch 100 to 150. Window 860 x 390, then 390 x 860.
2. Same turn at opening size.
3. `WIDTHS=1440`, post `ABC`: open `direction-A`, click the middle, Next. Window 1440 x 900, 700 x 900, 600 x 900, 320 x 700, 1440 x 900.
4. At 320 x 700: zoom button, then Escape.
5. Post `NAME` at 320 x 700, open the long name.

Expected:

- Dialog stays open in every window. Zoomed: `scale` and `spot` stay. Opening size: whole image fits again.
- 640 px or wider: dialog at most 90 % of window width and height. Narrower: sheet has full window width, at most full height.
- 600 and 320: every control at least 44 x 44, all visible, no two boxes overlap.
- Step 4: focus on thumbnail `direction-A.png`.
- Step 5: title cut, Close beside it. Dialog name is the whole name.

### TC9 Light, dark and reduced motion

Covers: R7.1, R7.2, R7.5

Post `NAME`, 1440 x 900 and 320 x 700, `page.emulateMedia` with `colorScheme` light and dark, `reducedMotion: "reduce"`.

1. Open the long name (white image), zoom in. `z.contrast(page)` with focus on each control and on the image area by Tab, and with the pointer over each control.
2. Next (black image). Same.
3. In one `page.evaluate`: click the zoom button, wait one `requestAnimationFrame`, read image box and `document.getAnimations()`. Compare with `z.ready`.

Expected:

- Title, position and zoom button text at least 4.5. Icons and focus mark at least 3. Write down the lowest value per mode. Any visible control edge (border) at least 3 against its background, none is fine.
- Values are the same with white and black image. No control box overlaps `area`.
- Step 3: final size at once, no animation on dialog or image.

### TC10 First page and sizes

Covers: R8.1-R8.3

1. `(cd $X/base/web && pnpm install --frozen-lockfile)`.
2. Base and head the same way, each into its own folder: `check-size.mjs` deletes `.vite` of the folder it reads, so it cannot run on the `dist` of `pnpm run build`. `dist` stays as built.

   ```bash
   for d in base src; do (cd $X/$d/web && pnpm exec vite build --outDir $X/size-$d >/dev/null 2>&1 &&
     node scripts/check-size.mjs $X/size-$d > $X/size-$d.txt; echo "$d exit $?"
     grep -E ' (entry|src/(attach/upload|threads/ThreadsTab|attach/AttachmentsCard)\.tsx) \(' $X/size-$d.txt); done
   ```

3. `node $K/entry.mjs`.
4. 1440 x 900: record script and style requests. Load board, item page, post `ABC`. Click a thumbnail.

Expected:

- Step 2: `src` (head) exits 0, four rows for each. PR has the same four numbers before and after.
- Step 3: prints `added: none` and `changed: none`.
- Step 4: no `upload-*` file before the click, `upload-*` after it.

## Kit

Plus `kit/lib`, `kit/world.py`, `kit/ui.mjs`, `kit/rig` of `docs/specs/2026-12-18-priority-size/test-cases.md` and `kit/more` (`w1`) of `docs/specs/2026-12-19-board-cards/test-cases.md`.

```bash kit/zoom
# Sourced after kit/lib. Needs kit/pics once: node $K/pics.mjs
P=$X/pics LONG=$(printf "a-very-long-file-name-of-a-layout-%.0s" 1 2 3)end
# item <title>: Planned Task, long description so the page behind can scroll; prints its id
item() { python3 -c 'print("line\n\n" * 80)' > $Q/d.md; fnew task planned "$1" --size tiny --category feature; }
# posts <id> <picture>...: one thread, one post with these pictures in this order; prints thread id
posts() { local i=$1 a=() f; shift; for f in "$@"; do a+=(--image $P/$f.png); done
  fm thread open $i --title pics --body pics "${a[@]}" >/dev/null
  fm item show $i --json | python3 -c 'import json,sys; print(json.load(sys.stdin)["threads"][-1]["id"])'; }
# card <id> <picture>...: pictures in the Attachments card
card() { local i=$1 f; shift; for f in "$@"; do fm item attach $i $P/$f.png >/dev/null; done; }
```

```js kit/pics.mjs
// node pics.mjs: writes $X/pics/*.png. Every 80 px a 12 px label "x,y" in own pixels, 6 px red frame at the edges
import { mkdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
const { chromium } = createRequire(process.env.W + "/web/package.json")("@playwright/test");
const dir = process.env.X + "/pics";
const LONG = "a-very-long-file-name-of-a-layout-".repeat(3) + "end";
const PICS = {
  "direction-A": [2080, 2737, "#fff"], "direction-B": [2080, 2823, "#eef6ff"], "direction-C": [2080, 2087, "#fff6e5"],
  flat: [2080, 600, "#eefbea"], other: [1200, 2400, "#f6eefb"], wide: [6000, 400, "#fff"], near: [1300, 660, "#fff"],
  small: [40, 30, "#39c"], black: [2080, 2737, "#000"], [LONG]: [2080, 2737, "#fff"],
};
mkdirSync(dir, { recursive: true });
const browser = await chromium.launch();
const page = await browser.newPage();
for (const [name, [w, h, bg]] of Object.entries(PICS)) {
  const url = await page.evaluate(([w, h, bg]) => {
    const c = Object.assign(document.createElement("canvas"), { width: w, height: h });
    const g = c.getContext("2d");
    g.fillStyle = bg; g.fillRect(0, 0, w, h);
    if (w > 100) {
      g.fillStyle = bg === "#000" ? "#fff" : "#222"; g.font = "12px sans-serif"; g.textBaseline = "top";
      for (let y = 0; y < h; y += 80) for (let x = 0; x < w; x += 80) g.fillText(`${x},${y}`, x + 8, y + 8);
      g.strokeStyle = "red"; g.lineWidth = 6; g.strokeRect(3, 3, w - 6, h - 6);
    }
    return c.toDataURL("image/png");
  }, [w, h, bg]);
  writeFileSync(`${dir}/${name}.png`, Buffer.from(url.split(",")[1], "base64"));
}
await browser.close();
```

```js kit/z.mjs
// const z = await import(process.env.K + "/z.mjs")
import { createRequire } from "node:module";
const { expect } = createRequire(process.env.W + "/web/package.json")("@playwright/test");
// st(page): everything the cases measure. Sizes in CSS px, `spot` and `under()` in image pixels.
export const st = (page) => page.evaluate(() => {
  const r = (e) => { const b = e.getBoundingClientRect(); return { x: b.x, y: b.y, w: b.width, h: b.height }; };
  const d = document.querySelector("[role=dialog]");
  const de = document.documentElement;
  const name = (e) => e && (e.getAttribute("aria-label") || e.textContent.trim() || e.querySelector?.("img")?.alt || e.tagName);
  const out = {
    win: [innerWidth, innerHeight], sideways: Math.max(0, de.scrollWidth - de.clientWidth),
    pageZoom: visualViewport.scale, pageY: scrollY, path: location.pathname, focus: name(document.activeElement), open: !!d,
  };
  const img = d?.querySelector("img");
  if (!d) return out;
  Object.assign(out, {
    name: d.getAttribute("aria-label") ?? d.querySelector("h2")?.textContent, dialog: r(d),
    position: d.textContent.match(/\d+ of \d+/)?.[0] ?? null, status: d.querySelector("[role=status]")?.textContent ?? null,
    controls: Object.fromEntries([...d.querySelectorAll("button")].map((b) => [name(b), r(b)])),
  });
  if (!img?.naturalWidth) return out;
  const a = img.parentElement;
  const b = r(img), v = r(a), scale = b.w / img.naturalWidth;
  // Image pixel at the top left of the image area. Negative = empty space beside the image.
  const spot = [(v.x + a.clientLeft - b.x) / scale, (v.y + a.clientTop - b.y) / scale].map((n) => Math.round(n * 10) / 10);
  return Object.assign(out, {
    alt: img.alt, scale, img: b, area: v, spot, cursor: getComputedStyle(img).cursor, areaTab: a.tabIndex, areaName: a.getAttribute("aria-label"),
    // Edges of the image inside the image area
    edges: { left: b.x >= v.x - 1, top: b.y >= v.y - 1, right: b.x + b.w <= v.x + v.w + 1, bottom: b.y + b.h <= v.y + v.h + 1 },
  });
});
// Image pixel under a window point
export const under = async (page, x, y) => { const s = await st(page); return [(x - s.img.x) / s.scale, (y - s.img.y) / s.scale]; };
// Window point of an image pixel
export const where = async (page, x, y) => { const s = await st(page); return [s.img.x + x * s.scale, s.img.y + y * s.scale]; };
// Press at a, move in 10 steps, release at b. Points are [x, y] in the window
export async function drag(page, a, b) {
  await page.mouse.move(...a); await page.mouse.down(); await page.mouse.move(...b, { steps: 10 }); await page.mouse.up();
}
// Trackpad pinch as Chromium reports it: wheel with Control. n > 0 grows
export async function trackpad(page, at, n) {
  await page.mouse.move(...at); await page.keyboard.down("Control");
  for (let i = 0; i < Math.abs(n); i++) await page.mouse.wheel(0, n > 0 ? -10 : 10);
  await page.keyboard.up("Control");
}
// Touches through CDP: each path = [[x, y], ...], all paths of one length. One path = drag, two = pinch
export async function touch(page, ...paths) {
  const cdp = await page.context().newCDPSession(page);
  const at = (i) => paths.map((p, id) => ({ x: p[i][0], y: p[i][1], id }));
  await cdp.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(0) });
  for (let i = 1; i < paths[0].length; i++) await cdp.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(i) });
  await cdp.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
  await cdp.detach();
}
export const line = (a, b, n = 10) => Array.from({ length: n + 1 }, (_, i) => [a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n]);
// Pinch around [x, y], finger distance d0 -> d1, fingers side by side
export const pinch = (page, [x, y], d0, d1) =>
  touch(page, line([x - d0 / 2, y], [x - d1 / 2, y]), line([x + d0 / 2, y], [x + d1 / 2, y]));
// Waits until image <name> is loaded and two readings, two frames apart, are equal. Returns st()
export async function ready(page, name, ok = () => true) {
  let last, same;
  await expect.poll(async () => {
    const s = await st(page);
    const done = await page.evaluate(() => new Promise((f) => requestAnimationFrame(() => requestAnimationFrame(() => {
      const i = document.querySelector("[role=dialog] img");
      f(!!i?.complete && i.naturalWidth > 0 && getComputedStyle(i).visibility === "visible");
    }))));
    last = await st(page);
    same = done && last.name === name && JSON.stringify(s) === JSON.stringify(last) && ok(last);
    return same;
  }).toBe(true);
  return last;
}
// Contrast of every text and icon of the open dialog, and of the focus mark of the focused element
export const contrast = (page) => page.evaluate(() => {
  const c = Object.assign(document.createElement("canvas"), { width: 1, height: 1 }).getContext("2d", { willReadFrequently: true });
  const over = (...layers) => { c.clearRect(0, 0, 1, 1); for (const l of layers) { c.fillStyle = l; c.fillRect(0, 0, 1, 1); } return [...c.getImageData(0, 0, 1, 1).data].slice(0, 3); };
  const bgs = (e) => { const o = []; for (; e; e = e.parentElement) o.unshift(getComputedStyle(e).backgroundColor); return ["#fff", ...o]; };
  const lum = (p) => p.map((v) => v / 255).map((v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4)).reduce((s, v, i) => s + v * [0.2126, 0.7152, 0.0722][i], 0);
  const ratio = (e, color, bg) => { const [a, b] = [lum(over(...bgs(bg), color)), lum(over(...bgs(bg)))].sort((x, y) => y - x); return Math.round(((a + 0.05) / (b + 0.05)) * 100) / 100; };
  const d = document.querySelector("[role=dialog]"), out = {};
  for (const e of d.querySelectorAll("h2, button, [class*=foot] span:not([role=status])")) {
    const t = e.querySelector("span") && e.tagName === "H2" ? e.querySelector("span") : e;
    out[e.getAttribute("aria-label") ?? e.textContent.trim()] = ratio(t, getComputedStyle(t).color, t);
  }
  const f = document.activeElement, s = getComputedStyle(f);
  out.focus = [f.getAttribute("aria-label") ?? f.textContent, s.outlineStyle, s.outlineWidth, ratio(f, s.outlineColor, f.parentElement)];
  return out;
});
// Pretends that <name> is a file that only downloads: the daemon refuses such a file in a post
export const notImage = (page, name) => page.route("**/api/items/*", async (r) => {
  if (r.request().method() !== "GET") return r.fallback();
  const res = await r.fetch(), v = await res.json();
  for (const a of v.attachments ?? []) if (a.name === name) a.media = "markdown";
  await r.fulfill({ response: res, json: v });
});
```

```js kit/entry.mjs
// node entry.mjs: entry lists of head against base, and entry modules whose source the branch changed
import { existsSync, readFileSync } from "node:fs";
const [head, base] = [process.env.W, process.env.X + "/base"].map((d) => d + "/web");
const [h, b] = await Promise.all([head, base].map((d) => import(d + "/scripts/size-limits.mjs")));
const added = ["ENTRY_MODULES", "ENTRY_PRELOADS"].flatMap((k) => h[k].filter((x) => !b[k].includes(x)));
const src = (d, f) => (existsSync(`${d}/${f}`) ? readFileSync(`${d}/${f}`, "utf8") : null);
const changed = h.ENTRY_MODULES.filter((f) => src(head, f) !== src(base, f));
const unread = h.ENTRY_MODULES.filter((f) => src(head, f) === null);
console.log("added:", added.join(", ") || "none");
console.log("changed:", changed.join(", ") || "none");
console.log("modules:", h.ENTRY_MODULES.length, "without a file:", unread.join(", ") || "none");
```

## Changelog

- 2026-12-20: first version. Kit and steps of TC1-TC9 dry-run against a throwaway build of the design, numbers come from it. TC10: only the request check on the post page and `entry.mjs` were tried.
- 2026-12-20: after the QA run. TC10 steps 1-2: sizes from a separate build, base and head alike. TC1 step 4: no wheel tick past the edge before Next. Both tried.
