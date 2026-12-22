feat(web): attached images show as thumbnails under a text field (it_cc925f1fde)

An image attached in a text field (New item dialog, thread composer, item description) now shows as a small thumbnail in a wrapping row under the field. Before, it showed as a text line with the file name and size. Files that are not images keep the text line.

## Today, on unfixed code (main 285656fe)

Steps: open New item. Type a message. Paste screenshot.png, claude.png, antigravity.png (refused as too large by the fake) and notes.md.

Every file shows as a text line with name and size:

![before, desktop light](docs/pr/it_cc925f1fde/before-desktop-light.png)

The new e2e test, run against the unfixed build (main 285656fe):

```
[desktop] › e2e/form-images.spec.ts:114:1 › New item: images show as thumbnails from the files in the browser; one opens the image view with stepping; URLs are freed
  Error: expect(locator).toHaveCount(expected) failed
  Locator:  getByRole('dialog', { name: 'New item' }).locator('.px-upload--thumb')
  Expected: 2
  Received: 0
  1 failed
```

Against the first version of this PR (02729df6, canvas thumbnails, CSP unchanged) it also fails: the thumbnail in the New item dialog is a `<canvas>` and no button, so it never opens (`locator.getAttribute: Test timeout of 30000ms exceeded` at `thumbs.nth(n).locator("img")`).

## Cause

`web/src/attach/upload.tsx:92-118` (`UploadRow`, documented as "No local thumbnail: pasted images show name + size only") renders every upload as name + size. It is used one row at a time by `web/src/message/MessageDialog.tsx:197`, `web/src/threads/Composer.tsx:123` and `ImageRows` in `web/src/attach/upload.tsx`.

## Fix

- CSP change (foreman ruling O1): `crates/pernix-api/src/headers.rs:14` is now `default-src 'self'; img-src 'self' blob:`. Before, it was `default-src 'self'`. Only `<img>` may load `blob:` URLs, and nothing else changes (scripts, styles, fetch and frames still `'self'` only). Why: a done upload in the New item dialog and the thread composer is only staged, and the daemon has no GET route for a staged file. The browser already holds the file, so the thumbnail and the image view show it from an object URL. The daemon tests that pin the header (`crates/pernix-daemon/tests/{auth,routes,web,attachment_headers}.rs`), the e2e fake (`web/e2e/fake/server.ts`), `web/e2e/fake.spec.ts` and `web/e2e-daemon/smoke.spec.ts` assert the new value.
- `web/src/attach/upload.tsx`: new `Uploads` list. Images (png, jpeg, gif, webp, by the file's type) go in a wrapping `.px-uploads` row of thumbnails. Other files keep `UploadRow`. The New item dialog, the composer and the description field all use it. The Attachments card (`FileRows`) is not a text field and is unchanged.
- Thumbnail: an `<img>` on an object URL of the file already in the browser (`useUrls`). No request is made. Each URL is revoked when its image is removed from the field, and all of them when the field closes.
- Name: on hover (`title`) and for screen readers (visually hidden text, which is also the open button's name).
- States per thumbnail as today: progress bar while uploading. Retry, Remove and the error text when the upload fails. Remove when done. Offline and read-only rules as before.
- Open: every thumbnail opens the existing image view (`openImage`) at that image, in every state, with Previous/Next through that field's images. The view shows them from the same object URLs (`Pic.src` in `web/src/attach/ImageView.tsx`), so no download. Images of thread posts and the Attachments card open from the attachment route as before.
- `web/src/attach/upload.css`: thumbnails are 4.5 rem squares (`object-fit: cover`), the row wraps, and each tile is at most 12 rem wide. Nothing widens the dialog.

## After

Same steps. Desktop light:

![after, desktop light](docs/pr/it_cc925f1fde/after-desktop-light.png)

Desktop dark:

![after, desktop dark](docs/pr/it_cc925f1fde/after-desktop-dark.png)

Phone (393 x 852):

![after, phone](docs/pr/it_cc925f1fde/after-phone.png)

The thumbnails look the same as in the first version (same CSS, `<img>` in place of `<canvas>`), so these three pictures stay. New: a click on a thumbnail in the New item dialog opens the image view at that image, 1 of 2, before anything is on the daemon:

![after, image view from New item, desktop light](docs/pr/it_cc925f1fde/after-view-desktop-light.png)

## Tests (one per behaviour)

- `web/src/attach/upload.test.tsx` "an image is a thumbnail from its file in the browser, named on hover and for screen readers; other files keep name + size" (goals 1, 3, 5).
- `web/src/attach/upload.test.tsx` "the object URLs are revoked when the field closes" (goal 5).
- `web/e2e/form-images.spec.ts` "New item: images show as thumbnails from the files in the browser; one opens the image view with stepping; URLs are freed" (goals 1, 2, 5): in the New item dialog, the view opens at the clicked image, steps to the second, loads under the CSP (the test fails on any CSP violation), makes no GET for the images, and Remove then closing the dialog revoke both URLs. Red before: on the first version of this PR the thumbnail was no button in this dialog. On main there are no thumbnails at all (output above).
- `crates/pernix-api/src/headers.rs` `sets_all_and_keeps_route_cache_policy` pins the new CSP.
- `web/src/attach/upload.test.tsx` "no unsafe sinks": `createObjectURL` is now allowed in `upload.tsx` only, once, fed by the image filter. The rest of the check (no `innerHTML`, `iframe`, `object`, `embed`, `data:`, `blob:` literal, no client type or size checks) is unchanged, and `ImageView.tsx` may not call it.
- Changed only to follow the new markup or data: two effect-order lines in `upload.test.tsx`, two prop lookups in `web/src/threads/composer.test.tsx`, and the paste helper in `web/e2e/form-images.spec.ts` now pastes a real 1 x 1 PNG (68 B) in place of 4 bytes. Playwright's trace recorder fetches a `blob:` image that does not decode, and the CSP refuses that fetch (`connect-src`). This happens only with tracing on and is not a CSP gap in the app.

Runs on this branch (head after this change): `pnpm typecheck` clean. `pnpm lint` clean in changed files (4 older findings elsewhere: `FormPage.tsx`, `ItemPage.tsx`, `tabs-fit.spec.ts`, `board.css`). `pnpm test` 3144 passed. `pnpm build` passed, including the size check. `pnpm e2e`: 1941 passed, 185 skipped, 6 failed on the first full run, all from 4-byte fake PNGs and the trace recorder (above). After the test data fix, `threads.spec.ts`, `a11y.spec.ts` and `form-images.spec.ts` pass with tracing on (169 passed). `cargo fmt --all --check` clean. The five CI clippy lines pass. `cargo test --workspace --all-features --no-fail-fast`: every suite passed except one, `pernix-cli --test migrate dry_run_30_specs_150_rows` ("git bootstrap timed out" while another cargo test ran on this Mac). It passed when rerun alone (38 passed). That test does not touch the CSP or the web code.

## Limits and unverified

- Goal 2 now holds in all three fields: the New item dialog, the thread composer and the description field. The first version's limit (only the description field opened, after its images reached the item) is gone. The e2e test clicks through the New item dialog only. The composer and the description field render the same `Uploads` list, and I did not click through them by hand.
- A thumbnail opens in every state, also while it uploads or after the daemon refused it: it shows the file in the browser, not what the daemon stored.
- Image type for display comes from the browser's file type. A file whose type says image but whose bytes do not decode shows an empty tile, with its states and buttons, and the view shows "Couldn't load this image." The daemon still decides what it accepts.
- An object URL lives as long as its thumbnail. A draft kept after the New item dialog closes gets new URLs when it opens again.
- Not checked on a real phone or in Safari or Firefox. Screenshots and e2e ran in headless Chromium only.
- The unfixed screenshot shows Submit enabled, the fixed ones disabled. Both versions have the same rule, which disables Submit while an upload has failed (`MessageDialog.tsx:125`). So the difference comes from when the screenshot was taken, not from this change. I did not look into it further.
