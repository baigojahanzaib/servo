# Increment 210 — popover verified functional-core; :open pseudo-class missing

## Verdict: the audit's "PARTIAL attribute-based" understates it — popover is
functionally usable today. Empirical (display :0, debug build):

- **Declarative invokers work**: real mouse click on `<button popovertarget>`
  opens the popover — `toggle` event fires with correct `newState:open`, zero JS
- **Top-layer rendering works**: showPopover() renders the element centered above
  dimmed base content (screenshot-verified) with UA `position:fixed` applied
- **API surface complete**: popover attribute reflection, showPopover/hidePopover,
  popoverTargetElement all present; toggle events fire on both programmatic and
  invoker paths

## Gaps (named, small)
- **`:open` pseudo-class never matches** — not even a frame after showPopover()
  (probe: `sync:open=false, raf:open=false`). Stylo-side pseudo support missing
  or not wired to popover state. Sites using `.x:open {}` styling hooks break
  silently. Small isolated stylo increment.
- **Light-dismiss works**: click-outside closes the popover (`toggle:closed` verified with real clicks).
- Anchor positioning is a separate feature track entirely.

## Impact assessment
popover-based menus/dialogs/tooltips are functionally whole — invokers, top-layer,
toggle events, light-dismiss all verified working. The :open gap hits CSS-only
consumers. Not a blocker for the popover-using long tail; upgrade the row to
IMPLEMENTED-core when the table next folds.
