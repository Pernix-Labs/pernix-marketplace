# Pause agents: UX notes (it_5e6c8e4d04)

The pictures in `exports/` are the real web app from origin/main, served by the e2e fake server and shot with headless Playwright. The Pause parts are mounted into the page with the app's own components (IconButton markup, Banner, Overlay, Select, TextField, Button, the filter-bar chip, the `.px-tip` tooltip). That design-only code is in `render/` and is not product code. The app itself is unpatched, so the build has to add all of it.

Render: from `web/`, with a scratch pnpm store and a built `web/dist`, run `PAUSE_OUT=<scratch> node ../design/screens/pause/render/render.mjs`, then `PAUSE_OUT=<scratch> node scripts/e2e.mjs --config=../design/screens/pause/render/playwright.config.ts`.

## Placement

Pause is an icon button. On desktop it is Secondary Md in the top bar, between the connection and New item. On a phone it is Ghost Touch in the header, beside the + and the same size. Its icon is `pause`, and its accessible name and tooltip are "Pause agents". The build adds the `pause` and `play` icons to `web/src/ui/icons.ts`, drawn on the same 16 grid with a 1.5 stroke. The bar fits at 393, 768 and 1024 px wide.

- `01 Bar · Desktop.png` (with the tooltip), `01 Bar · Dark · Desktop.png`, `01 Bar · Phone.png`, `01 Bar · Dark · Phone.png`
- `08 Top bar at 393.png`, `08 Top bar at 768.png`, `08 Top bar at 1024.png`

## Dialog

Pause opens a dialog, which is a bottom sheet on a phone. It has three fields. Projects is the app's multi-select: projects with working agents start chosen, each row shows its agent count, and a project that is already paused is listed but disabled with "Paused · reason". Reason (optional) is shared with the agents. The Orca Restart and Machine Restart chips fill the reason with one click. The buttons are Cancel and "Pause 2 projects". The confirm buttons keep their words.

- `04 Pause dialog · Desktop.png`, `04 Pause dialog · Dark · Desktop.png`, `04 Pause dialog · Phone.png`, `04 Pause dialog · Dark · Phone.png`
- `05 Pause dialog, projects open · Desktop.png`, `05 Pause dialog, projects open · Phone.png`

## Paused state

A warning banner above the columns names the paused projects, the reason, who paused them and when. Paused is added to a card's flags and never replaces one: Board item 1 shows Tampered, Waiting on you and Paused, and Needs you keeps its count while agents are paused. The app already shows every flag on a card, so the build only has to add the paused flag next to the others. On the item page, the project banner replaces the item's own "Paused" notice, so the page never shows two.

On a phone the banner's Resume icon button sits at the right at touch size, with the text wrapping beside it, as on desktop. Today the app's Banner puts a mobile action under the text, so the build places icon-only actions at the right at every size.

- `02 Board paused · Desktop.png`, `02 Board paused · Dark · Desktop.png`, `02 Board paused · Phone.png`, `02 Board paused · Dark · Phone.png`
- `03 Item paused · Desktop.png`, `03 Item paused · Phone.png`

## Resume

The banner's action is a `play` icon button named "Resume agents". It opens Resume agents with every paused project chosen. A project left out stays paused. The buttons are Cancel and "Resume 2 projects".

When every project is paused, Pause has nothing left to do. The top bar button then becomes the `play` icon button "Resume agents", which opens the same dialog. With some projects still running, it stays Pause, so you can pause more.

- `06 Resume dialog · Desktop.png`, `06 Resume dialog · Phone.png`
- `07 All paused · Desktop.png`, `07 All paused · Phone.png`

Left open for the requirements: what an agent does on pause, and how resume reaches it.

## Safe to restart

Rendered like the rest, from the `restart:` tests in `render/pause.spec.ts` (add `--grep restart` to the render command to redo only these).

The banner keeps its title and its first line. A second line says whether a restart is safe. It shows one sentence, the most important that applies, in this order:

1. "2 agents are still finishing their step." (one agent: "1 agent is still finishing its step.")
2. "The agent on <item title> waits for an answer. A restart loses it." (or "A worker on <item title>", "The foreman")
3. "Pernix can't see what <who> is doing." For an agent that Pernix cannot tie to an item or to the foreman, <who> is "an agent in Orca" (design.md Q1 O1).
4. "All agents in <projects> are waiting. <n> agents still work in other projects."
5. "All agents are waiting. You can restart now."

Sentences 2 to 5 count every agent on this computer, not only those of the paused projects. The Resume button counts only the paused projects.

Resume while stopping: when no paused project has fully stopped, every Resume icon button (board banner, item banner, top bar) is busy. It keeps its size and place, gets the disabled background, and its `play` icon turns into the busy indicator. Its accessible name and tooltip are "Resume agents, 2 agents are still stopping" (one agent: "1 agent is still stopping"), and it carries `aria-busy="true"`. The build uses `aria-disabled="true"` and ignores clicks, instead of native `disabled`, so keyboard users still reach the button and hear why. When the last agent stops, the play icon and the plain name come back without a reload.

Busy indicator (F11): the app's existing `px-edit__spin` ring (`web/src/item/edit.css`, the inline edit's saving ring) replaces the `play` icon in the same 16 px box. This follows design.md C10 and Q2 O1, and it replaces the ring this section first proposed, which was drawn separately. The ring has a gap and differs from every icon in shape, so it does not rely on colour. It turns only without reduced motion. Under `prefers-reduced-motion: reduce` the app's global rule in `web/src/ui/base.css` stops it, and it still reads as busy together with the disabled look and the name. The pictures are shot with reduced motion, so they show the still form. The build moves the ring to the UI kit so IconButton can use it outside the item page.

Ring strength (foreman, after the first pictures): the ring takes the button's own text colour (`--ink-2`, the same colour as the `pause` and `play` glyphs) and is drawn the size of the app's circle icons on the 16 grid: a 13.5 px circle with a 1.5 stroke in the 16 px icon box, like `info`. The busy button is not dimmed further. Contrast of the ring against the background behind it, measured on the rendered pages by the `restart:` tests (canvas sRGB, WCAG formula, each asserted at 3:1 or more):

- Light, Secondary button on `--sunken` (banner, desktop top bar): 6.57:1
- Light, Ghost button in the phone header: 7.5:1
- Dark, Secondary button on `--sunken` (banner): 7.07:1
- Dark, Ghost button in the phone header (`--ink-2` on `--surface`, computed from the tokens, not rendered): 7.52:1

Resume dialog: a paused project that is still stopping is listed, disabled and not chosen, with helper "Paused · Orca Restart · 2 agents are still stopping". A project that has fully stopped can be resumed at once, so the banner button is enabled as soon as one paused project has stopped.

- `09 Board stopping · Desktop.png`, `09 Board stopping · Phone.png`, `09 Board stopping · Dark · Desktop.png`, `09 Board stopping · Dark · Phone.png`
- `10 Board all waiting · Desktop.png`, `10 Board all waiting · Phone.png`
- `11 Top bar stopping · Desktop.png` (with the tooltip), `11 Top bar stopping · Phone.png`: every project paused, so the top bar shows the busy Resume. Each project has one agent left, so these read 3 agents.
- `12 Agent waits for an answer · Desktop.png`, `12 Agent waits for an answer · Phone.png`
- `13 Resume dialog, one project stopping · Desktop.png`
- `14 Board, other projects work · Desktop.png`, `15 Board, agent not visible · Desktop.png` ("Pernix can't see what an agent in Orca is doing."): the two sentences from the foreman's change to R9.
