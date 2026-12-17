"""Product notes per screen. They sit at x 0 on each page, outside the design frames."""
from lib import notes

STATUSES = [
    "Draft: captured, not ready. Foreman proposals wait here for your go.",
    "Planned: ready to start. It may still wait on dependencies.",
    "Specifying (Spec only): the assignee coordinates and architects write Requirements, Design and Tasks. A One-Off never enters it.",
    "In Progress: the assignee implements. An assignee is required.",
    "Code Review: an independent agent reviews the branch diff. Each round attaches a report.",
    "QA: an independent agent writes test cases, then another runs them.",
    "PR: the PR is open and CI runs. A red run, a conflict or a rebase keeps the item here.",
    "Done: merged or report delivered, cleaned up, sealed and read-only.",
    "Abandoned: dropped with a reason, optionally superseded by another item. Read-only.",
]


def board():
    notes("01 Board", [
        ("Statuses", STATUSES),
        ("Forward transitions", [
            "One-Off: Draft → Planned → In Progress → Code Review → QA → PR → Done.",
            "Spec: Draft → Planned → Specifying → In Progress → Code Review → QA → PR → Done.",
            "Report-only One-Off (skips Code Review, QA and PR): In Progress → Done.",
            "Planned → Specifying or In Progress needs an assignee. Specifying → In Progress needs all three docs "
            "approved. Each dependency must have reached its gate point (start, implement or merge).",
        ]),
        ("Backward transitions", [
            "Code Review → In Progress when the report asks for changes.",
            "QA → In Progress when a FAIL is a code defect. QA → Code Review after a fix made inside QA.",
            "PR → In Progress only when PR comments change approved scope.",
            "Any active status → Planned when the assignment is dropped (confirm dialog, screen 09).",
            "Any active status → Draft when scope reopens.",
            "Any non-terminal status → Abandoned, with a reason (dialog, screen 09).",
            "Done and Abandoned never move. Follow-ups are new linked items.",
        ]),
        ("Flags (on the card, never columns)", [
            "Blocked: a dependency has not reached its gate point, or the in-progress item limit (one limit for all repos, set by you or the foreman) is reached.",
            "Waiting on you: an approval only you may give, a thread whose turn is yours, a merge permission, or a "
            "proposal waiting for your go. These items also appear in Needs you.",
            "Waiting on foreman: an auto-approved doc to read, a verdict to record, or a round cap reached.",
            "Needs attention: the dispatch failed or was lost, the terminal is gone, or no heartbeat within 5 min "
            "of spawn.",
            "Paused: fleet pause; the last pushed SHA is kept.",
            "Tampered: a Done item's files no longer match its seal.",
            "Every flag shows its age since it was raised (m, h, d). A card shows all of its flags, most severe first.",
        ]),
        ("Who may drag what", [
            "You may drag any card that is not Done or Abandoned. Agents move items through the CLI with the same "
            "rules; the daemon checks every move, whoever makes it.",
            "While a card is dragged, every column the daemon would accept turns accent with a hint; the column "
            "under the pointer that would reject shows the rule's error. Other columns stay as they are.",
            "A rejected drop puts the card back. A move that needs input opens its dialog instead of moving: "
            "Abandoned asks for a reason, a backward move that drops an assignment asks to confirm, a round cap "
            "asks for an override reason.",
            "Code Review and QA rejections are refused when the actor is the implementing assignee.",
            "Dropping a Planned item on Specifying or In Progress does not start an agent: the UI records a start "
            "request and the foreman starts it.",
            "Mobile has no drag. Long-press a card, or use More on the item page, to open the Move to sheet. It "
            "lists every status the item's type can reach (a One-Off never lists Specifying); the ones the daemon "
            "would reject are locked with the rule.",
        ]),
        ("Layout and states", [
            "Desktop shows all nine columns in lifecycle order; about five fit at 1440 and the board scrolls "
            "sideways. The Board rail under the filter bar lists all nine with counts and marks the columns in "
            "view; clicking QA, PR, Done or Abandoned scrolls there (Many items shows the board scrolled to the "
            "end). Columns scroll on their own.",
            "Many items: a column shows its first cards and Show n more; the count in the header is the total.",
            "Empty column with no filter: the dashed No items state. With filters on, empty columns stay blank.",
            "Mobile: one status at a time through the status switcher; it opens on the status with the most "
            "recent change.",
            "Daemon unavailable with last data: cards dim, writes are off, the Error banner retries. With no data "
            "this session: the error page, retrying at 5 s, 10 s, then 30 s.",
            "The board is one merged board for both of your GitHub logins; both show as You.",
            "Cards update live. A card that changes while you look keeps its place until the next sort.",
        ]),
    ])


def filter_bar():
    notes("02 Filter bar", [
        ("Dimensions", [
            "Project: the Orca project. Multi-select; empty means all. Counts are items per project.",
            "Repo: the second filter. It lists only repos of the chosen projects (all repos when no project is "
            "chosen). Repos of an unchosen project drop out of the selection.",
            "Mine: items assigned to you, or waiting on you.",
            "Type: One-Off, Spec. Flag: any of the six flags, multi-select.",
            "Text: matches id, title and description as you type.",
        ]),
        ("Behaviour", [
            "Dimensions combine with AND; values inside one dimension combine with OR.",
            "Filters are saved per viewer on this device and restored on the next visit. Nothing on screen says so.",
            "The count shows matches out of all items. Clear filters appears only when a filter is applied.",
            "Desktop menus are popovers under their chip with Clear and Done; changes apply live, Done closes.",
            "No matches shows how many filters hide how many items, with Clear filters.",
        ]),
        ("Mobile", [
            "The Filters button opens the filter sheet; its badge counts applied dimensions.",
            "Project, Repo and Flag open a select sheet that replaces the filter sheet (sheets never stack); "
            "Done returns to it.",
            "Applied filters show as chips under the search, each with its own clear.",
        ]),
    ])


def create_edit():
    notes("07 Create and edit item", [
        ("Fields", [
            "Type: One-Off or Spec. Title: required, up to 120 characters.",
            "Description: the markdown editor (06.4). Write shows the source, Preview renders it. Images are "
            "attached with the image button, by paste or by drop; they upload at once, show progress, and must "
            "finish before Create. A failed upload keeps the text and offers Retry. The CLI takes the same markdown "
            "(--description-file) and images (--attach).",
            "Project and repo: where the item lives (the repo's .pernix board). Prefilled from the board filter.",
            "Agent and model: from the agent list Orca reports. Effort: the levels Orca lists for the chosen model. Models recommended for orchestration carry a marker. The "
            "Agent and Assignee pickers show the agent's logo; an assignee beside a logo shows only its model or "
            "handle.",
            "Assignee: empty until the foreman starts the item. You may assign yourself for work only you can do.",
            "Dependencies: other items, each with a gate point. An edge resolves when the other item is Done. The gate point "
            "picks which of this item's moves waits for it: Start waits to start, Implement waits to enter In Progress, Merge waits to merge.",
            "Skips: Code Review, QA, PR. A report-only One-Off skips all three and goes In Progress → Done.",
            "Spec only: Auto Approve (Requirements, Design, Tasks) and Auto Merge, side by side.",
        ]),
        ("Which fields lock in which status", [
            "Draft, Planned: every field is editable.",
            "Type: locked from Specifying or In Progress on.",
            "Project and repo: locked after create.",
            "Agent, model, effort, assignee: locked while assigned (Specifying to PR). Move the item back to "
            "Planned to change them.",
            "Title, description, dependencies: editable until Done. A dependency whose gate point has passed locks.",
            "Skips: a skip locks once its stage has started or passed.",
            "Auto Approve: an entry locks once that doc is approved. Auto Merge: editable until Done.",
            "Done and Abandoned: nothing is editable; Edit is hidden.",
        ]),
        ("Who may do what", [
            "Anyone with board access creates items; the foreman creates them through the CLI.",
            "Only you change Auto Approve, Auto Merge and skips on items that change code. The foreman may set "
            "skips on report-only One-Offs.",
            "Items you create go to Planned. Items the foreman proposes go to Draft and wait for your go.",
            "New Spec items start with all three docs in Auto Approve and Auto Merge off.",
        ]),
        ("Validation", [
            "Errors show under their field after the first Create; the banner counts them.",
            "The daemon rejects an agent and model pair outside the matrix and a dependency that makes a cycle.",
            "Ids are assigned on create, random like it_3f9a01c2d4.",
            "Images over 10 MB or not PNG, JPG, GIF or WebP fail in the editor's strip with the reason; nothing else "
            "in the form changes.",
        ]),
    ])


def transitions():
    notes("09 Transition dialogs", [
        ("Actor rules per transition", [
            "Abandon: you, or the foreman for items it created that nobody approved. The foreman may also abandon any other item with the human's quoted words. Reason required; optional "
            "superseding item. Not offered on Done or Abandoned.",
            "Override (round cap, or a rule with an override path): you or the foreman. Reason required; it goes to "
            "history with the actor's name. The button stays disabled until a reason is typed.",
            "Move back to Planned: you or the foreman. It ends the assignment with reason dropped; the branch and "
            "pushed commits stay.",
            "Move back to Draft: you or the foreman, when scope reopens. Same confirm as Planned.",
            "Code Review and QA verdicts: an agent other than the implementing assignee. The dialog lists that "
            "rule when you try to record one for your own item.",
            "Failed precondition: shown whenever the daemon rejects a move. It lists every precondition with pass "
            "or fail. Nothing changed.",
        ]),
        ("Round cap", [
            "Review and QA rounds are counted. The third rejection from one stage sets Waiting on foreman; a fourth "
            "round needs an override.",
        ]),
        ("Rules", [
            "One primary in the footer, right-aligned, with Cancel on its left. Danger only for Abandon and "
            "Override.",
            "Dialogs never stack. Escape and the close button cancel.",
            "Mobile renders each dialog as a bottom sheet with stacked Touch buttons, primary first.",
            "Every confirmed transition writes a history event with actor, from, to, time and reason.",
        ]),
    ])


def needs_you():
    notes("10 Needs you", [
        ("What counts as waiting on you", [
            "Merge permission: an item in PR with green CI and QA passed whose Auto Merge is off.",
            "Doc approval: a Spec doc pending review that is not in the item's Auto Approve set.",
            "A proposal waiting for your go: a foreman-proposed item in Draft.",
            "Your turn in a thread: the last post asks you, or an agent marked it as needing your reply.",
            "Each item appears once, under the reason that is oldest. The flag age is how long it has waited.",
        ]),
        ("Order and grouping", [
            "Groups are ordered by their oldest item; items inside a group are oldest first.",
            "The Needs you badge in the navigation counts these items.",
        ]),
        ("Bulk approve merges", [
            "Only merge permissions can be approved in bulk. All are selected when the page opens.",
            "Approving records your permission in history. The foreman merges each PR when its checks are green; "
            "it does not merge red PRs.",
            "Undo is offered for 5 s in the toast. After that, take a merge back from the item.",
            "Doc approvals, proposals and threads open the item, because each needs reading first.",
        ]),
        ("States", [
            "Empty: Nothing needs you, with a link to the board.",
            "Mobile shows the same groups as stacked rows; the full page scrolls.",
        ]),
    ])
