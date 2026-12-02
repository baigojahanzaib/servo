# Increment 209 — native disclosure action verification

Native `<summary>` disclosure controls inherit live expanded state from their parent `<details>`.
Because that state participates in the shared expand/collapse action serialization, collapsed
summaries expose `Expand` and expanded summaries expose `Collapse`. Forwarding `Expand` reaches the
summary as synthetic click activation and toggles the details element through its native activation
behavior; no details-specific engine workaround is needed. This increment banks regression coverage
for the composed mechanism.
