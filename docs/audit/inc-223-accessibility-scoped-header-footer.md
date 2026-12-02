# Increment 223 — scoped header and footer roles

Native `<header>` and `<footer>` semantics now follow their sectioning context. Top-level instances
remain `Banner` and `ContentInfo`; instances scoped inside `article`, `aside`, `main`, `nav`, or
`section` serialize as AccessKit `SectionHeader` and `SectionFooter` rather than duplicate page
landmarks.
