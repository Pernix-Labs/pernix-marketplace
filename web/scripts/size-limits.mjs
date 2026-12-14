// The only place for size numbers. check-size.mjs fails a part that grows more than SLACK over its size here.
// Change a line only when the build names it, and put the reason in the PR body, not here: git log holds the history.

/**
 * Bytes a part may grow before someone must look. The 46 web PRs from 2026-12-05 to 2026-12-13 moved parts they did not touch by at most 59 B.
 * @type {number}
 */
export const SLACK = 1024;

/**
 * gzip level 9 bytes of the entry and of each lazy group when its line last changed.
 * The blank lines keep two PRs that change neighbouring numbers free of merge conflicts.
 * @type {Record<string, number>}
 */
export const SIZES = {
  entry: 43989,

  "src/form/FormPage.tsx": 26882,

  "src/item/ItemPage.tsx": 23727,

  "src/move/MoveTo.tsx": 6683,

  "src/move/dialogs.tsx": 4028,

  "src/threads/ThreadsTab.tsx": 12336,

  "src/threads/Composer.tsx": 8197,

  "src/attach/AttachmentsCard.tsx": 3498,

  "src/attach/upload.tsx": 3192,

  "src/docs/DocsTab.tsx": 9570,

  "src/reports/ReportsTab.tsx": 8509,

  "src/annotate/AnnotateView.tsx": 16933,

  "src/annotate/NoteEditor.tsx": 7897,

  "src/item/stages.tsx": 4945,

  "src/item/approvals.tsx": 3390,

  "src/item/confirm.tsx": 5099,

  "src/item/ConfirmDialog.tsx": 1738,

  "src/board/search.ts": 330,

  "src/board/legacy.ts": 391,

  "src/board/swipe.ts": 515,

  "src/ui/diagram.ts": 1566466,

  "src/item/changes.tsx": 3836,

  "src/needs/NeedsPage.tsx": 6087,

  "src/project/ProjectPage.tsx": 15961,

  "src/project/CharterEditor.tsx": 7596,

  "src/project/dialogs.tsx": 3591,

  "src/project/History.tsx": 902,

  "src/system/SystemPage.tsx": 15747,

  "src/assign/AssignTab.tsx": 13527,
};

/**
 * Modules bundled into the entry. A new one costs every page load, so each needs a line.
 * @type {string[]}
 */
export const ENTRY_MODULES = [
  "index.html",
  "npm:preact/dist/preact.mjs",
  "npm:preact/hooks/dist/hooks.mjs",
  "npm:preact/jsx-runtime/dist/jsxRuntime.mjs",
  "src/app.tsx",
  "src/board/BoardPage.tsx",
  "src/board/Card.tsx",
  "src/board/Column.tsx",
  "src/board/FilterBar.tsx",
  "src/board/FilterMenu.tsx",
  "src/board/FilterSheet.tsx",
  "src/board/Rail.tsx",
  "src/board/StatusSwitcher.tsx",
  "src/board/board.css",
  "src/board/drag.ts",
  "src/board/filterbar.css",
  "src/board/filters.ts",
  "src/board/order.ts",
  "src/board/query.ts",
  "src/client/http.ts",
  "src/client/key.ts",
  "src/client/routes.ts",
  "src/client/sse.ts",
  "src/client/stream.ts",
  "src/form/lazy.tsx",
  "src/item/lazy.css",
  "src/item/lazy.tsx",
  "src/live.ts",
  "src/main.tsx",
  "src/move/flow.ts",
  "src/move/needs.ts",
  "src/move/optimistic.ts",
  "src/pages/NotFound.tsx",
  "src/pages/Open.tsx",
  "src/pages/lazy.tsx",
  "src/pages/pages.css",
  "src/router.ts",
  "src/routes.ts",
  "src/shell/AvatarMenu.tsx",
  "src/shell/HeaderSlot.tsx",
  "src/shell/MobileHeader.tsx",
  "src/shell/NoData.tsx",
  "src/shell/OfflineBanner.tsx",
  "src/shell/SessionEnded.tsx",
  "src/shell/Shell.tsx",
  "src/shell/SkipLink.tsx",
  "src/shell/TabBar.tsx",
  "src/shell/Toasts.tsx",
  "src/shell/TopBar.tsx",
  "src/shell/shell.css",
  "src/store.ts",
  "src/text/labels.ts",
  "src/text/never.ts",
  "src/text/rules.ts",
  "src/theme.ts",
  "src/time.ts",
  "src/ui/Assignee.tsx",
  "src/ui/Avatar.tsx",
  "src/ui/Banner.tsx",
  "src/ui/BottomSheet.tsx",
  "src/ui/Button.tsx",
  "src/ui/Checkbox.tsx",
  "src/ui/CodeBlock.tsx",
  "src/ui/Connection.tsx",
  "src/ui/CountBadge.tsx",
  "src/ui/Dialog.tsx",
  "src/ui/DocPips.tsx",
  "src/ui/EmptyState.tsx",
  "src/ui/ErrorPage.tsx",
  "src/ui/FlagChip.tsx",
  "src/ui/Icon.tsx",
  "src/ui/IconButton.tsx",
  "src/ui/LogoMark.tsx",
  "src/ui/Menu.tsx",
  "src/ui/NavItem.tsx",
  "src/ui/Overlay.tsx",
  "src/ui/Popover.tsx",
  "src/ui/Skeleton.tsx",
  "src/ui/StatusChip.tsx",
  "src/ui/Toast.tsx",
  "src/ui/TypeChip.tsx",
  "src/ui/atoms.css",
  "src/ui/icons.ts",
  "src/ui/media.ts",
  "src/ui/onScreen.ts",
  "src/ui/status.css",
  "src/ui/toasts.ts",
  "src/ui/ui.css",
  "vite/modulepreload-polyfill.js",
  "vite/preload-helper.js",
];

/**
 * Files the entry lists for preloading before its `import()` calls, without their hash. Each name costs entry bytes.
 * @type {string[]}
 */
export const ENTRY_PRELOADS = [
  "FormPage.css",
  "FormPage.js",
  "ItemPage.css",
  "ItemPage.js",
  "MarkdownEditor.css",
  "MarkdownEditor.js",
  "MarkdownHtml.css",
  "MarkdownHtml.js",
  "MoveTo.css",
  "MoveTo.js",
  "NeedsPage.css",
  "NeedsPage.js",
  "PathLink.js",
  "Pickers.css",
  "Pickers.js",
  "ProjectPage.css",
  "ProjectPage.js",
  "Radio.js",
  "Select.js",
  "SystemPage.css",
  "SystemPage.js",
  "Tabs.css",
  "Tabs.js",
  "TextField.js",
  "Textarea.js",
  "assign.js",
  "controls.css",
  "dialogs.js",
  "guard.js",
  "legacy.js",
  "model.js",
  "model.js",
  "pre.js",
  "search.js",
  "settings.js",
  "swipe.js",
  "title.js",
  "useItem.js",
];
