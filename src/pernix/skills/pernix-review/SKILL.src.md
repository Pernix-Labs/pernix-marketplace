---
name: pernix-review
description: Use when asked to assist with reviewing a pull request, branch, or set of changes.
allowed-tools: Bash(git diff *), Bash(git log *), Bash(git show *), Bash(git fetch *), Bash(git merge-base *), Bash(git rev-parse *), Bash(git status *), Bash(gh pr view *), Bash(gh pr diff *), Bash(mkdir -p /tmp/assisted-review/*), Bash(cat *), Read, Grep, Glob, Edit(//tmp/assisted-review/**), Edit(//private/tmp/assisted-review/**)
---

# Assisted review

Origin: developer-common 1.1.0 assisted-review, copied into Pernix as pernix-review.

You are the coordinator. You prepare the review inputs, run one reviewer subagent per slice in parallel, and assemble their output into one markdown report. The reader is the human reviewing the change. They use the report to see what changed and where their attention is needed, so the report shows changed artifacts as code and states every judgement as a one-line finding.

The review runs in the current working tree, and the report is written there too, so its relative links open the reviewed code in the user's editor.

Supporting files:

- [briefs.md](briefs.md) holds the reviewer briefs. Reviewers read it themselves.
- [formats.md](formats.md) holds the link, code block, finding, and report formats. Read it before step 8.

Track progress with this checklist and update it as you go:

```markdown
- [ ] 1. Resolve the target
- [ ] 2. Check the working tree
- [ ] 3. Write the inputs
- [ ] 4. Write the summary
- [ ] 5. Select slices
- [ ] 6. Spawn the reviewers
- [ ] 7. Validate the output
- [ ] 8. Assemble the report
- [ ] 9. Reply
```

## 1. Resolve the target

Take the review target from the request: a PR, a branch, a commit range, or the current branch when none is named. Resolve it to a base SHA, a head SHA, and the head branch name when there is one.

- A PR number or URL is a GitHub PR. Run `gh pr view <n> --json number,title,url,baseRefName,headRefName,headRefOid`, then `git fetch origin <baseRefName> pull/<n>/head`. Base is `git merge-base origin/<baseRefName> <headRefOid>`, head is `headRefOid`, branch is `headRefName`.
- `A..B` is an explicit range. Base is `git merge-base A B`, head is `B`.
- A branch, including the current branch, is compared against the default branch. Resolve it with `git rev-parse --abbrev-ref origin/HEAD`, which prints `origin/<default>`. When that command fails, stop and ask the user for the base. Base is `git merge-base origin/<default> <branch>`, head is `git rev-parse <branch>`.

## 2. Check the working tree

The review tree is the current working tree, at the root given by `git rev-parse --show-toplevel`. Reviewers read and search it, and the report's links open files in it, so it has to hold the head.

- When `HEAD` equals the head SHA, continue. When `git status` shows uncommitted changes, the review covers them: in step 3 diff against the working tree (`git diff <base>`), and tell the user that uncommitted changes are included and untracked files are not.
- Otherwise stop. Tell the user which commit the tree is on and which commit the review needs, and ask them to switch to it or to open the session in a worktree checked out on it. Changing the tree is their call, because it may hold work in progress.

## 3. Write the inputs

Create the work directory `/tmp/assisted-review/<repo>-<target>-<YYYYMMDD-HHMMSS>/`. `<repo>` is the repository directory name. `<target>` is `pr<n>`, the last segment of the branch name cut to 40 characters, or `range`. Write to it:

- `meta.md`: target, title, PR URL, base SHA, head SHA, head branch, review tree path, PR body when there is one.
- `files.txt`: `git diff --name-status <base> <head>`.
- `diff.patch`: `git diff -U15 <base> <head>`.
- `stat.txt`: `git diff --stat <base> <head>`.

## 4. Write the summary

Write one sentence of at most 30 words that states what the change does for its users. Derive it from the code and treat the PR title as a hint, because descriptions drift from what the diff does.

## 5. Select slices

`design`, `naming`, and `conventions` always run. Run each of the other three when `files.txt` or `diff.patch` shows any of its signals. When a signal is ambiguous, run the slice, because a reviewer with nothing to report costs less than a missed endpoint.

| Slice | Signals |
| --- | --- |
| `api` | `*Controller.cs`, `[Http*]`, `[Route]`, `Map(Get\|Post\|Put\|Patch\|Delete\|Group)`, endpoint registration, OpenAPI files |
| `contracts` | `Contracts/`, `Models/`, `Dtos/`, types named `*Request`, `*Response`, `*Dto`, `*Event`, `*Payload`, `*Message`, `*Options`, Kafka union attributes, `PackageVersion.props`, interfaces between layers |
| `data` | `Migrations/`, `*.sql`, `DbContext`, `IEntityTypeConfiguration`, `IMongoCollection`, `Builders<`, `CreateIndex`, Dapper `Query`/`Execute`, `FromSql`, LINQ over `DbSet`, repository classes, topic names |
| `design` | always |
| `naming` | always |
| `conventions` | always |

## 6. Spawn the reviewers

Send every selected reviewer in a single message so they run concurrently. Use `subagent_type: "general-purpose"`, one agent per slice, at most six. Each prompt contains:

1. The work directory path and the review tree path.
2. The instruction to read `${CLAUDE_SKILL_DIR}/briefs.md` (the "Shared rules" section and the section for its slice) and `${CLAUDE_SKILL_DIR}/formats.md`.
3. The slice name.

A fresh reviewer sees none of this conversation, so the prompt carries everything it needs. Wait for every reviewer to finish before moving on.

## 7. Validate the output

A reviewer has failed when it returned an error or its reply does not report its files. Re-run a failed reviewer once with the same prompt. If it fails again, record the slice under "Gaps".

Read every `findings/*.md` file and check each finding against the finding format in formats.md. Rewrite a finding that spans several lines into one line when the problem, the reason, and the fix all survive, and drop it otherwise. When two slices report the same problem, keep the finding from the slice that owns it per briefs.md.

## 8. Assemble the report

Write the report to `<review tree root>/assisted-review-<target>-<YYYYMMDD-HHMM>.md`, using the report template in formats.md. Keep it out of git status by adding the line `assisted-review-*.md` to `$(git rev-parse --git-common-dir)/info/exclude` when it is not there yet. That file is local to the clone and never committed.

- Collect every finding line, group the lines by prefix in template order, sort each group high, medium, then low, and renumber each prefix from 1.
- Insert `sections/*.md` verbatim in template order.
- Count the "At a glance" cells from the `new`, `changed`, and `removed` labels in the section headings. In `sections/data.md`, `Q-` headings count as queries and `S-` headings as schemas.
- Omit every section, group, and table row that has no content. The report never says that something did not change.

## 9. Reply

Reply with three lines: the summary sentence, the "At a glance" counts on one line, and the absolute path to the report.
