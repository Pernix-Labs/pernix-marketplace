# Amendments: api-switch-2

Record-only. Changes no requirement; supersedes design.md where named.

Records the contract shipped in 91b7269 (task 5) under the B14 rulings (A5).

## A1 Lazy gutter placement (supersedes design.md DS11, DS12)

DS11 as shipped. Grid unchanged (`auto | 1fr`, one row per block). A block with one block-unit keeps today's button (`gutterLabel(from, to)`). A block with line units gets a gutter cell `.px-annotate__lines` (`position: relative`, `min-width` from `--px-gutter-ch`). Its unit buttons are `.px-annotate__gutter.px-annotate__unit`, `position: absolute`, text `from`, `aria-label` `unitLabel(from, to)` (`Line <n>` / `Lines <from> to <to>`), `padding-block: 0`, `line-height: 1`.

- Lazy placement (A5 Q2). An `IntersectionObserver` with `rootMargin: "100% 0px"` (one viewport above and below) observes every line-unit block (`.px-annotate__lines + .px-annotate__block`) and keeps the set `near` of block indexes. A line-unit block renders its unit buttons only when its index is in `near` or it is the block holding the focused unit button (`focused`, set on button focus). Every other `.px-annotate__lines` cell stays empty. Block-unit blocks always render their one button.
- Layout. `place(root)` runs in a `useLayoutEffect` and from a `ResizeObserver` on `.px-annotate__doc`. It measures only non-empty cells (`.px-annotate__lines:not(:empty)`): `top` = first `[data-row=i]` element top minus the cell top. A unit closer than one button height below the previous button is pushed down, never overlapped. The first successful placement sets the `pernix:gutter-layout` mark.
- Size. 1 MiB MIX doc: 20 552 units, 57 buttons in the DOM.

DS12 as shipped.

- Rows carry `data-block` (not `data-row`). `domRange(doc, root, sel)`: anchor and focus resolve through `closest("[data-row]")` (one unit), else `closest("[data-block]")` (the block's unit span). `pick(units, a, b)` in `Selection.tsx` is today's `snap` over the flat unit list (`range.ts` reads only `from` and `to`). `useSelection(doc, …)` takes the `Doc`.
- Keyboard. Gutter click, Enter and Space give `pick(units, i, i)`. Shift+Arrow gives `extend(range, units, dir)`, one unit, over the flat list, so unplaced units are included. The block holding the moved range end (`start` for ArrowUp, `end` for ArrowDown) is then scrolled into view (`scrollIntoView({ block: "nearest" })`), which places its buttons. Focus stays on the pressed button, whose block stays placed.
- Highlight. The `useLayoutEffect` sets `data-on` (unit in range) and `data-note` (note intersects) on `[data-row]` elements of placed blocks only (non-empty `.px-annotate__lines`). A block scrolled into view gets them on placement. Block-units keep the `px-annotate__block--on` and `--note` classes.
- Note numbers sit on the first unit in document order intersecting the note, computed over all units and shown when that unit's button is placed.
- The selection bar renders after the block whose `from..to` contains `range.end`.

## A2 B14 measurement, assertion form and must-hold tests (supersedes design.md RK3 and Testing Strategy B14)

`e2e/perf.spec.ts` "B14 annotate 1 MiB with marks: parseDoc + first gutter layout" runs `mixDoc` at 1 MiB and 64 KiB. It logs the medians of `pernix:parse-doc` -> `pernix:doc-paint` (doc text paint) and `pernix:doc-paint` -> `pernix:gutter-layout` (visible gutter placed), and the `.px-annotate__unit` count. Per A5 Q3 C, for 1 MiB it asserts at the file's existing CI ceiling (6x): paint ≤ 6 × (`TODAY_PAINT` 313 + 50) ms, gutter ≤ 6 × 200 ms, unit buttons < 500.

| Measure | 1 MiB | 64 KiB | Budget (A5 Q2) |
|---|---|---|---|
| Doc text paint, median | 365.5 ms | 23.8 ms | (1) today + 50 ms, accepted as met (A5 Q3) |
| Visible gutter after paint | 53.3 ms | 3.2 ms | (2) ≤ 200 ms |
| Unit buttons in the DOM | 57 (20 552 units) | | 20 000 buttons never at once |
| B16 selection end -> selection bar | 19.5 ms | | (3) unchanged |

Budget 1 evidence for closeout: same-session A/B, today 350.8 / 361.3 ms against new 363.8 / 409.5 ms; first session today 313.0 ms. O2 alone measured 557 ms, so O3 shipped.

Must-hold tests, `e2e/annotate.spec.ts` describe "lazy gutter: buttons only near the viewport (B14 ruling)" (300-block doc, line 599 not placed on open):

1. "keyboard range extension across unplaced units scrolls them in"
2. "a note on an off-screen line shows its marker when scrolled to"
3. "selection in a far block snaps to its line unit"
4. "units in view have screen-reader names"

The deep-link item is dropped (A5 Q3 O2). DD3 conditions keep their tests unchanged.

RK3 as shipped. One button per unit measured 786-827 ms at 1 MiB, O2 alone 557 ms. Lazy placement (A1) brings paint to 365.5 ms and the visible gutter to 53.3 ms. Residual: paint is +13 / +48 ms over today in the same-session A/B (budget 1, accepted as met). Fast scrolling can show a block before its buttons are placed (one IntersectionObserver callback plus a layout pass).

## A3 Bundle actual caps (design.md "Bundle")

Measured at 91b7269, caps = measured + 128.

| Cap | Design cap | Actual cap |
|---|---|---|
| Group `src/annotate/AnnotateView.tsx` | 13 496 | 15 150 |
| Route `/items/:id/attachments/:at` | 65 853 | 67 519 |
| Route `/items/:id/attachments/:at+note` | 70 856 | 72 523 |

## A4 DD6 R8.2 further e2e changes (beyond design.md DD5)

R8.2 "existing e2e unchanged": two further existing `.px-annotate__block--note` counts change 2 -> 1, each followed by an added `.px-annotate__block [data-note]` count of 2:

- `web/e2e/annotate.spec.ts:127-128` ("With notes: sent and draft cards, counts, highlights")
- `web/e2e/annotate.spec.ts:202-203` ("Read-only item Done: notes and highlights show, nothing can be added or sent")

Line numbers at 91b7269. The note on the `docBody` paragraph now highlights its line unit (`data-note`) instead of the whole block, so only the block-unit note keeps the block class.

## A5 Foreman rulings

1. **Q2 B14 above 200 ms (786-827 ms).** Foreman msg_12332c0aa295 (verbatim): "O2 then O3; O1 (accept 800 ms) refused. If O2 leaves B14 above 200 ms, place gutter units lazily for visible blocks (IntersectionObserver or equivalent), so 20 000 buttons never exist at once. Budgets for the changed approach: (1) first paint of the document text at 1 MiB within today's measured cost + 50 ms; (2) gutter for the visible area ready within 200 ms of first paint; (3) B16 selection bar unchanged; also report the 64 KiB numbers, that is the common document size. Must still hold, each with a test: keyboard movement and range extension across units that are not yet placed (scrolling them in as needed), a note on an off-screen line still shows its marker when scrolled to, snap-to-finest-unit, a deep link to a line far down the document lands on it with its gutter placed, and screen-reader names for the units in view. No regression in the DD3 conditions. If O3 cannot meet these, come back with numbers before anything else." Recorded as A1, A2.
2. **Q3 B14 assertion form and line deep link.** Foreman msg_12eda89d593c (verbatim): "Q1: C (log the paint time, assert at the perf file's existing CI ceiling; the alternating today/new numbers go in closeout as the evidence for budget 1, which I accept as met). Q2: O2, drop the deep-link item: my mistake, no such link exists and adding one is a new URL nobody asked for. Commit; continue." Recorded as A2.
