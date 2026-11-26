# MT-SVC-11 Windows uninstall removes the running pernix.exe

- **ID:** MT-SVC-11
- **Kind:** manual product case, **human only, never run by an agent**, on a human-owned Windows PC. Workers neither run nor waive it.
- **Spec:** docs/specs/2026-11-23-service (requirement R5.1, ruling DQ2 = a; design.md "Uninstall and purge" step 3, "Manual test plan").
- **Known limit RK5:** the detached `cmd.exe` self-delete (`crates/pernix-svc/src/selfdel.rs`) has never been executed on a real Windows machine. Automated coverage is text only: `selfdel.rs::cmdline_golden`, `refuses_unsafe_path_chars`, `input_is_bin_path_only`. This case is the only evidence.

## Preconditions

1. MT-SVC-9 passed; the service is installed.
2. PowerShell, working directory outside `$env:LOCALAPPDATA\Pernix`.

## Steps

1. Uninstall with the installed `pernix.exe`.

   ```powershell
   & "$env:LOCALAPPDATA\Pernix\bin\pernix.exe" daemon uninstall; "exit $LASTEXITCODE"
   ```

   Expected: `unregistered task-scheduler \Pernix\pernixd`, `removed <path>` lines, `marker: wrote <data>\uninstalled (the plugin will not reinstall; run pernix daemon install to undo)`, `exit 0`. No console window flashes. A line `left <bin>\pernix.exe.old; the next install removes it` means the self-delete was skipped (record it as a fail of this case).

   Undo: reinstall with MT-SVC-9.

2. Check the bin dir is gone.

   ```powershell
   Start-Sleep 10
   Test-Path "$env:LOCALAPPDATA\Pernix\bin\pernix.exe.old"
   Test-Path "$env:LOCALAPPDATA\Pernix\bin"
   ```

   Expected: `False`, `False`.

   Undo: if either prints `True`: `Remove-Item "$env:LOCALAPPDATA\Pernix" -Recurse`.

## Record

Paste the outputs into `docs/specs/2026-11-23-service/journal.md` under a "MT-SVC-11" heading with the date and Windows version. Replace user names and home paths with `$env:` placeholders before pasting.
