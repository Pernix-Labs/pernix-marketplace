# Formats

## Links

The report sits at the root of the review tree, so every file location is a link whose target is the repo-relative path followed by `:<line>`, and whose text is the file name and line. The editor opens the file at that line.

```markdown
[AlertsRepository.cs:185](RiskBackoffice/Source/Repositories/AlertsRepository.cs:185)
```

- A range shows both lines in the text and targets the first: `[AlertsRepository.cs:185-190](RiskBackoffice/Source/Repositories/AlertsRepository.cs:185)`.
- A whole file, such as a migration, drops the line: `[20261020_AlertSnooze.cs](RiskBackoffice/Source/Migrations/20261020_AlertSnooze.cs)`.
- When two linked files share a name, add the parent directory to the text: `[Alerts/Mapping.cs:12](RiskBackoffice/Source/Alerts/Mapping.cs:12)`.
- Code that exists only on the base side, such as a removed type, has no file in the tree to open. Write its full repo-relative path in backticks with the suffix `(base)`: `` `RiskBackoffice/Source/Contracts/AlertMuted.cs:7` (base) ``.

The examples further down write `(link)` as shorthand for a target built this way.

Links do not work inside code blocks, so a location goes in the heading above its block, never inside it.

## Code blocks

Renderers highlight a block only when they recognise its language, and they treat angle-bracket text as HTML. These rules keep every block highlighted and every character visible:

- Tag every fence with its language: `csharp`, `sql`, `ts` for endpoint contracts, `diff` for changed code, `json`.
- Render new and removed code in its language. Render changed code as `diff`, with a few lines of context around each change.
- Write annotations inside a block in the comment syntax of the code: `//` for C# and endpoint contracts, `--` for SQL. Elide unchanged code with a comment line such as `// ...` or `-- ...`.
- Write no angle-bracket placeholders and no HTML entities anywhere in the report. Replace a placeholder with a comment that says what was elided. In prose, put text containing `<`, `>`, or `&` in backticks.
- Keep code lines under 100 characters. Break a long object type into one field per line.
- Start every fence at column 0 with a blank line before and after it. A fence indented inside a list item breaks in several renderers.

## Endpoint format

The section opens with the shared types, declared once as TypeScript aliases so they highlight:

```ts
type Alert = { id: guid, status: "open" | "closed", createdAt: datetime, assignee: string | null }
type Error = { error: string }
type Page<T> = { data: T[], page: int, limit: int, total: int }
```

Notation:

- Primitives as they appear on the wire: `string`, `int`, `long`, `decimal`, `bool`, `guid`, `date`, `datetime`.
- `field?: T` means the field may be absent. `T | null` means present but nullable. Keep the two distinct.
- Arrays `T[]`, maps `{ [key: string]: T }`, enums as the union of serialized values (`"open" | "closed"` or `1 | 2 | 3`).
- Field names exactly as serialized, after naming policy and attribute overrides.
- Lines in order: `auth`, `route`, `query`, `headers`, `body`, then one line per status code as `<code> → <shape>`. Omit lines that do not apply. Use `(empty)` for a bodiless response.

Each endpoint gets a heading with method and path, its label (`new`, `changed`, or `removed`), and a link to its definition, followed by its block.

````markdown
### `POST /alerts/{id}/assign` · new · [AlertEndpoints.cs:58](link)

```ts
auth: policy "AlertsWrite"
body: { assignee: string, note?: string | null }
200 → Alert
404 → Error
409 → { error: "Alert already closed" }
```
````

A changed endpoint uses a `diff` block, so removed and added lines sit side by side:

````markdown
### `GET /alerts/{id}` · changed · [AlertEndpoints.cs:44](link)

```diff
 auth: policy "AlertsRead"
-200 → { id: guid, status: "open" | "closed" }
+200 → { id: guid, status: "open" | "closed" | "snoozed", snoozedUntil?: datetime }
 404 → Error
```
````

## Contract format

One heading per type with its label and a link to its definition. New types in full, changed types as a diff, removed types in full with their base-side path.

````markdown
### `AlertRaised` · changed · [AlertRaised.cs:7](link)

```diff
 public sealed record AlertRaised : IRiskEventPayload
 {
     public required Guid AlertId { get; init; }
-    public required string Reason { get; init; }
+    public required AlertReason Reason { get; init; }
+    public decimal? BaseAmount { get; init; }
 }
```
````

## Query format

One heading per query, numbered `Q-1`, `Q-2`, and so on, with a short name, its label, and a link. Then the query before and after, then the plan. Omit "Before" for a new query and "After" for a removed one. SQL rendered from LINQ opens with the comment `-- rendered from LINQ, approximate`.

The plan lists, in execution order, the steps the database server performs, one line each. Every step names the index it uses, linked to its definition, or states that no index supports it. Judgements about the plan go in `DATA-` findings, not here.

````markdown
### Q-1 Open alerts for a brand · changed · [AlertRepository.cs:88](link)

**Before**

```sql
SELECT * FROM alerts WHERE brand_id = @brandId ORDER BY created_at DESC
```

**After**

```sql
SELECT id, status, created_at FROM alerts
WHERE brand_id = @brandId AND status = 'open'
ORDER BY created_at DESC
OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY
```

**Plan** (inferred from schema and code)

- Seek on `ix_alerts_brand_created` ([AlertConfiguration.cs:40](link)), read in `created_at` order, so no sort step.
- Key lookup per row to read `status`, then discard closed alerts.
- Stop after `@take` matching rows. One round trip per page, no writes.
````

## Schema format

One heading per table, collection, or topic, numbered `S-1`, `S-2`, and so on, with its label and a link to the migration or definition.

- SQL: `CREATE TABLE` with every index. A changed table is a `diff` of the before and after statements.
- Mongo: the C# document class with its index definitions, as a `diff` when changed.
- Kafka: a table with the topic's key type and value type. The value type's body lives in the contracts section.

````markdown
### S-1 `alerts` (SQL Server) · changed · [20261020_AlertSnooze.cs](link)

```diff
 CREATE TABLE alerts (
     id         UNIQUEIDENTIFIER NOT NULL PRIMARY KEY,
     brand_id   INT              NOT NULL,
     status     TINYINT          NOT NULL,
-    created_at DATETIME2        NOT NULL
+    created_at DATETIME2        NOT NULL,
+    snoozed_until DATETIME2     NULL
 );
 CREATE INDEX ix_alerts_brand_created ON alerts (brand_id, created_at);
+CREATE INDEX ix_alerts_snoozed ON alerts (snoozed_until) WHERE snoozed_until IS NOT NULL;
```
````

## Finding format

A finding is one list item on one line: the finding ID, the confidence, what is wrong and why it matters, the fix, then the links.

```markdown
- **DRY-1** (high) The fraud value is summed by two expressions that already treat nulls differently, so the next rule change lands in one place only. Fix: share one projection. [AlertsRepository.cs:185](link) [AlertsRepository.cs:312](link)
- **NAME-1** (high) `ProcessItemsAsync` hides that it returns overdue invoices, so every caller has to read its body. Fix: `GetOverdueInvoicesAsync`. [InvoiceService.cs:40](link)
- **CONV-1** (medium) The handler logs and rethrows, while the documented rule is to let the middleware log once, so each failure is logged twice. Fix: remove the catch. [AssignHandler.cs:31](link) rule: [RiskBackoffice/CLAUDE.md:88](link)
```

A `BRK-` finding names what breaks and for which consumer. It ends with `Handled:` and the link when the PR already keeps old consumers working, and with `Fix:` and a migration strategy otherwise:

```markdown
- **BRK-1** (high) Removing `Reason` from `AlertRaised` breaks the notification consumer, which deserializes it as required. Fix: keep `Reason` as obsolete for one release, then remove it after the consumer ships. [AlertRaised.cs:9](link) consumer: [AlertRaisedHandler.cs:22](link)
- **BRK-2** (medium) `GET /alerts` now requires `brandId`, which older frontends do not send. Handled: defaults to the caller's brands when absent. [AlertQueryBinder.cs:17](link)
```

## Report template

````markdown
# {PR title or target}

[PR #{n}]({PR url}) · base `abc1234` → head `def5678` · {ISO 8601 UTC timestamp}

**Summary.** {one sentence}

## At a glance

| Area | New | Changed | Removed |
| --- | --- | --- | --- |
| Endpoints | 1 | 2 |  |
| Contracts and models | 6 | 5 |  |
| Queries | 2 | 3 |  |
| Schemas |  | 1 |  |

## Findings

### Breaking changes
### Endpoints
### Contracts
### Queries and schemas
### DRY
### Abstractions
### Open-closed
### Naming and terminology
### Project conventions

## Endpoints

## Contracts and models

## Queries and schemas

## Gaps
````

Fill the template as follows:

- The header line links the PR when there is one, and otherwise names the branch or range.
- An "At a glance" cell is empty for zero. A row with three empty cells is omitted.
- The finding groups hold, in order, `BRK-`, `API-`, `CTR-`, `DATA-`, `DRY-`, `ABS-`, `OCP-`, `NAME-`, and `CONV-` findings.
- `## Endpoints` holds `sections/api.md`, `## Contracts and models` holds `sections/contracts.md`, and `## Queries and schemas` holds `sections/data.md`.
- `## Gaps` lists reviewers that failed twice. Omit it when every reviewer succeeded.
- Every empty section and group is omitted, including its heading.
