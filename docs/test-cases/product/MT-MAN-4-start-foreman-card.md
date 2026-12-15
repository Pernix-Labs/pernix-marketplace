# MT-MAN-4 Start a foreman card starts the foreman on OpenCode and Antigravity

- **ID:** MT-MAN-4
- **Kind:** manual product case, **human only, never run by an agent**. Workers neither run nor waive it.
- **Item:** it_2e45d52215 (the System page card "Start a foreman"; design it_f2d0d7b383).
- **Harness:** OpenCode and agy (Antigravity). Neither command has run before this case.

## Preconditions

1. The Pernix daemon is running and Orca answers.
2. The `pernix` plugin is installed for OpenCode and for agy (as in MT-MAN-2 and MT-MAN-3).
3. A scratch repo is registered in Orca with `orca repo add --path <scratch repo>`.
4. No other foreman runs on the board.

## Steps

1. **(a) card.** Open the System page and scroll to the bottom. Read the card "Start a foreman".
2. **(b) OpenCode.** In the Agent list choose OpenCode. Copy the command shown.
3. **(c) OpenCode start.** In an Orca terminal in `<scratch repo>`, run `opencode`. Type `/agents`, pick `pernix-foreman`.
4. **(d) Antigravity.** Back on the card choose Antigravity. Copy the command shown.
5. **(e) agy start.** In an Orca terminal in `<scratch repo>`, paste and run the copied command.

## Expected

1. **(a)** The card sits below the Repos section. It shows the three rules and the link "Install the Pernix plugin for it.".
2. **(b)** The code block shows `opencode`. Below it: "Then type /agents and pick pernix-foreman.". Copy puts exactly `opencode` on the clipboard.
3. **(c)** `/agents` lists `pernix-foreman`. The agent answers with one greeting line and `.pernix-foreman/foreman.md` in `<scratch repo>` holds `foreman run: <id>`.
4. **(d)** The code block shows `agy --agent pernix-foreman`. The copy button shows the checkmark only for this new command.
5. **(e)** agy starts with the agent `pernix-foreman`. If agy rejects the name, the case fails and the exact agy message goes into the record.

Any other result fails the case it belongs to.

## Record

Write into the item it_2e45d52215 as a thread reply under "MT-MAN-4": the date, the OpenCode version (`opencode --version`), the agy version (`agy --version`), and per case (a)-(e) pass or fail with the pasted output. Remove user names and home paths before pasting.
