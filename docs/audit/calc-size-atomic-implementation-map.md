# calc-size atomic slice — precision implementation map

Companion to `stylo-fork-and-calc-size-plan.md`. Written 2025-12-17 after mapping every
machinery site in the live tree; intended to make the multi-session dig mostly mechanical.

## Atomicity recap

The remaining ~2,000 subtests are indivisible: parsing tests demand `calc-size()`
serialization round-trip even for degenerate forms, but structured degenerate forms
regress the +443 interpolation conversions (which depend on degenerate→plain-keyword
mapping) unless structured animation works, which requires layout-time intrinsic
resolution. Every path passes through the full machinery below.

## Milestone ordering (each independently compileable/committable)

### M1 — the `size` calc leaf (pure representation, no behavior change)

`vendor/stylo/style/values/specified/calc.rs`:
1. `enum Leaf` (line ~111): add variant `Size`. Derives already present include ToCss —
   needs a manual impl or `#[css(skip)]` handling: `size` must serialize as the ident `size`.
2. `impl ToTyped for Leaf` (~line 134): `Size` returns `Err(())` like other unsupported.
3. `impl generic::CalcNodeLeaf for Leaf` (~line 393): audit every method —
   `unit()`/`numeric_type()` must return the length-or-percentage type shape so that
   unit arithmetic treats `size` like a length-percentage leaf; `simplify` must treat
   `Size` as opaque (never merged, never dropped).
4. `generic::CalcNode::try_sum_in_place` (generics/calc.rs:992): verify NaN-fusion class
   bugs cannot absorb `Size` — the in-place merge logic keys off unit compatibility;
   `Size` must be unit-compatible-in-type but never numerically mergeable. The correct
   semantic: `size + 10px` stays a two-child sum; simplification must NOT constant-fold it.
5. Resolution path `resolve_internal` (generics/calc.rs:1291): `Size` hits `Err(())`
   unless a substitution is in effect — this is the hook point for layout-time resolution
   (M4) and compute-time numeric substitution (M2).

Blast radius control: `Size` is only ever constructed by the calc-size parse path, so
every other calc consumer never sees it — match arms can `unreachable!` in truly
size-free contexts ONLY if the compiler verifies exhaustiveness; prefer honest handling.

### M2 — structured representation in sizing generics

`vendor/stylo/style/values/generics/length.rs` (`GenericSize` line 156, `GenericMaxSize`):
- New variant `CalcSize(Box<GenericCalcSize<LengthPercent>>)` on both, where
  `GenericCalcSize` is a new struct in the same file:
  `basis: CalcSizeBasis<LengthPercent>`, `sum: calc tree containing Size leaves`.
- `CalcSizeBasis`: `Auto | MinContent | MaxContent | FitContent | Stretch | Numeric(LengthPercent)`.
- Threading cost: every consumer of GenericSize matches on variants — layout
  (`components/layout/`), the computed-value conversion, animation. Because the variant
  carries `#[animation(error)]` initially, animation surface is deferred safely.
- Compute conversion: numeric bases substitute at compute time exactly as slice-1 did
  at parse time (moves the substitution later — preserves serialization); keyword bases
  compute to a keyword-basis structured computed value (new computed-side representation).

### M3 — parse + serialization round-trip (converts the 33 parsing subtests)

- `specified/length.rs` `Size::parse_quirky_internal`: replace the current intercepts
  with construction of the structured form. KEEP the degenerate-keyword → plain keyword
  mapping for `calc-size(<keyword>, size)` exactly as-is (required to not regress +443).
  Structured forms: everything else — numeric non-degenerate and keyword non-degenerate.
- Serialization: `ToCss` on the structured value writes `calc-size(<basis>, <sum>)`
  with the sum's serialization printing `size` leaves as the ident.
- Speculative risk: computed-value serialization of unresolvable keyword forms — per
  spec the computed value retains the calc-size structure; servo must not resolve to a
  bogus px. Until M4 lands, layout application treats keyword-basis calc-size as `auto`
  (documented fallback — converts parsing mass without regressing layout tests, which
  already fail today since the forms are rejected outright).

### M4 — layout-time intrinsic resolution (the mass carrier, ~1,500+)

- The `size` leaf resolution hook (M1.5) gains a sizing context: when layout resolves
  the keyword basis, it computes the intrinsic size via the existing intrinsic-sizing
  machinery (the same paths `min-content`/`max-content` width resolution use in
  `components/layout/formatting_contexts.rs` and flow sizing), substitutes into the sum,
  simplifies, yields px.
- Container-queries lane precedent: persisted-size bridge pattern in the vendored fork
  shows how layout-coupled evaluation was plumbed before — follow that template.
- `interpolate-size: allow-keywords` animation: keyword sizes compute to px at animation
  time through the same hook; component-wise interpolation when bases match.

### M5 — typed-om blocked mass (separate feature, NOT this dig)

`computedStyleMap()` does not exist in servo — calc-size-typed-om.html (19) and
interpolation-expansion (11) cannot convert regardless. Out of scope.

## Verification discipline

Per-cluster measurement against the inc-528 oracle after each milestone; the parsing
subtests (33) convert at M3; layout mass at M4. Zero-regression gate per standing
protocol — special attention to the +613 calc-size conversions already banked and the
width/height/min/max sizing consumers of GenericSize.
