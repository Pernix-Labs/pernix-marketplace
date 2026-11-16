# Pernix screens: Board, Filter bar, Create and edit item, Transition dialogs, Needs you

Screens 1, 2, 7, 9 and 10 of the proposal's design scope, built headless in FigCraft from the Pernix design system
(`design/pernix.figcraft`). Every frame exists for Desktop (1440 × 900) and Mobile (393 wide), in every listed state,
in light. The main state of each screen also has a Dark copy (variable mode `dark`). 69 design frames and 5 notes frames.

## Files

| Path | What |
|---|---|
| `board.figcraft` | The screens. Pages `01 Board`, `02 Filter bar`, `07 Create and edit item`, `09 Transition dialogs`, `10 Needs you`. |
| `exports/<page>/<frame>.png` | A PNG of every frame on those pages, notes included. |
| `build/*.py` | The generator. `build.py` runs it through `figcraft-cli run`; `screens.py` lays out the pages, `app.py` the shared app chrome and board, `notes.py` the product notes, `lib.py` the helpers. |
| `build/export.sh` | Re-renders every frame into `exports/`. |

Rebuild: `python3 design/screens/board/build/build.py && design/screens/board/build/export.sh`. The generator
overwrites `board.figcraft`.

`board.figcraft` starts as a copy of `design/pernix.figcraft` (its pages are carried unchanged), because a FigCraft
instance needs its main component in the same file. The screens instance the system's light components by id;
`build.py` checks every id against the system's names before it builds and stops if one moved.
`_Parts · slot content` holds the local components that fill system slots (dialog bodies, assignees); it is not a
screen.

## Page layout

Each screen page has `Notes — <screen>` at x 0 with the product rules, transitions and who may do what, outside the
design frames. Design frames start at x 600: one row per state, Desktop then Mobile, and the Dark row last. Frames
are named `<nn> <Screen> · <Desktop|Mobile> · <State>`. Long pages (Create and edit, Needs you) are captured at their
full scroll length; the others are one 900 or 852 px viewport. Dialogs and sheets sit over the app behind the scrim.

## Frames

### 01 Board

Notes frame: `Notes — 01 Board`.

- `01 Board · Desktop · Daemon unavailable`
- `01 Board · Desktop · Daemon unavailable, no data`
- `01 Board · Desktop · Drag rejected`
- `01 Board · Desktop · Empty`
- `01 Board · Desktop · Filtered`
- `01 Board · Desktop · Loading`
- `01 Board · Desktop · Many items`
- `01 Board · Desktop · Normal`
- `01 Board · Desktop · Normal · Dark`
- `01 Board · Mobile · Daemon unavailable`
- `01 Board · Mobile · Daemon unavailable, no data`
- `01 Board · Mobile · Drag rejected`
- `01 Board · Mobile · Empty`
- `01 Board · Mobile · Filtered`
- `01 Board · Mobile · Loading`
- `01 Board · Mobile · Many items`
- `01 Board · Mobile · Normal`
- `01 Board · Mobile · Normal · Dark`

### 02 Filter bar

Notes frame: `Notes — 02 Filter bar`.

- `02 Filter bar · Desktop · Applied`
- `02 Filter bar · Desktop · Applied · Dark`
- `02 Filter bar · Desktop · Default`
- `02 Filter bar · Desktop · Flag menu`
- `02 Filter bar · Desktop · No match`
- `02 Filter bar · Desktop · Project menu`
- `02 Filter bar · Desktop · Repo menu`
- `02 Filter bar · Mobile · Applied`
- `02 Filter bar · Mobile · Applied · Dark`
- `02 Filter bar · Mobile · Default`
- `02 Filter bar · Mobile · Filter sheet`
- `02 Filter bar · Mobile · Flag menu`
- `02 Filter bar · Mobile · No match`
- `02 Filter bar · Mobile · Project menu`
- `02 Filter bar · Mobile · Repo menu`

### 07 Create and edit item

Notes frame: `Notes — 07 Create and edit item`.

- `07 Create and edit item · Desktop · Create One-Off`
- `07 Create and edit item · Desktop · Create Spec`
- `07 Create and edit item · Desktop · Create Spec · Dark`
- `07 Create and edit item · Desktop · Edit · In Progress`
- `07 Create and edit item · Desktop · Edit · Planned`
- `07 Create and edit item · Desktop · Validation errors`
- `07 Create and edit item · Mobile · Create One-Off`
- `07 Create and edit item · Mobile · Create Spec`
- `07 Create and edit item · Mobile · Create Spec · Dark`
- `07 Create and edit item · Mobile · Edit · In Progress`
- `07 Create and edit item · Mobile · Edit · Planned`
- `07 Create and edit item · Mobile · Validation errors`

### 09 Transition dialogs

Notes frame: `Notes — 09 Transition dialogs`.

- `09 Transition dialogs · Desktop · Abandon`
- `09 Transition dialogs · Desktop · Abandon · Dark`
- `09 Transition dialogs · Desktop · Abandon, reason missing`
- `09 Transition dialogs · Desktop · Failed precondition`
- `09 Transition dialogs · Desktop · Move back`
- `09 Transition dialogs · Desktop · Override`
- `09 Transition dialogs · Mobile · Abandon`
- `09 Transition dialogs · Mobile · Abandon · Dark`
- `09 Transition dialogs · Mobile · Abandon, reason missing`
- `09 Transition dialogs · Mobile · Failed precondition`
- `09 Transition dialogs · Mobile · Move back`
- `09 Transition dialogs · Mobile · Override`

### 10 Needs you

Notes frame: `Notes — 10 Needs you`.

- `10 Needs you · Desktop · Approved`
- `10 Needs you · Desktop · Confirm`
- `10 Needs you · Desktop · Empty`
- `10 Needs you · Desktop · Normal`
- `10 Needs you · Desktop · Normal · Dark`
- `10 Needs you · Desktop · Partial selection`
- `10 Needs you · Mobile · Approved`
- `10 Needs you · Mobile · Confirm`
- `10 Needs you · Mobile · Empty`
- `10 Needs you · Mobile · Normal`
- `10 Needs you · Mobile · Normal · Dark`
- `10 Needs you · Mobile · Partial selection`

## Design-system gaps

Each gap was built as the closest composition of existing components, variables and text styles. No new colour,
type style, radius or shadow was introduced.

| # | Gap | What the screens do |
|---|---|---|
| G1 | `Top bar` always marks Board as the active item. | Needs you composes the top bar from `Nav item`, `Connection`, `Button` and `Avatar`, plus the logo rebuilt exactly as in 05.1. |
| G2 | `Top bar` always carries a Primary `New item`, so pages with their own primary get two. | On Create and edit and Needs you, the nested button is overridden to Secondary. |
| G3 | The Needs you count badge in `Top bar`, `Nav item` and `Mobile tab bar` is fixed at 3, and cannot hide. | The nested `Count badge` is overridden to 7 (or 5 after approving) and hidden when nothing waits. |
| G4 | `Filter bar` is fixed at 1280 wide with fixed values, and no chip can be Open. | Composed from `Search`, `Filter chip` and `Button` with the system's recipe, at full width. |
| G5 | `Filter row` (mobile) has fixed chips. | Composed the same way. |
| G6 | No menu container component: 02.3 shows the assembled menu as a frame. | Desktop menus are composed like 02.3 (surface, border, r-lg, shadow-2, `Menu item`, Clear and Done). |
| G7 | `Bottom sheet` fixes its footer buttons' labels and variants, and the footer is not a slot. | Sheets are composed like the in-use sheets of 07.2. |
| G8 | `Column · Drop allowed` has fixed hint text ("Drop to move back to In Progress"). | Text overridden per target column. |
| G9 | `Multi-select · Filled` has fixed tokens; `Disabled` shows the placeholder "All projects". | Tokens and value overridden (Auto Approve: Requirements +2). |
| G10 | `Mobile header` has no offline state, and `Detail` shows only a mono id as title. | Nested `Connection` set to Offline; Create shows "New item" in the id slot. A title text property would serve Create better. |
| G11 | `Assignee` has no property for the agent's avatar. | Nested `Avatar` kind overridden; each agent and model is a local slot component on `_Parts`. |
| G12 | Slots accept components only, so dialog bodies need a component. | Each dialog body is a local component on `_Parts`, inserted into the `Dialog` Body slot; the footer uses the Footer slot. |
| G13 | `Segmented` cannot choose its selected option. | Item type uses two `Radio`s. |
| G14 | `Table row` and `List row` have no selection column and no reason column. | Needs you puts a `Checkbox` beside merge rows and groups rows by reason. |
| G15 | `Icon button` has one fixed glyph (more). | Each dependency uses it as its More menu (remove, change gate point). |
| G16 | No horizontal scroll affordance for the board, and no mobile status-bar spacer. | The board shows five full columns and scrolls sideways (notes say so); a plain 47 px surface frame stands for the status bar. |
| G17 | No "selected rows" header checkbox for tables. | A `Checkbox` (On, Mixed) is placed beside `Table header`. |
