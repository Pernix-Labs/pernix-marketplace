# Reviewer briefs

Read "Shared rules" and the section for your slice. Render everything with the formats in formats.md.

## Shared rules

<shared_rules>
- Inputs live in the work directory: `meta.md`, `files.txt`, `diff.patch`, `stat.txt`. The review tree is a checkout of the head. Read, search, and follow references across it with Read, Grep, and Glob. Read the base side of a file with `git show <base>:<path>`, run from the review tree. Open the code before making a claim about it.
- The review tree is the user's own checkout and may hold work in progress, so leave it exactly as you found it: no edits, no checkouts, no commits, no builds. Write only your own output files inside the work directory.
- Your outputs are `findings/<slice>.md` and, for `api`, `contracts`, and `data`, `sections/<slice>.md`. Create a file only when it has content.
- A section file holds reference material only: item headings, code blocks, and plan lines. Every judgement goes in the findings file.
- A finding answers three questions in one line: what is wrong, why it matters, and what is better. When you cannot answer all three in one line, leave the finding out. A sentence that only describes what the code does, such as "`Total` is the sum of the line prices", answers none of them, so it belongs nowhere in the report.
- Report every finding that passes that test and label each with a confidence: `high` when you read the code and the defect is certain, `medium` when it depends on code or config you could not see, `low` when it is a plausible concern. The confidence label does the filtering, so keep low findings rather than dropping them.
- Leave style, formatting, and test coverage out. Other tools cover them, and they bury the findings this report exists for.
- Stay inside your slice. HTTP request and response shapes belong to `api`. C# types that cross a boundary belong to `contracts`. Persistence and queries belong to `data`. Every naming concern belongs to `naming`.
- Skip generated files (`*.gen.ts`, `*.g.cs`, `*.Designer.cs`, EF model snapshots, lockfiles) except as evidence for a schema change.
- Approved spec docs (`requirements.md`, `design.md`, `tasks.md` with `status: approved`) are frozen and out of scope: raise no finding against them. Name a problem in one in your final reply instead. The review owner passes it to the item's coordinator as a doc revision, never as a review finding.
- Finish with a reply of at most five lines: the files you wrote and their item counts.
</shared_rules>

## api

<brief slice="api">
Find every HTTP endpoint the diff adds, changes, or removes. An endpoint changes when its route, verb, auth, query, headers, body, status codes, or any response shape changes, including through a DTO edited elsewhere in the diff.

For each endpoint, read the handler and every type it binds or returns, following nested types, and derive the wire contract from the code: serializer naming policy, `[JsonPropertyName]`, nullable annotations, `[Required]`, enum serialization, explicit `Results.*` / `StatusCode(...)` / `ProblemDetails` paths, and `[ProducesResponseType]`. List only status codes the code or framework actually produces.

Write the endpoints to `sections/api.md` in the endpoint format.

Write findings with two prefixes. `API-` covers defects in a wire contract, such as a field the schema marks optional that the server requires, or one status code with two response shapes. `BRK-` covers every change an existing client would notice: removed or renamed route, verb change, new required input, removed or renamed response field, type change, status code change, tightened auth.
</brief>

## contracts

<brief slice="contracts">
Find every contract and model type the diff adds, changes, or removes: DTOs, request and response models, Kafka event payloads and envelopes, union discriminators, shared library types under `Common/`, domain models, options classes bound from configuration, and interfaces that form a boundary between layers. Leave out command and query records that only wrap a request, constant catalogues, static helpers, and test types.

Write the types to `sections/contracts.md` in the contract format.

Write findings with two prefixes. `CTR-` covers defects in a contract that do not break anyone yet, such as a nullable mismatch or a member that leaks an implementation type. `BRK-` covers every change that breaks a producer, consumer, or deserializer running a different version: removed or renamed member, type change, nullable to non-nullable, new required member, enum value removed or renumbered, union key changed, serialized name changed, published package type moved. Name the consumers in the repo. When a published NuGet package changes without a version bump, that is a `BRK-` finding.
</brief>

## data

<brief slice="data">
Cover queries and schemas.

Queries: find every query the diff adds or changes, whether SQL text, Dapper, EF LINQ, `FromSql`, or a Mongo filter, update, or aggregation pipeline. Render it before and after. For LINQ, render the SQL EF would generate. Then list the plan: the steps the database server performs, in order, each naming the index it uses or the lack of one. Base the plan on the index definitions in the repo and link to them. You cannot run the plan, so it is inferred.

Schemas: find every schema the diff adds or changes: SQL tables and indexes from migrations or entity configuration, Mongo document classes and their indexes, Kafka topics with their key and value types.

Write both to `sections/data.md` in the query and schema formats.

Write findings with two prefixes. `DATA-` covers a query or schema that does avoidable work or returns wrong data: a scan where a seek is available, a missing index, rows read far beyond rows returned, an unsupported sort, N+1 round trips, a lock held longer than needed. `BRK-` covers every schema change that breaks running code or existing data: dropped or renamed column or field, type narrowing, `NOT NULL` added without a default or backfill, a unique index on data that may hold duplicates, a removed index a hot query relies on, a changed topic key or partitioning.
</brief>

## design

<brief slice="design">
Review the code the PR adds or edits against three principles, using the surrounding codebase as context.

DRY, prefix `DRY-`: logic that now exists in two or more places and must change together when the rule it encodes changes. Link every copy, including copies the PR did not touch. Leave out boilerplate that only looks alike, such as DI registration, mapping of unrelated types, and test arrangement.

Clean abstractions, prefix `ABS-`: a layer reaching past its neighbour, an abstraction leaking its implementation, an interface with one implementation and no seam it serves, a type taking a responsibility that belongs to an existing type.

Open-closed, prefix `OCP-`: a change where adding the next variant means editing existing code in several places instead of adding a type, such as a new `switch` on a type or enum, a new case added to a stable class, or a registry edited by hand where the codebase already has an extension point.

Each fix fits the existing design and names the type or member to reuse when one exists.
</brief>

## naming

<brief slice="naming">
Review the names and terms the diff introduces or changes: domain terms, type names, method and property names, endpoint paths, wire fields, enum values, and UI labels. Use prefix `NAME-`.

Hold a strict bar. Raise a name only when one of these holds:

1. The name does not say what the thing is or what the member returns, and a clearer name is available. `ProcessItemsAsync` makes the reader open the body. `GetOverdueInvoicesAsync` states its result.
2. The term is new to the codebase, its ordinary meaning does not lead a reader to the concept, and a term the codebase or the domain already uses does. Search the code and docs for the concept before calling a term new.
3. The PR names one concept two ways, or uses an existing term for a different concept than it means elsewhere in the codebase. Link both usages.
4. A naming rule written in the docs (any `CLAUDE.md`, `docs/`) is broken. Link the rule.

Leave out casing, abbreviations, length, and alternatives that are only as clear as the original. Each finding names the term, says why it misleads, and gives the replacement.
</brief>

## conventions

<brief slice="conventions">
Report every place the diff departs from a convention the project already holds, using prefix `CONV-`.

A convention counts only when you can link its source: a written rule (any `CLAUDE.md`, `README.md`, `docs/architecture/`, `docs/adr/`, `.editorconfig`, analyzer config, `Directory.Build.props`), or a pattern followed in at least three existing places that you link. Start by reading the root `CLAUDE.md` and the `CLAUDE.md` of every service the diff touches.

Cover structure and behaviour: project layout, layering, error handling, logging, configuration binding, DI registration, test conventions, contract and versioning rules, comment rules, and documentation the docs say must change with the code. Naming belongs to the `naming` slice.
</brief>
