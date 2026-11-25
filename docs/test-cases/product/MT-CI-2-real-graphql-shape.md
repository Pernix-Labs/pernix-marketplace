# MT-CI-2 Real `gh api graphql` answer matches the recorder fixtures

- **ID:** MT-CI-2
- **Kind:** manual product case, **human only; workers neither run nor waive it**. It calls GitHub with the human's real `gh` login, so no agent runs it.
- **Spec:** docs/specs/2026-11-25-ci-recorder (requirements R2.6, R11.7, RK4; design.md Testing Strategy "Manual cases").
- **Test:** none automated. Fixtures under test: `crates/pernix-engine/tests/fixtures/gh/` (`open.json`, `closed.json`, `merged.json`, `billing.json`, `not_found.json`, `rate_limited.json`).

## Preconditions

1. `gh` 2.40 or later, logged in to github.com.
2. One repo the human owns with one open PR whose head commit has at least one GitHub Actions check run. Note `<owner>`, `<repo>`, `<number>` and the head SHA `<sha>` (`gh pr view <number> --repo <owner>/<repo> --json headRefOid`).
3. A scratch directory outside any Pernix checkout for the output files.

## Steps

1. In the scratch directory, save this query as `q.graphql`. It is the recorder's one-item query (`crates/pernix-engine/src/ci/map.rs`, `ALIAS` for `i0`):

   ```graphql
   query($o0:String!,$r0:String!,$n0:Int!,$s0:GitObjectID!){rateLimit{limit remaining resetAt} i0:repository(owner:$o0,name:$r0){pullRequest(number:$n0){state headRefOid}object(oid:$s0){...on Commit{statusCheckRollup{contexts(first:100){nodes{__typename ...on CheckRun{name status conclusion detailsUrl startedAt completedAt isRequired(pullRequestNumber:$n0) checkSuite{workflowRun{url}}}...on StatusContext{context state targetUrl createdAt isRequired(pullRequestNumber:$n0)}}}}}}}}
   ```

2. Run:

   ```sh
   gh api graphql --hostname github.com -F query=@q.graphql -f o0=<owner> -f r0=<repo> -F n0=<number> -f s0=<sha> > open-real.json
   ```

3. Compare `open-real.json` with `crates/pernix-engine/tests/fixtures/gh/open.json` field by field: `data.rateLimit.{limit,remaining,resetAt}`, `data.i0.pullRequest.{state,headRefOid}`, and for each node in `data.i0.object.statusCheckRollup.contexts.nodes` the `__typename` and the fields the fixture has for that type (`CheckRun`: `name`, `status`, `conclusion`, `detailsUrl`, `startedAt`, `completedAt`, `isRequired`, `checkSuite.workflowRun.url`; `StatusContext`: `context`, `state`, `targetUrl`, `createdAt`, `isRequired`).
4. Note value spellings: `state` (`OPEN`), check `status` and `conclusion` values, and the timestamp format.
5. If the repo has a closed or merged PR, repeat steps 2-3 for it with its head SHA and compare against `closed.json` / `merged.json`.
6. Delete the output files.

## Expected

- Every field the fixtures use is present at the same path with the same JSON type (string, number, boolean, null).
- `status`, `conclusion` and `state` values are among those in requirements D4 (O1).
- Timestamps are RFC 3339 UTC (`2026-11-25T15:00:00Z` form).
- Extra fields in the real answer are fine. A missing or renamed field, a type change or an unknown enum value is a mismatch.

## Record

Paste into the spec's journal (`docs/specs/2026-11-25-ci-recorder/journal.md`) under an "MT-CI-2" heading: the date, the `gh` version, and either "no mismatches" or each mismatch as `path: fixture <value/type> vs real <value/type>`. Do not paste the real answer: it names the repo. Remove user names, home paths, repo names and tokens.
