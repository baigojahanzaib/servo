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

## Progress update — M1/M2/M3a/M3b landed (2025-12-17, branch devin/1797480737-calcsize-m1)

Compile-verified in stylo, unpushed-validation pending post-measurement full build:

- **M1**: `size` leaf in specified+computed calc leaf enums; arithmetic-opaque
  (never merges/resolves numerically); survives compute conversion both directions;
  replaces the NaN-marker hack in the Deferred substitution path.
- **M2**: `GenericCalcSizeBasis` + `GenericCalcSize` in generics/length.rs;
  `CalcSize` variant on both `GenericSize` and `GenericMaxSize` (animation(error));
  sum stored as a length-percentage whose calc tree carries size leaves — no
  parallel calc machinery. Layout consumers (sizing.rs, stylo_taffy/convert.rs)
  have honest automatic-sizing fallbacks — behavior-identical to the previously
  unparseable forms.
- **M3a**: non-degenerate keyword-basis calc-size parses structured (Size + MaxSize).
- **M3b**: bare-sum serialization — a calc tree containing size leaves is never
  valid standalone, so `contains_size_leaf()` at CalculationRoot elides the calc()
  wrapper. `calc-size(auto, size + 10px)` round-trips in canonical spec form.
- **Substitution primitive**: `substitute_size_leaves` tree rewrite landed,
  not yet wired into compute.

## Newly discovered spec surface (from calc-size-parsing.html close read)

- **`any` is a calc-size basis keyword** (`calc-size(any, 50px)` valid) — not in
  the original integration design; needs a basis variant.
- **Nested calc-size bases are valid**: `calc-size(calc-size(any, 30px), size)` —
  the basis grammar recurses through <length-percentage>.
- **`sign(size)` and division `size / 2` must work**: canonical serialization
  `calc-size(fit-content, 30px + (0.5 * size))` — the opaque-leaf arithmetic
  handling must interoperate with the math-function machinery (sign/abs of
  unresolved size stays symbolic).
- Degenerate-basis-validation edge: `calc-size(calc-size(2in, 30px), 25em)` →
  inner numeric calc-size canonicalizes basis units (`192px`) — substitution
  fidelity matters even in specified values.

## Remaining milestones (updated)

- **M3c**: compute-time substitution for numeric bases — the precise seam
  analysis (2025-12-17): numeric structured parse was implemented and then
  DELIBERATELY REVERTED after the regression analysis: structured forms carry
  `animation(error)`, so numeric forms becoming structured would regress the
  +170/+443 interpolation conversions (which depend on numeric calc-size
  animating exactly as its substituted plain calc — semantically correct per
  spec since numeric substitution is exact sugar). The correct architecture:
  (1) numeric forms parse STRUCTURED (serialization fidelity), (2) at compute
  time the numeric basis substitutes into the sum and the computed value
  COLLAPSES to the plain LengthPercentage variant — making animation identical
  to today by construction, and (3) keyword bases keep structured computed
  form. The collapse must happen in the ENUM's compute, not the struct's —
  requiring manual ToComputedValue impls for the concrete Size/MaxSize
  instantiations (remove ToComputedValue from the derives; coherence is fine
  since trait+types are stylo-local). The layout-seam resolver
  (resolve_numeric_calc_size, already landed) then becomes a no-op safety net.
  The parse-side revert is marked with a NOTE comment at the intercept.
- **M4**: layout-time intrinsic resolution for keyword bases — the mass carrier.
  After M3c, numeric-basis calc-size can resolve in layout as ordinary calc
  arithmetic (no intrinsic machinery needed) — a cheap partial conversion of
  the layout mass is available BEFORE the full intrinsic hook.

## M3c experiment result (2025-12-17) — adjuster-collapse is necessary but not sufficient

The compute-collapse was implemented via `adjust_for_calc_size` in the style
adjuster (collapses numeric-basis calc-size to plain LP before layout/animation).
Static behavior verified perfect: computed `calc-size(100px, size + 50px)` →
`150px` while specified retains canonical `calc-size(100px, 50px + size)`.
BUT the A/B measurement still regressed interpolation files (height-interpolation
410→356): **keyframe interpolation operates on keyframe computed values, which
never pass through element style adjustment** — endpoints animate as structured
forms hitting animation(error) regardless of the element-side collapse. The
collapse must therefore happen in the compute path itself (manual ToComputedValue
with variant collapse as originally designed), not in the adjuster — OR animation
endpoints must collapse through whatever cascade `apply_declarations` uses for
keyframes (the adjuster comment at style_adjuster.rs adjust() notes the animation
callsite explicitly). This is the precise M3c follow-up for the fresh session.
The numeric-only restricted parse is on the dig branch tip; it is NOT shippable
as-is per the oracle rule.
