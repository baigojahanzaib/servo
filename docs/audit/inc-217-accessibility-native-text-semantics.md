# Increment 217 — native text semantics

Native phrase and edit elements now expose their HTML-AAM semantic roles instead of collapsing to
generic containers: `abbr`, `code`, `del`, `em`, `ins`, `kbd`, `mark`, `ruby`, `strong`, and
`time`. The newer `<search>` landmark and `<menu>` list semantics are included in the same native
role batch.
