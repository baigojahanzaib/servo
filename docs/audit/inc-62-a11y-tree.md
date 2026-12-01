# Inc 62 — accessibility tree: live pipeline exists, empirical depth unverified

## Static findings
Servo has a real accessibility pipeline, not a stub:
- accesskit + accesskit_consumer are workspace deps wired through components/servo and components/constellation (`TreeId`, `ActionRequest` in constellation.rs).
- Script-side integration is live: `element.rs` computes accesskit nodes (`accesskit_node_query`), maintains an `ACCESSKIT_ROLE_TO_ARIA_ROLE` mapping, and tracks incremental tree damage (`add_pending_accessibility_damage(cx.no_gc(), AccessibilityDamage::Node)` on attribute mutation) — meaning the tree updates dynamically as the DOM mutates, the correct architecture.
- ARIA reflection exists: ARIAMixin.webidl is present.

## What is NOT verified
- Whether the tree reaches the Linux AT-SPI bus end-to-end (accesskit has a Unix/AT-SPI adapter — is it enabled in the feather build, and does a real screen reader / AT-SPI client see nodes?)
- Node depth: which roles/names/states are populated per element type; whether name computation follows accName spec.
- Action dispatch: ActionRequest exists in the constellation, but whether e.g. click actions route back into DOM activation is unverified.

## Empirical test plan (next session)
1. `apt install python3-pyatspi` (not currently installed — import fails).
2. Launch feather on a semantic test page (links, buttons, headings, form controls with labels).
3. pyatspi: walk the tree from the feather toplevel — count nodes, dump roles+names. Discriminators: links exposed with ATK_ROLE_LINK + correct names; buttons actionable; text content present.
4. Compare against firefox on the same page as a reference baseline.
Cost: ~30-60 min including environment setup.
