# MT-SVC-9 Install the Task Scheduler entry (Windows)

- **ID:** MT-SVC-9
- **Kind:** manual product case, **human only, never run by an agent**, on a human-owned Windows PC. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirements R2, R2.5, R10; design.md "Definitions", "Manual test plan"; risk RK1).
- **Automated coverage:** Windows is cross-clippy only. Task XML golden `crates/pernix-svc/tests/golden/task.xml`, argv golden `crates/pernix-svc/tests/golden/argv.txt`.

## Preconditions

1. A Windows PC with the Rust toolchain and a Pernix checkout; no Pernix task installed.
2. The live build, in PowerShell at the checkout root:

   ```powershell
   $env:PERNIX_LIVE_SVC = "1"; cargo build --release -p pernix-cli -p pernix-daemon; Remove-Item Env:PERNIX_LIVE_SVC
   cd target\release
   ```

## Steps

1. Install.

   ```powershell
   .\pernix.exe daemon install --from .; "exit $LASTEXITCODE"
   ```

   Expected (exit 0):

   ```
   binaries: installed 0.0.1 to $env:LOCALAPPDATA\Pernix\bin
   definition: written $env:USERPROFILE\.pernix\service\task.xml
   registration: task-scheduler loaded, enabled
   daemon: running pid <n> boot <16 hex digits>
   open the board: pernix open
   exit 0
   ```

   If policy refuses Task Scheduler: `definition: run value Pernix` and `registration: run-key (Task Scheduler refused: <reason>); no crash restart` (record the reason; step 3 then does not apply).

   Undo: `& "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon uninstall`.

2. Check the task and the window.

   ```powershell
   schtasks /Query /TN \Pernix\pernixd /V /FO LIST
   ```

   Expected: status `Ready` or `Running`, repetition every 1 minute (PT1M). Task Manager shows `pernixd.exe` and no console window.

   Undo: none (read only).

3. Crash restart.

   ```powershell
   taskkill /F /IM pernixd.exe
   Start-Sleep 70
   & "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon status; "exit $LASTEXITCODE"
   ```

   Expected: a new pid within 60 s; status `service   task-scheduler \Pernix\pernixd · enabled · running pid <n>`, `exit 0`.

   Undo: `& "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon start` if not running.

## Undo (whole case)

```powershell
& "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon uninstall
```

If `pernix.exe` is broken: `schtasks /Delete /TN \Pernix\pernixd /F`, then `Remove-Item "$env:LOCALAPPDATA\Pernix" -Recurse`.

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-9" heading with the date and Windows version. Replace user names and home paths with `$env:` placeholders before pasting.
