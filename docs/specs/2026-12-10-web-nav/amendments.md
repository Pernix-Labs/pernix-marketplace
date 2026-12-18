# Amendments: web-nav

**Spec ID:** 2026-12-10-web-nav
**Requirements:** [requirements.md](./requirements.md)

Record-only. `requirements.md` is approved and frozen, so changes after approval are listed here. Where this file and a frozen doc disagree, this file wins.

## AM1 Item page Back opens the board (human ruling 2026-12-18)

Ruling, quoted:

> In an open item page, the "Back" chevron icon should always you back to the board

Human, item it_07041bfbdc, 2026-12-18.

Item description, quoted:

> The back chevron on an item page always opens the board. Keep the board's project filter as the fallback does today (`/board?project=<key>` when the item has a project, else `/board`).

Superseded text, for the item page only:

- **R5.6 (requirements.md:141).** The item page Back control no longer calls `history.back()` when there is an in-app previous entry. It always goes to `/board?project=<key>`, or `/board` when the item has no project, on desktop and mobile.
- **AM1 (requirements.md:55).** Its "R5.6 behaviour" for the item page is the rule above.
- **D3 (requirements.md:48).** Back is no longer history on the item page.

Unchanged: the browser's own back button, and the item form's Back, which still uses history when it came from the app.

Implementation: PR 191, item it_07041bfbdc, branch `avataraps/it_07041bfbdc-1`. The desktop chevron is `web/src/item/Header.tsx` and the mobile one is `web/src/shell/MobileHeader.tsx`.
