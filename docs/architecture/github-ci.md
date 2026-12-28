# GitHub CI and macOS machines

GitHub cancels a job that gets no hosted machine within 15 minutes ("The job was not acquired by Runner of type hosted"). Since November 2026 GitHub is short of macOS machines for public repos, so our workflows ask for as few Macs as they can (spike it_dc557671f0, item it_5b3cd43645).

- `build.yml`: pull requests run Linux and Windows only. A push to main adds one macOS job, `macos (cargo, web, embed)`, which runs the three parts one after the other. Every step runs even after a failed one, and each step name starts with its part (`cargo:`, `web:`, `embed:`), so the log shows which part failed.
- `release.yml`: one macOS job builds both Apple targets (`aarch64-apple-darwin`, `x86_64-apple-darwin`) on `macos-15` and uploads them as one artifact, `dist-apple-darwin`.
- `restart-no-machine.yml`: after a Build pipeline run on main or a Release run ends without success, a Linux job reads the jobs of that attempt. It restarts the failed jobs only when at least one job was cancelled with 0 steps and every other job that did not succeed was cancelled with 0 steps or skipped. A job that ran and failed is never restarted. It stops after attempt 6. It has `actions: write` and `contents: read`, checks out no code and runs only `gh` and `jq`. The decision is tested on saved jobs of real runs in `tests/unit/restart-workflow.test.mjs`.
- The foreman restarts a run by hand only after attempt 6, and never a run with a job that really failed.
