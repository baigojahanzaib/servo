# Stylo fork state and calc-size implementation plan

Corrects and supersedes parts of `stylo-fork-decision-input.md` (written without knowledge
of the late-November container-queries lane).

## The fork already exists and is active

- `Cargo.toml` `[patch."https://github.com/servo/stylo"]` already repoints all eight stylo
  crates (selectors, servo_arc, stylo, stylo_atoms, stylo_dom, stylo_malloc_size_of,
  stylo_static_prefs, stylo_traits) to `vendor/stylo/` path dependencies.
- The vendor was established by `b3d32c90bc7` (container queries phase 1) and already
  carries feature work: container queries are implemented end-to-end (parse + cssom +
  persisted-size bridge + layout convergence), plus interpolation patches (#1329, #1330,
  #1336).
- **Fork mechanics are therefore a solved problem — new CSS feature work is direct
  in-tree implementation in `vendor/stylo`, following the container-queries template.**

### Sync procedure (documentation the coordinator asked for)

The vendored tree derives from upstream `servo/stylo` but is not pinned to a rev in any
machine-readable way — the Cargo.toml rev is dead since the patch section overrides it.
Re-sync procedure when needed: (1) diff `vendor/stylo` against the upstream rev it was
vendored from at container-queries vendoring time; (2) upstream improvements are
cherry-picked manually as ordinary commits; (3) there is no automated sync — divergence
is managed by keeping feature patches self-contained and upstream-shaped. If a full
re-vendor is ever needed, diff the live tree against upstream tip, port the local
commits (container queries, interpolation fixes) onto the new base, and validate with
the full WPT measurement procedure before landing.

## calc-size() implementation plan

### What the feature is (CSS Values 5)

`calc-size(<calc-size-basis>, <calc-sum>)` — basis is `auto | stretch | fit-content |
min-content | max-content | <length-percentage>`; the calc-sum may reference the keyword
`size` for the basis's resolved value. Companion: the `interpolate-size` property
(`numeric-only | allow-keywords`) gating intrinsic-size interpolation.

### Verified failing mass (inc-528)

- calc-size-function files: 975/1074 failing — layout-resolution-dominated
  (calc-size-height 4/37, flex-basis 7/33, typed-om 0/19), parsing slice smaller
  (calc-size-parsing 56/94).
- interpolate-size files: 904/2001 failing — mostly animation/interpolation behavior.
- All of it is pure feature-gate: `CSS.supports` returns false for everything.

### Integration points (mapped against the live tree)

1. **Parsing — calc tree level** (`vendor/stylo/style/values/specified/calc.rs`):
   `calc-size` is NOT a math function inside the calc tree; it is a top-level production
   anywhere `<length-percentage>` is accepted. Inside its calc-sum, the keyword `size`
   is a new leaf type. The parse entry points are the `parse_in_calc` / function-dispatch
   sites around `specified/calc.rs:996` (`CalcNodeParser::parse`).
2. **Representation** (`generics/calc.rs:338` `GenericCalcNode<L>`): precedent candidates
   — either a new leaf variant for `size` plus a wrapper type on the length-percentage
   enum, or (gecko's approach) a dedicated `CalcSize` struct holding basis + calc tree.
   The length-percentage generics live in `generics/length.rs`; `LengthPercentageOrAuto`
   etc. wrap it — calc-size values must flow through those wrappers transparently.
3. **Computed values + resolution**: the basis must resolve against the element's
   intrinsic sizes — the deep part. `auto` resolves to the used size; `min-content`/
   `max-content`/`fit-content` require intrinsic size computation **from layout**.
   This is layout-engine integration, analogous to what container queries needed for
   container size evaluation — the persisted-size bridge pattern may be reusable.
4. **`interpolate-size` property**: mechanical property registration (two keywords)
   in the properties longhand tables, plus cascade. Cost: hours.
5. **Interpolation** (`values/animated` machinery): intrinsic-size interpolation gated
   on interpolate-size; calc-size values interpolate component-wise when bases match.
   Depends on (3) for pixel values at interpolation time.
6. **Pref gate**: follow the `layout.css.*.enabled` pattern (`gecko = true` default
   means the servo build evaluates false — open the gate for servo like the container
   queries lane did).

### Honest cost shape

- Slice 1 (parse + serialize + typed-om): days, converts calc-size-parsing/typed-om
  partially (~50-80 subtests) but NOT the layout mass — and must be careful not to
  regress currently-passing non-calc-size cases.
- Slice 2 (resolution for length/percentage bases + width/height application): days,
  converts the simple layout cases.
- Slice 3 (intrinsic basis resolution via layout integration) + interpolation: the
  week-scale tail that carries most of the 1,900.

The honest full-conversion cost is days-to-week, larger than the "days" first estimate —
the resolution-in-layout piece is the same depth class as container queries was.
The mass-per-effort remains the best on the board; nothing else is within 4x.


## Progress since this plan was written

- [#1423](https://github.com/baigojahanzaib/servo/pull/1423) merged: interpolate-size property
  (parse + computed + cascade). New-property recipe validated end-to-end.
- [#1424](https://github.com/baigojahanzaib/servo/pull/1424) merged: calc-size() slice 1 —
  length/percentage bases via parse-time substitution (+170 subtests, zero regressions).
  `calc-size(100px, size + 50px)` computes and lays out correctly.

## Refined design for the keyword-basis slice (post-slice-1 analysis)

Slice 1 deliberately traded serialization fidelity for zero blast radius. Everything
remaining requires the structured representation:

1. **Serialization/canonicalization**: the parsing tests expect `calc-size(0px, 0px)` to
   round-trip — substitution erases the spelling, so even purely-numeric cases need the
   structure preserved in the specified value.
2. **Representation site**: calc-size belongs in the sizing generics —
   `GenericSize`/`GenericMaxSize` (`generics/length.rs:156`) — as a
   `CalcSize(Box<GenericCalcSize<..>>)` variant, NOT inside LengthPercentage: the basis
   keywords are exactly the sizing keywords (auto/min-content/max-content/fit-content/
   stretch/content), and layout already resolves those through the intrinsic-size
   machinery (`components/layout/formatting_contexts.rs` etc).
3. **The `size` marker**: needs a calc leaf variant that survives to computed values
   (resolution is layout-time); computed calc resolution gains a sizing-context parameter
   or the resolution happens in layout's sizing code directly.
4. **Interpolation**: keywords interpolate when `interpolate-size: allow-keywords` —
   the pieces already landed make this a matter of computing keyword sizes to px at
   animation time — again layout-coupled.
5. **typed-om is a separate feature dependency**: `computedStyleMap()` does not exist
   in servo at all — calc-size-typed-om.html (19) and interpolation-expansion (11)
   cannot convert regardless of calc-size work.

Confirmed cost: multi-session dig through style+layout. Mass remaining in the cluster:
~2,500 failing subtests of which ~2,000 are keyword-basis/interpolation/layout mass and
~30 typed-om-blocked.
