# Increment 211 — clipboard roundtrip verified working; share() is an honest stub

## Empirical (title-probe, display :0, debug build)
- **clipboard write+read roundtrip works**: `writeText('x')` resolves and
  `readText()` returns `"x"` — full async clipboard pipeline functional in-content.
  (Cross-app X11 clipboard integration not probed — in-browser roundtrip only.)
- **share(): rejects cleanly with NotSupportedError** — honest stub behavior:
  proper error shape, no hang, no resolve-without-effect. Spec-plausible given no
  embedder share UI exists. canShare is absent from the webidl entirely (surface gap).
- wakeLock result from #639 reconfirmed during probe validation.

## Audit-table impact
clipboard moves to IMPLEMENTED-verified-core (in-content roundtrip). share stays
stub-but-honest — the missing piece is embedder UX, not engine plumbing; canShare
is a minor additive surface gap if any site gates on it.
