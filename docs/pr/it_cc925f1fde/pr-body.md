feat(web): attached images show as thumbnails under a text field (it_cc925f1fde)

An image attached in a text field (New item dialog, thread composer, item description) now shows as a small thumbnail in a wrapping row under the field. Before, it showed as a text line with the file name and size. Files that are not images keep the text line.

## Today, on unfixed code (main 285656fe)

Steps: open New item. Type a message. Paste screenshot.png, claude.png, antigravity.png (refused as too large by the fake) and notes.md.

Every file shows as a text line with name and size:

![before, desktop light](docs/pr/it_cc925f1fde/before-desktop-light.png)

The new e2e test, run against the unfixed build:

```
[desktop] › e2e/form-images.spec.ts:106:1 › uploaded images show as thumbnails drawn in the browser; one opens the image view with stepping
  Error: expect(locator).toHaveCount(expected) failed
  Expected: 2
  Received: 0
  1 failed
```

## Cause

`web/src/attach/upload.tsx:92-118` (`UploadRow`, documented as "No local thumbnail: pasted images show name + size only") renders every upload as name + size. It is used one row at a time by `web/src/message/MessageDialog.tsx:197`, `web/src/threads/Composer.tsx:123` and `ImageRows` in `web/src/attach/upload.tsx`.

## Fix

- `web/src/attach/upload.tsx`: new `Uploads` list. Images (png, jpeg, gif, webp, by the file's type) go in a wrapping `.px-uploads` row of thumbnails. Other files keep `UploadRow`. The New item dialog, the composer and the description field all use it. The Attachments card (`FileRows`) is not a text field and is unchanged.
- Thumbnail: drawn on a `<canvas>` from the file already in the browser with `createImageBitmap`, scaled to 160 px at most. The bitmap is closed right after drawing, or when the field closes before it decodes. No request is made. The CSP (`default-src 'self'`) and the "no unsafe sinks" check stay unchanged: no blob: or data: URLs.
- Name: on hover (`title`) and for screen readers (visually hidden text, which is also the open button's name).
- States per thumbnail as today: progress bar while uploading. Retry, Remove and the error text when the upload fails. Remove when done. Offline and read-only rules as before.
- Open: a thumbnail opens the existing image view (`openImage`) once its image is an attachment of the item, with Previous/Next through that field's images. `ImageView` and `display` now take only `id`, `name` and `media`.
- `web/src/attach/upload.css`: thumbnails are 4.5 rem squares (`object-fit: cover`), the row wraps, and each tile is at most 12 rem wide. Nothing widens the dialog.

## After

Same steps. Desktop light:

![after, desktop light](docs/pr/it_cc925f1fde/after-desktop-light.png)

Desktop dark:

![after, desktop dark](docs/pr/it_cc925f1fde/after-desktop-dark.png)

Phone (393 x 852):

![after, phone](docs/pr/it_cc925f1fde/after-phone.png)

## Tests (one per behaviour)

- `web/src/attach/upload.test.tsx` "an image is a thumbnail named on hover and for screen readers; other files keep name + size" (goals 1, 3).
- `web/src/attach/upload.test.tsx` "a thumbnail opens the image view only once its image is on the item" (goal 2).
- `web/src/attach/upload.test.tsx` "the bitmap is closed, also when the field closes before it decodes" (goal 5).
- `web/e2e/form-images.spec.ts` "uploaded images show as thumbnails drawn in the browser; one opens the image view with stepping" (goals 1, 2, 5: no `/attachments/` request before the click). Red on unfixed code (above), green after.
- Changed only to follow the new markup: two effect-order lines in `upload.test.tsx` and two prop lookups in `web/src/threads/composer.test.tsx`.

Runs on this branch: `pnpm typecheck` clean. `pnpm lint` clean in changed files (4 older findings elsewhere). `pnpm test` 3145 passed. `pnpm build` passed, including the size check. `pnpm e2e` 1947 passed, 185 skipped, 0 failed. Cargo: no Rust change; the results of `cargo fmt --check`, the CI clippy lines and `cargo test --workspace --all-features --no-fail-fast` are in the worker report.

## Limits and unverified

- Coordinator ruling (CSP unchanged): the image view keeps `<img>` on the daemon's attachment URL. So a thumbnail opens only when its image is an attachment of the item, which is the description field after "Images are added to the item". In the New item dialog and the thread composer, a done upload is only staged (`POST /api/messages/uploads`, `POST /api/items/{id}/uploads`). The daemon has no GET route for a staged file, so those thumbnails never open. Goal 2 holds only for the description field. After Reply, the posted image opens from the thread post as before.
- A thumbnail is not clickable while it uploads or after a failure.
- Image type for display comes from the browser's file type. A file whose type says image but whose bytes do not decode shows an empty tile, with its states and buttons. The daemon still decides what it accepts.
- Not checked on a real phone or in Safari or Firefox. Screenshots and e2e ran in headless Chromium only.
- The unfixed screenshot shows Submit enabled, the fixed ones disabled. Both versions have the same rule, which disables Submit while an upload has failed (`MessageDialog.tsx:125`). So the difference comes from when the screenshot was taken, not from this change. I did not look into it further.
