# Increment 354: accessibility damage wake-up

## Finding

Accessibility-only DOM mutations correctly recorded pending accessibility damage, but only set the script thread's `needs_rendering_update` flag. When mutation runs after the rendering step of the current event-loop turn, no input, timer, or renderer message remains to wake the parked script thread. The pending damage can then wait indefinitely and accessibility integration tests time out even though the DOM mutation itself succeeded.

This was exposed after `servo#816` fixed the unrelated screenshot-epoch harness hang: `test_accessibility_accesskey` executed its `accesskey` mutation and recorded accessibility damage, but no tree update was emitted.

## Change

Accessibility damage now pairs the immediate rendering-update flag with a zero-delay rendering timer. This preserves same-turn coalescing while ensuring that a subsequently parked script thread is woken through the timer channel. The same wake path is used for general node damage, rooted-node damage, and live control-state damage.

## Validation

- `test_accessibility_accesskey` passes unmodified locally.
- No native macOS validation was performed on this Linux VM.
