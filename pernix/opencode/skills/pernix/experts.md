# Experts

Experts need Orca and can't change the board.

- Ask: `pernix expert ask <name> --item <id> [--session cs_<id>] "<question>"`. Exit 50 `running` or 51 `waiting`: run the command in `next`.
- Where it works: the worktree of your current directory when it is in the item's repo, else the item's open assignment worktree, else the repo's main checkout. `--allow-changes` is refused whenever that folder is the main checkout. A follow-up stays in its chat's folder. `folder` in the output names it when it is not yours.
- Also: `pernix expert list --item <id>`, `pernix expert wait cs_<id> --turn <n>`, `pernix expert stop cs_<id>`, `pernix expert log --item <id>`, `pernix expert verify --item <id> <file.md>`.
- Human or foreman: `pernix expert draft "<need>"` fills in fields and saves nothing; `pernix expert draft --expert <name> "<request>"` changes a saved expert in a draft and saves nothing; `pernix expert edit <name> --name <new>` renames. `list` and `show` mark an expert that can't run, with the reason.
- Foreman assigns experts to an item: `pernix expert assign <name> --item <id> [--part <part>] [--required <yes|no>]`, `pernix expert change <name> --item <id> [--to <name>] [--part <part>] [--required <yes|no>]`, `pernix expert unassign <name> --item <id>`.
- Human or foreman: `--global` on `edit`, `rm`, `list` or `show` takes the experts for all projects on this computer, never with `--project`. `add --global` is refused (`no-new-global`): choose projects with `--add-project <project>`. `--project` without a key takes the project of the current directory.
- A project expert wins over a global expert of the same name.
- Human or foreman, one expert in several projects: `pernix expert edit <name> --git <key>=on|off` puts it into git or takes it out there in that project. `--add-project <key>` and `--rm-project <key>` join or leave a project. `--git <key>=on|off` sets the choice of a project named in the same call. `pernix expert rm <name> --all-projects` removes it from every project here. `pernix expert list --all` shows each expert once, with its id and projects.
- `pernix expert add` keeps the expert only on this computer unless `--git on` (or `--git <key>=on`) is given. It takes several projects too: repeat `--add-project <key>`.
- Git on: everyone who can read the repo can read the expert. Git off: new changes stay on this computer, and the text saved so far stays in the repo.
- An expert that lives only on <computer> can't be asked here: `<name> lives only on <computer>. Ask from that computer, or switch git on for <project> there: pernix expert edit "<name>" --project=<project> --git on`. For a global expert the command is `pernix expert edit "<name>" --global --add-project <project> --git on`.
- Exit 52 `expert-changed-files`: keep or undo the changed files. `wait` lists every file changed since the question, your own changes too. `"changed_while_working":null`: not known, check `git status`. Exit 53 `expert-unavailable`: no answer; ask again.
- Exit 54 `partial`: a save reached only some projects. Run the same command again with the `--key <key>` it prints. When it prints an `<id>` in place of the name, repeat with that id. With `--json` the key is on stderr.
- Exit 18: nothing was saved. Read the reason, then repeat with the printed key when one is printed.
- Exit 16: no expert with that id.
- Quote answers only in a `Consulted` block with the expert name and `cs_<id>#<turn>`:

```markdown
> **Consulted** PostgreSQL DBA, `cs_3f9a12bc04#2`
> Quoted answer text.
```
