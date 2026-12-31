// The only place for size numbers. check-size.mjs fails a part that grows more than SLACK over its size here.
// Change a line only when the build names it or its part shrank by more than SLACK, and put the reason in the PR body, not here: git log holds the history.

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
  entry: 60210,

  "src/form/FormPage.tsx": 33277,

  "src/item/ItemPage.tsx": 32235,

  "src/move/MoveTo.tsx": 7750,

  "src/move/dialogs.tsx": 5105,

  "src/threads/ThreadsTab.tsx": 13390,

  "src/threads/Composer.tsx": 8197,

  "src/attach/AttachmentsCard.tsx": 4738,

  "src/attach/upload.tsx": 7311,

  "src/docs/DocsTab.tsx": 9570,

  "src/reports/ReportsTab.tsx": 9536,

  "src/annotate/AnnotateView.tsx": 21287,
  "src/annotate/DescriptionNotes.tsx": 16252,

  "src/annotate/NoteEditor.tsx": 7897,

  "src/item/stages.tsx": 6163,

  "src/item/approvals.tsx": 3390,

  // Includes the ItemPage chunk, loaded before edit.tsx (it imports Message and ROWS from it); the edit part itself is 1781 B gzip.
  "src/item/edit.tsx": 44944,

  "src/item/confirm.tsx": 5099,

  "src/item/ConfirmDialog.tsx": 1738,

  "src/board/IconSheet.tsx": 1664,

  "src/board/search.ts": 330,

  "src/board/legacy.ts": 391,

  "src/board/swipe.ts": 515,

  "src/board/tips.ts": 1273,

  "src/ui/diagram.ts": 1566466,

  "src/item/changes.tsx": 1330,

  "src/needs/NeedsPage.tsx": 12281,

  "src/project/ProjectPage.tsx": 17019,

  "src/project/CharterEditor.tsx": 7596,

  "src/project/dialogs.tsx": 3591,

  "src/project/History.tsx": 902,

  "src/system/SystemPage.tsx": 23921,

  "src/assign/AssignTab.tsx": 13667,

  "src/item/RoleAgents.tsx": 13428,

  "src/item/ExpertChats.tsx": 3987,

  "src/item/Experts.tsx": 2661,

  "src/item/ExpertAssign.tsx": 4511,

  "src/system/RoleDefaults.tsx": 17842,

  "src/system/Experts.tsx": 35434,

  "src/system/ExpertForm.tsx": 47516,

  "src/system/OwnModels.tsx": 25315,

  "src/pause/PauseDialog.tsx": 4049,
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
  "src/board/PausedBanner.tsx",
  "src/board/StatusSwitcher.tsx",
  "src/board/board.css",
  "src/board/drag.ts",
  "src/board/filterbar.css",
  "src/board/filters.ts",
  "src/board/glyphs.tsx",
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
  "src/pause/lazy.ts",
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
  "src/shell/keys.ts",
  "src/shell/shell.css",
  "src/store.ts",
  "src/text/labels.ts",
  "src/text/never.ts",
  "src/text/pause.ts",
  "src/text/roles.ts",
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
  "src/ui/copy.ts",
  "src/ui/Copyable.tsx",
  "src/ui/CountBadge.tsx",
  "src/ui/Dialog.tsx",
  "src/ui/EffortIcon.tsx",
  "src/ui/EmptyState.tsx",
  "src/ui/ErrorPage.tsx",
  "src/ui/FlagChip.tsx",
  "src/ui/Icon.tsx",
  "src/ui/IconButton.tsx",
  "src/ui/link.css",
  "src/ui/LogoMark.tsx",
  "src/ui/Menu.tsx",
  "src/ui/NavItem.tsx",
  "src/ui/Overlay.tsx",
  "src/ui/Popover.tsx",
  "src/ui/Skeleton.tsx",
  "src/ui/StatusChip.tsx",
  "src/ui/Toast.tsx",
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
  "IconSheet.css",
  "IconSheet.js",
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
  "PauseDialog.css",
  "PauseDialog.js",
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
  // Split out of the TextField chunk when the pause dialog, which uses TextField but not TermLink, was added.
  "TermLink.js",
  "TextField.js",
  "Textarea.js",
  "controls.css",
  "dialogs.js",
  "guard.js",
  "legacy.js",
  "model.js",
  "model.js",
  "pre.js",
  "search.js",
  "settings.js",
  "submit.css",
  "submit.js",
  "swipe.js",
  "text.js",
  "rolldown-runtime.js",
  "tips.js",
  "title.js",
  "Toggle.css",
  "Toggle.js",
  "useItem.js",
  "useProject.js",
];

/**
 * Each module that calls `import()` and the module it loads. A new pair can load a large part when a page opens, and its size shows nowhere else.
 * The build cannot tell "when the page opens" from "on demand", so a new pair always fails and someone looks once.
 * The blank lines keep two PRs that add neighbouring pairs free of merge conflicts.
 * @type {string[]}
 */
export const LAZY_IMPORTS = [
  "src/annotate/AnnotateView.tsx > src/annotate/NoteEditor.tsx",
  "src/annotate/DescriptionNotes.tsx > src/annotate/NoteEditor.tsx",

  "src/assign/RoleRows.tsx > src/item/ConfirmDialog.tsx",

  "src/attach/AttachmentsCard.tsx > src/attach/upload.tsx",

  "src/board/BoardPage.tsx > src/board/legacy.ts",

  "src/board/BoardPage.tsx > src/board/swipe.ts",

  "src/board/BoardPage.tsx > src/board/tips.ts",

  "src/board/BoardPage.tsx > src/move/MoveTo.tsx",

  "src/board/FilterSheet.tsx > src/board/IconSheet.tsx",

  "src/board/drag.ts > src/move/MoveTo.tsx",

  "src/board/drag.ts > src/move/dialogs.tsx",

  "src/board/filters.ts > src/board/search.ts",

  "src/docs/DocHead.tsx > src/item/ConfirmDialog.tsx",

  "src/form/MainPanel.tsx > src/attach/upload.tsx",

  "src/form/lazy.tsx > src/form/FormPage.tsx",

  "src/item/Details.tsx > src/item/approvals.tsx",

  "src/item/Details.tsx > src/item/edit.tsx",

  "src/item/Header.tsx > src/board/tips.ts",

  "src/item/Header.tsx > src/item/confirm.tsx",

  "src/item/lazy.tsx > src/item/ItemPage.tsx",

  "src/item/panels.tsx > src/annotate/AnnotateView.tsx",
  "src/item/panels.tsx > src/annotate/DescriptionNotes.tsx",

  "src/item/panels.tsx > src/assign/AssignTab.tsx",

  "src/item/panels.tsx > src/attach/AttachmentsCard.tsx",

  "src/item/panels.tsx > src/docs/DocsTab.tsx",

  "src/item/panels.tsx > src/item/RoleAgents.tsx",
  "src/item/panels.tsx > src/item/ExpertChats.tsx",
  "src/item/panels.tsx > src/item/Experts.tsx",
  "src/item/Experts.tsx > src/item/ExpertAssign.tsx",

  "src/item/panels.tsx > src/item/changes.tsx",

  "src/item/panels.tsx > src/item/stages.tsx",

  "src/item/panels.tsx > src/reports/ReportsTab.tsx",

  "src/item/panels.tsx > src/threads/ThreadsTab.tsx",

  "src/message/MessageDialog.tsx > src/attach/upload.tsx",

  "src/needs/NeedsPage.tsx > src/item/ConfirmDialog.tsx",

  "src/project/ProjectPage.tsx > src/item/ConfirmDialog.tsx",

  "src/project/ProjectPage.tsx > src/project/CharterEditor.tsx",

  "src/project/ProjectPage.tsx > src/project/History.tsx",

  "src/pause/lazy.ts > src/pause/PauseDialog.tsx",

  "src/project/ProjectPage.tsx > src/project/dialogs.tsx",

  "src/routes.ts > src/needs/NeedsPage.tsx",

  "src/routes.ts > src/project/ProjectPage.tsx",

  "src/routes.ts > src/system/SystemPage.tsx",

  "src/system/Network.tsx > src/item/ConfirmDialog.tsx",

  "src/system/RepoState.tsx > src/item/ConfirmDialog.tsx",

  "src/system/Experts.tsx > src/system/ExpertForm.tsx",

  "src/system/SettingsPage.tsx > src/system/Experts.tsx",
  "src/system/SettingsPage.tsx > src/system/RoleDefaults.tsx",
  "src/system/SettingsPage.tsx > src/system/OwnModels.tsx",

  "src/threads/Composer.tsx > src/attach/upload.tsx",

  "src/threads/ComposerStub.tsx > src/threads/Composer.tsx",

  "src/threads/Post.tsx > src/attach/upload.tsx",

  "src/ui/MarkdownHtml.tsx > src/ui/diagram.ts",
];
