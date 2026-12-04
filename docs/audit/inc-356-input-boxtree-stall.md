# Increment 356: input mutation box-tree stall

## Evidence

After servo#821, dynamic input mutations reliably reach rendering and accessibility damage propagation. Instrumented `test_accessibility_dynamic_input_text_updates` showed:

1. Setting the input value completes in script and produces two `AccessibilityDamage::Node` entries.
2. The next rendering update drains those entries and sends a reflow to layout.
3. Layout enters `restyle_and_build_trees`, completes style traversal, and enters `compute_damage_and_rebuild_box_tree`.
4. The test then waits without reaching the post-box-tree marker. During shutdown the computation unwinds far enough to serialize the correct accessibility tree containing value `two`.

This rules out missing accessibility damage, failure to wake the script thread, and the pre-servo#821 input `input_type` layout borrow as the remaining cause. The remaining stall is inside partial box-tree damage propagation/rebuild for the mutated text input or its UA shadow subtree.

## Constraints

Do not treat shutdown-time serialization as a pass: the embedder never receives the update during the test's normal event-loop spin. A fix must make the mutation reflow complete before close.

## Validation boundary

Diagnosis was performed on the Linux development VM. No native macOS validation is claimed.

## Correction

This increment's causal conclusion is superseded by inc-357. The shutdown-correlated progress was caused by the test dropping its only `WebView` handle inside `evaluate_javascript`; it was not evidence of a box-tree deadlock.
