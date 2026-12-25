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

A warning banner above the columns names the paused projects, the reason, who paused them and when. Cards whose agent is paused show the existing Paused flag with its age. On the item page, the project banner replaces the item's own "Paused" notice, so the page never shows two.

- `02 Board paused · Desktop.png`, `02 Board paused · Dark · Desktop.png`, `02 Board paused · Phone.png`, `02 Board paused · Dark · Phone.png`
- `03 Item paused · Desktop.png`, `03 Item paused · Phone.png`

## Resume

The banner's action is a `play` icon button named "Resume agents". It opens Resume agents with every paused project chosen. A project left out stays paused. The buttons are Cancel and "Resume 2 projects".

When every project is paused, Pause has nothing left to do. The top bar button then becomes the `play` icon button "Resume agents", which opens the same dialog. With some projects still running, it stays Pause, so you can pause more.

- `06 Resume dialog · Desktop.png`, `06 Resume dialog · Phone.png`
- `07 All paused · Desktop.png`, `07 All paused · Phone.png`

Left open for the requirements: what an agent does on pause, and how resume reaches it.
