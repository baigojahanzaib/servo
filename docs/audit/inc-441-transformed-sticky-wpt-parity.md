# Transformed sticky WPT parity

## Verdict

Servo now matches the geometry asserted by the existing transformed-sticky WPTs for all six cases that can be reproduced through in-process integration tests:

1. `scale(2)` on a stuck element: offset 0;
2. `rotateX(60deg)` on a stuck element: offset 75;
3. `perspective(3px) translateZ(1px)` on a stuck element: offset 25;
4. `translateY(-100%)` before the sticking point: offset 0;
5. `translateY(50%)` after sticking: offset 100;
6. a translated container around a stuck element: offset 150.

These values come directly from `css/css-position/sticky/position-sticky-transforms.html` and `position-sticky-transforms-translate.html`. The integration tests use the same scroller dimensions, sticky offset, element dimensions, scroll positions, transforms, and `getBoundingClientRect` assertions as those WPTs.

## Validation

Each of the six focused Linux webview tests passes when invoked in its own process. The multi-test webview binary cannot construct multiple independent Servo instances in one process because global Servo options are already initialized; this pre-existing harness limitation is unrelated to the geometry assertions.

## WPT metadata

The existing `.ini` expected-FAIL entries are intentionally unchanged. Although the replicated assertions pass, the actual WPT harness has not run: servoshell compilation is still blocked by the unrelated `accesskit_atspi_common`/`accesskit` type incompatibility documented in `inc-439-transformed-sticky-layout.md`. The metadata should only be updated after an actual WPT run produces passing results.
