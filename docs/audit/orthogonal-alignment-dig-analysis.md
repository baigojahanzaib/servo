# Orthogonal-flow alignment dig — implementation-ready analysis

Discovered during the post-campaign full-WPT audit (#1356): css-align vertical
writing-mode testharness files regressed from baseline — justify-self-vlr/vrl-*
18→2 subtests, align-self-vlr/vrl-* 14→2 (−166 subtests net in css/css-align).

## Behavior-verified root cause

Probe (pinned campaign binary, `--enable-experimental-web-platform-features`):
horizontal-tb items in a vertical-lr container sit at offsetY=0 regardless of
`justify-self` (start/center/end/stretch all identical). The alignment
distribution never reaches the cross-axis for orthogonal boxes. Repro:
/tmp/align-repro.html (vertical-lr 40px container, horizontal 20px items).

## Machinery analysis

Two in-flow block layout paths exist:

1. `components/layout/flow/mod.rs` — IndependentFormattingContext path. Has the
   orthogonal transposition arc (#1286–#1304): margins/padding/border transpose
   direction-aware into CB axes at the `is_orthogonal` site (~line 1472).
   BUT `solve_margins`/`solve_inline_margins_for_in_flow_block_level` still
   distribute justify-self free space along the box's own inline axis using the
   box's inline size — the wrong axis for orthogonal boxes. Correct behavior:
   free space = CB inline size − box margin-box extent *in the CB-inline axis*
   (which is the box's block-axis margin-box extent), distributed per
   justify_self_alignment, applied to `margin_flow.inline_start` /
   `effective_margin_inline_start` AFTER transposition (post-transposition
   application sidesteps all direction reasoning).

2. `components/layout/flow/same_formatting_context_block.rs` — plain nested
   blocks (the common case, and the one the css-align tests exercise). Has NO
   orthogonal transposition at all — margins never transpose, positioning is
   effectively horizontal-mode reasoning throughout. Orthogonal boxes only ever
   coincidentally position correctly (small zero-margin boxes at start-of-flow).
   This is why the tests fail wholesale rather than partially.

## Regression-vs-vacuous question

Undetermined whether baseline passes were genuine or vacuous — requires a
pre-campaign binary rebuild (20+ min). Irrelevant to correctness: behavior is
wrong today either way. The audit (#1356) disclosed it as orthogonal-transposition
collateral; the honest framing is that the transposition arc converted
independent-formatting-context orthogonal sizing but left alignment and the
entire same-formatting-context path behind.

## Implementation plan (lane-sized, est. 1–2 days with oracle battery)

1. same_formatting_context_block: port the orthogonal margin/padding/border
   transposition from flow/mod.rs (the pattern is proven there).
2. Both paths: post-transposition orthogonal justification —
   `free = cb.inline_size − (margin_block_sum + padding_border_block_sum + block_size)`,
   applied when both block margins non-auto, added to margin_flow.inline_start
   and effective_margin_inline_start.
3. justify-self: stretch for orthogonal boxes stretches the block axis in the
   box's own frame — separate sizing-lane consideration.
4. Oracle: css-align blocks/*vlr*/vrl* families + full css-writing-modes suite
   + css/css-align regression oracle. Expect conversions across css-align AND
   css-writing-modes alignment-dependent reftests.

## Verbatim probe evidence

```
offsetY=0 offsetX=0 h=20 w=20   (justify-self: start  — correct)
offsetY=0 offsetX=0 h=20 w=20   (justify-self: center — should be offsetY=10)
offsetY=0 offsetX=0 h=20 w=20   (justify-self: end    — should be offsetY=20)
offsetY=0 offsetX=0 h=20 w=20   (justify-self: stretch— should be h=40)
```

## 2026-12-12 dig results — deeper than assessed

Dig iteration findings (instrumented probes, release builds):

1. **Routing decoded**: orthogonal in-flow boxes never reach
   `same_formatting_context_block` (instrumentation never fired) — they all
   route through the IndependentFormattingContext path in flow/mod.rs, which
   has the transposition machinery. The same-formatting-path analysis above
   is therefore NOT the operative issue for these tests.

2. **Justification computation implemented and verified correct**: in the
   `is_orthogonal` branch (~line 1472), post-transposition free-space
   distribution computes correct per-item values (start=0, center=10, end=20
   for the 40px/20px probe). BUT the rendered positions don't follow —
   the placement pipeline downstream loses them.

3. **Fragment margin construction bug found (real, orthogonal-specific)**:
   `PhysicalBoxSides::from_pbm(&pbm, margin, box_writing_mode)` builds the
   fragment's physical margins from the UNTRANSPOSED box-axes margins, so
   nothing computed in CB axes (including justification) reaches parent
   placement. Fix attempted: build from `margin_flow` with
   `containing_block_writing_mode` — compiles, logically correct (margins are
   physically invariant), but INSUFFICIENT alone — rendered positions unchanged.

4. **The killer finding**: even NON-orthogonal `justify-self: end` is broken.
   Horizontal-tb control probe: center → offsetX=10 correct; end → offsetX=10,
   should be 20. So servo has a deeper justify-self placement bug in the
   inline-margin/free-space pipeline that has nothing to do with orthogonal
   flows. The orthogonal tests can't convert until THAT is fixed — and fixing
   it may regress currently-passing horizontal justify-self tests that depend
   on the buggy behavior (oracle battery essential).

5. Note: probe items with `justify-self` non-stretch correctly shrink to
   fit-content (20px) — the automatic-inline-size machinery works.

Verdict: lane-sized, sequence is (a) decode + fix the general justify-self
end-placement bug in horizontal mode with full oracle, then (b) orthogonal
justification (implementation already prototyped, in stash@{0} of the linux
lane VM), then (c) stretch semantics. Est. multi-day with oracle batteries.
