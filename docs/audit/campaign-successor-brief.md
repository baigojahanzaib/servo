# Feather Servo conformance campaign — successor session brief

Written at the close of the post-pref-sweep session (Dec 17, 2026) after [servo#1435](https://github.com/baigojahanzaib/servo/pull/1435) / [servo#1436](https://github.com/baigojahanzaib/servo/pull/1436) merged. Everything below is verified against the inc-529 audit ([servo#1434](https://github.com/baigojahanzaib/servo/pull/1434)).

## Allocation 1 — calc-size M4 (the big one, ~1,500 subtests)

Layout-time intrinsic resolution of keyword-basis calc-size. The complete handoff is in `docs/audit/calc-size-atomic-implementation-map.md` — read it first; it is precise about the integration seams. Key facts the map may understate:
- **Keyframes DO route through `StyleAdjuster::adjust()`** (`cascade.rs` ~line 422) — the earlier "keyframes bypass adjustment" analysis in the map's M3c-experiment section is wrong. The interpolation regression mechanism is subtler: animation operates on computed values where the calc-size has already been collapsed, so transitions that START from calc-size values behave as length-percentage interpolation while spec expects calc-size interpolation semantics — the correct fix is computed-value structured retention for animating keyword bases, not adjuster surgery.
- Numeric calc-size is DONE ([servo#1433](https://github.com/baigojahanzaib/servo/pull/1433)) via the compute-collapse architecture: structured specified values (canonical serialization), plain computed values. M4 extends this to keyword bases where the collapse target is not a length-percentage but a resolved keyword — hence the layout coupling.
- Interpolation test expectations are adaptive (harness generates them from parse support) — flips when partial support lands are strict-spec-expectation failures, judged against wpt.fyi consensus, not servo-internal correctness.

## Allocation 2 — streaming script machinery (unsafe variants, ~100-200)

[servo#1435](https://github.com/baigojahanzaib/servo/pull/1435) shipped progressive insertion for SAFE variants. Unsafe variants still buffer at close because progressive visibility of script-bearing content needs the full streaming script machinery: defer/async ordering, parser-blocking semantics, importmap interaction. The tokenizer-suspension mechanism (html5ever yields `TokenizerResult::Script` at every script end-tag — consumers must loop past it) is now understood and documented in the PR.

## Allocation 3 — small-mass tails (~150-250 aggregate, low priority)

- corner logical properties (corner-top-left-shape etc., ~52): real per-corner border machinery, not a pref wire.
- Unwired prefs worth tens each: check `dom_` pref list against vendored stylo features — the batch-1 sweep ([#1430](https://github.com/baigojahanzaib/servo/pull/1430)) drained the big ones; what remains gates incomplete machinery mostly.
- Exactness tails in stream CE-reaction timing, reentrancy, TT createParserOptions.

## Confirmed non-starters (do not re-probe)

- **css-mixins** (@function/dashed functions, ~620): ZERO machinery in vendored stylo — no rule type, no dashed-function values. From-scratch multi-week.
- **css-if** (~250): same verdict.
- typed-om-dependent subtests (~30 in calc-size files): `computedStyleMap()` doesn't exist in servo at all.

## Verified methodology (do not relearn)

- Consensus/oracle procedure, isolation-verdict protocol for crash-cascade artifacts, validation-build-of-exact-committed-tree discipline, ini regeneration in-PR — all in `docs/audit/canonical-full-wpt-measurement-procedure.md` ([servo#1420](https://github.com/baigojahanzaib/servo/pull/1420)) and the inc-528/inc-529 audits.
- `img` dropped by the default sanitizer is SPEC-CORRECT — do not "fix" it.
- html5ever tokenizer suspends at script end tags; incremental consumers must resume.
