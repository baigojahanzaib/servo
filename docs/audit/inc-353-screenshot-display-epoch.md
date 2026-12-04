# Increment 353: screenshot display-list epoch

## Finding

The rendering-update optimization in `servo#665` intentionally skips reflow and renderer epoch updates when a rendering tick leaves layout untouched. `Document::current_rendering_epoch` still advances on every tick, including those skipped ticks. Screenshot readiness then reported an epoch which had never been sent to the renderer, so the paint-side screenshot state machine waited forever for matching display-list state.

Instrumenting the unmodified accessibility expand/collapse test showed the mismatch directly: script reported screenshot readiness at `Epoch(3)`, while the renderer's latest epoch for the pipeline was only `Epoch(1)`. This made the accessibility test harness hang before it could forward the action; it was not an accessibility-action delivery failure.

## Change

The document now tracks the latest rendering epoch whose display-list state was actually reported to the renderer. Screenshot readiness uses that display-list epoch instead of the optimistic rendering-update epoch. Renderer-visible updates still advance through the existing `paint_api.update_epoch` path; no-op rendering ticks do not create unattainable screenshot expectations.

## Validation

- `test_accessibility_expand_collapse_actions` passes unmodified locally.
- `test_accessibility_contenteditable_value_action` passes unmodified locally; the resulting editable text is `replacement`.
- Full accessibility integration test run: pending.
- No native macOS validation was performed on this Linux VM.
