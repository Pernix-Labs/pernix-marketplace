# Store

## Machine name

Each data clone has a machine name that marks which clone wrote an item, so the two-machine LWW notice can name the kept and the lost side.

- **Stored:** git config `pernix.machine`, local to the clone (`git config --local`). Never in global or system config.
- **Default:** `<os>-<4 hex>`, for example `mac-7f3a`. `<os>` is `mac`, `linux` or `win`. The hex comes from a random id the daemon generates once per clone when the key is unset. Never the hostname, user name or home path.
- **Valid names:** 1-64 chars of ASCII letters, digits, `.`, `_` and `-`, starting with a letter or digit. An invalid config value is reported and no name is written until it is fixed.
- **Written into:** the `machine` key of `item.md` (after `wrote`) on every item write, and the `wonOn`/`lostOn` keys of `lww` history lines. Both files are committed on the `pernix` branch, so **the machine name is committed and pushed with item files** to every remote the clone pushes to.
- **Never written into:** paths, commit messages, log lines, error reports or outbound requests.
- **Change it:** `pernix repo login <repo> --login <login> --machine <name>`. `repo login` prints the current name and this command. A change applies to later writes only. Existing files keep the old name.
