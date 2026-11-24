# Worker standards — coordinator-curated human feedback only
<!-- folded verbatim into every rendered worker/verifier spec; keep terse; nothing derivable from code/specs/ADRs belongs here -->
- Entry chunk (foreman ruling msg_ec9f94e04634, docs-reports-ui): entry cap 40 960 B is a requirement with ~17 B left. Never add an import to the entry's static graph or a new preload path on the entry (a new static import in an entry-loaded module, e.g. item/ItemPage.tsx and what it imports eagerly) without asking the coordinator first with numbers. Never trim a feature for size.
