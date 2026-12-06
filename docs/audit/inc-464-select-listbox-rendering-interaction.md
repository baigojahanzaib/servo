# Increment 464: select listbox rendering and pointer interaction

Status: implemented and locally validated; opened for review.

## Mechanism

`<select multiple>` and `<select size != 1>` now use a persistent UA-shadow listbox instead of
the single-line dropdown representation. The listbox container inherits the host font, uses
`line-height: 1.2`, `overflow: auto`, and `height: {display_size}lh`.

Each light-DOM option is mirrored into a positional UA-shadow row. Rows are reused by index rather
than rebuilt wholesale. Each row carries `role=option` (token-list typed), an internal
`data-select-option-index`, `aria-selected`, optional `aria-disabled`, selected/disabled visual
styling, and `min-height: 1lh` so empty options remain hit-testable. Surplus rows are removed when
options are removed or the control leaves listbox mode.

Trusted pointer activation uses the original event target, climbs closed UA-shadow rows to their
internal option index, ignores disabled rows, selects exclusively on plain click, toggles additively
for Ctrl/Meta in a multiple select, sends input/change notifications, and never opens the transient
embedder picker. `Event::dispatch_inner` now passes the original dispatch target to activation
behavior because closed-shadow retargeting otherwise hides the row behind the select host. This is
also the correct conceptual input for popover/target-sensitive activation behavior, but regression
coverage should watch input activation closely.

`HTMLOptionElement::update_owner_select_label` now refreshes the owner select for every option text
mutation, not only for the selected option. This is required both for dynamically edited unselected
rows and because option elements are inserted before their text during parsing.

## Regression test

`components/servo/tests/embedder_controls.rs::test_select_listbox_row_activation` uses a real
500×500 screenshot. It verifies that selected and unselected rows initially paint differently, a
click on the disabled second row leaves `selectedIndex` at 0, a click on the enabled third row sets
`selectedIndex` to 2, the selection highlight eventually repaints onto the third row, and no
transient embedder picker opens.

The repaint assertion polls screenshots for up to one second. This is deliberate: screenshot
readiness is asynchronous and a single screenshot can race the compositor/display-list handoff even
when layout is correct. Polling does not hide a missing repaint because the test fails if the new
highlight never appears.

## Refuted hypotheses and cleanup

The apparent dynamic UA-shadow invalidation defect was refuted for this implementation. Destructive
row rebuilds, stable-row reconciliation, host reconstruction damage, row damage, and zero-duration
rendering timers were all tried while the real problem was test synchronization: manual loops over
`spin_event_loop()` did not wait wall-clock time, a frame notification could represent an earlier
scene, and a single screenshot could race the new scene. Forcing a light-DOM width change merely
forced another reflow and was never valid product evidence.

The final patch contains none of those invalidation hacks:

- no explicit host `NodeDamage` or `restyle_subtree` forcing;
- no explicit row `restyle` damage;
- no select-specific rendering-timer scheduling;
- no frame counter in shared test infrastructure;
- no layout-traversal instrumentation;
- no light-DOM style mutation in the test.

Normal attribute/text mutation invalidation is sufficient for the closed UA-shadow rows. Focused
release validation passed repeatedly after cleanup, including:
`test_select_listbox_row_activation`, `test_accessibility_native_input_click_actions`,
`test_accessibility_select_listbox_activation_does_not_open_picker`, `test_control_show_and_hide`,
and `test_input_mode_ime`.

## Implementation notes

- `display: none` for the hidden dropdown/listbox pieces must come after their base style strings;
  `SELECT_BOX_STYLE` contains `display:flex` and overrides an earlier `display:none`.
- ARIA `role` is token-list typed in Servo and must be set with `set_tokenlist_attribute`.
- Rows are intentionally semantic internally, but accessibility exposure of these UA rows is not
  part of this increment. Naive exposure previously triggered `Node removed from accessibility tree
  wasn't rooted`; stable-row reconciliation is preparation, not proof. Exposure needs a separate
  accessibility ownership/removal mechanism fix.
- Keyboard interaction, optgroup rows, separators, scrolling selected rows into view, and complete
  multiple-selection keyboard semantics remain future increments.
- Running all embedder-control tests in one Rust test process can fail with pre-existing global
  `OPTIONS` reinitialization (`Already initialized`); run focused tests individually.

## Parallel WPT shard

Shard 2 completed with exit status 0. Artifacts preserved under
`~/wltest/full-wpt-2026-12-05/shard-2-of-3/`: `wptfyi-wptreport.json` (99MiB), `wptfyi-stderr.log`,
`wpt.exit`, and `BUILDINFO.txt`.
