# Audit increment 155 — feature-probe batch: popover verified, anchor-positioning absent

## Method

Single probe page run in servo (feather shell) and headless Chrome,
feature-detecting the census's unverified rows directly.

## Results

| feature | Chrome | servo | verdict |
|---|---|---|---|
| popover (`showPopover` + `:popover-open`) | works | **works** | **verified — row moves to IMPLEMENTED** |
| CSS anchor positioning (`anchor-name`/`position-anchor` parse) | true/true | false/false | **ABSENT confirmed** — used by increasingly many modern UI kits (floating-ui class); P2 candidate for stylo work |
| `:has()` / container queries parse | true | true | parity sanity baseline |
| `SharedArrayBuffer` presence | gated behind cross-origin isolation | **exposed unconditionally** | spec deviation (security-relevant gating missing — SAB should require crossOriginIsolated); inverse of a missing-feature gap, noted for the record |
| `Notification.permission` | default | default | interface present; delivery path still unverified (embedder-level, needs shell dig) |
| `getUserMedia` presence | function | function | present; capture path still unverified on Linux |
| wasm SIMD | false in BOTH — probe binary invalid, inconclusive | — | row stays unverified; needs valid test vector |

## Notes

- popover working means the htmlelement/anchor-independent popover path
  (top-layer rendering, light dismiss surface) is functional — meaningful
  since popover is now the dominant menu/tooltip primitive in new UI kits.
- anchor-positioning absence is the flip side: popover works but anchored
  placement doesn't, so kits relying on `anchor()` fall back to JS positioning
  (which works) — moderate impact, not breakage-class.
