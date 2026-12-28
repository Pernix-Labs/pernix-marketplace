# Experts

Experts need Orca and can't change the board.

- Ask: `pernix expert ask <name> --item <id> [--session cs_<id>] "<question>"`. Exit 50 `running` or 51 `waiting`: run the command in `next`.
- Where it works: the worktree of your current directory when it is in the item's repo, else the item's open assignment worktree, else the repo's main checkout. `--allow-changes` is refused whenever that folder is the main checkout. A follow-up stays in its chat's folder. `folder` in the output names it when it is not yours.
- Also: `pernix expert list --item <id>`, `pernix expert wait cs_<id> --turn <n>`, `pernix expert stop cs_<id>`, `pernix expert log --item <id>`, `pernix expert verify --item <id> <file.md>`.
- Human or foreman: `pernix expert draft "<need>"` fills in fields and saves nothing; `pernix expert edit <name> --name <new>` renames. `list` and `show` mark an expert that can't run, with the reason.
- Foreman assigns experts to an item: `pernix expert assign <name> --item <id> [--part <part>] [--required <yes|no>]`, `pernix expert change <name> --item <id> [--to <name>] [--part <part>] [--required <yes|no>]`, `pernix expert unassign <name> --item <id>`.
- Human or foreman: `--global` on `add`, `edit`, `rm`, `list` or `show` takes the experts for all projects on this computer, never with `--project`. `pernix expert copy <name> [--project [<key>]]` adds one of them to a project. `--project` without a key takes the project of the current directory.
- A project expert wins over a global expert of the same name. An expert that lives only on <computer> can't be asked here: run `pernix expert copy <name>` on that computer.
- Exit 52 `expert-changed-files`: keep or undo the changed files. `wait` lists every file changed since the question, your own changes too. `"changed_while_working":null`: not known, check `git status`. Exit 53 `expert-unavailable`: no answer; ask again.
- Quote answers only in a `Consulted` block with the expert name and `cs_<id>#<turn>`:

```markdown
> **Consulted** PostgreSQL DBA, `cs_3f9a12bc04#2`
> Quoted answer text.
```
