# Pause agents: UX notes (it_5e6c8e4d04)

PNGs are in `exports/11 Pause agents/`. Generator: `build/build.py`, export: `build/export.sh`, file: `pause.figcraft`. Rebuild: `python3 design/screens/pause/build/build.py && design/screens/pause/build/export.sh`.

## Placement

A Secondary **Pause agents** button sits in the desktop top bar on every page, left of the connection and New item, so it works without opening the board. On a phone it is a **Pause** button in the header of the four main tabs. It opens the Pause dialog, or a bottom sheet on a phone. The Top bar and Mobile header have no actions slot, so the generator places the button over them. Adding that slot to the system is part of building this.

- `11 Pause agents · Desktop · Board, Pause control.png`, `11 Pause agents · Mobile · Board, Pause control.png`

## Dialog

Projects is a Multi-select. It opens with every project that has a working agent chosen, and each menu row shows how many agents work there. Reason (optional) is a one-line input. Its helper says the text goes into the message to the agents. The two suggestion chips, Orca Restart and Machine Restart, fill the input with one click, and the text stays editable. Cancel and a Primary button that names the count, for example "Pause 2 projects". With no project chosen, that button is disabled. Pausing can be undone, so the button is Primary, not Danger.

- `11 Pause agents · Desktop · Pause dialog.png`, `… · Mobile · Pause dialog.png`
- `11 Pause agents · Desktop · Pause dialog · suggestion chosen.png` (+ `· Dark`), Mobile the same
- `11 Pause agents · Desktop · Pause dialog · projects open.png`, Mobile the same
- `11 Pause agents · Desktop · Pause dialog · no project.png`, Mobile the same

## Paused state

A Warning banner under the filter bar names the paused projects, the reason, who paused them and when. With no reason it reads "No reason given". Cards whose agent is paused show the existing Paused flag with its age. The item page shows the same flag and a banner for its project. The text describes what happens and never names an internal switch.

- `11 Pause agents · Desktop · Paused.png` (+ `· Dark`), Mobile the same
- `11 Pause agents · Desktop · Item, paused.png`, Mobile the same

## Resume

The banner's Resume button opens **Resume agents** with every paused project ticked and its reason and age. Untick a project to keep it paused. The Primary button names the count. A success toast confirms, and the banner and Paused flags clear. You can pause more projects while others stay paused.

- `11 Pause agents · Desktop · Resume dialog.png`, Mobile the same
- `11 Pause agents · Desktop · Resumed.png`, Mobile the same

Open for requirements, not decided here: what an agent does on pause (finish the step or stop at once), and how resume reaches the agents.
