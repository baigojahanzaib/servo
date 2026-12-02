# Increment 206 — native disclosure semantics

Native `<details>` now serializes as AccessKit `Details`, while direct-child `<summary>` elements
serialize as `DisclosureTriangle` with name-from-contents. The open attribute supplies implicit
expanded state on both nodes when authors do not explicitly set `aria-expanded`, so assistive
technology can perceive disclosure state without relying on user-agent shadow internals. Explicit
`aria-expanded` still takes precedence over the native state.
