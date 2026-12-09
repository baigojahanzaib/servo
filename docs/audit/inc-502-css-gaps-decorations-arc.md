# inc-502 — css-gaps gap-decorations arc decomposition

Inventory entry: css/css-gaps at 9.2% pass, 3,166 failing subtests, largest contiguous
remaining CSS block after css-shapes. Triage verdict: **genuinely feature-absent** —
`row-rule-*`, `rule-break`, `rule-overlap`, `rule-inset` do not exist in stylo at all
(only the legacy multicol `column-rule-*` longhands exist), and no painting code in
components/layout references rule drawing outside multicol (which itself does not paint
column rules). Not a vacuous-failure artifact: expected-FAIL metadata is already in the
tree and the failures are real missing implementation.

## What the feature is (css-gaps-1)

Gap decorations draw styled lines ("rules") inside the gaps of flex, grid, multicol and
grid-lanes containers — generalizing the css-multicol `column-rule` to both axes and all
gap-capable layout modes. Property surface:

- Per-axis longhands: `column-rule-width/style/color` (existing, multicol-only) and new
  `row-rule-width/style/color`. Widths/styles/colors accept **comma-separated lists**
  repeating across multiple gaps (`rule-or-repeat` grammar in the tests) — the unusual
  parsing feature of this spec.
- Behavior longhands: `rule-break` (whether rules are interrupted at item crossings),
  `rule-overlap`, `rule-visibility-items` (between/around/all), `rule-inset` and
  junction insets (`row-rule-inset-junction-start/end` etc.) trimming rule endpoints.
- Shorthands: `column-rule`, `row-rule`, `rule`, and the `gap-decorations` family
  (bidirectional shorthands per the parsing tests).

## Test-mass distribution (1,203 files)

| bucket | files | content |
|---|---|---|
| parsing | 50 | property grammar, computed values, shorthand roundtrips |
| animation | 28 | interpolation of widths/colors/lists |
| grid | 189 | decorations in grid gaps, incl. rule-visibility variants |
| flex | 122 | decorations in flex gaps |
| multicol | 56 | extended multicol rules (incl. final-row behavior) |
| grid-lanes | 222 | decorations applied to grid-lanes containers |
| agnostic | 9 | layout-mode-agnostic behavior |

## Decomposition (single-concern PR sequence)

1. **PR1 — stylo parsing foundation** (biggest subtest-per-effort): row-rule-width/style/color
   longhands, rule-break, rule-overlap, rule-visibility-items, rule-inset + junction insets,
   comma-separated list grammars, column-rule/row-rule/rule shorthands, gap-decorations
   shorthands. Converts most of the 50 parsing files + the animation computed-value surface.
   Mirror of the mask-border arc shape: grammar spec-exactness is the only subtlety.
2. **PR2 — grid painting core**: rule lines painted in grid gaps. Grid first because tracks
   give exact gap geometry; largest file count (189). Display-list items in the container's
   painting pass; width/style/color resolution incl. repeat-across-gaps; rule-break
   interruption at spanning items.
3. **PR3 — flex painting** (122 files): same painter driven by flex line/main-cross geometry.
4. **PR4 — multicol completion** (56 files): column rules for multicol (currently unpainted
   even for the legacy property) + the new row/behavior extensions.
5. **PR5 — animation interpolation** (28 files): list interpolation rules; mostly free once
   the properties exist with proper animated types.
6. **grid-lanes application (222 files) — HONESTLY DEFERRED**: the tests apply decorations to
   `display: grid-lanes` containers, but grid-lanes layout itself does not exist in servo —
   blocked on a separate upstream-scale layout feature (masonry-class). Do not confuse with
   decoration work; these files cannot pass until a grid-lanes arc exists.

## Risks / notes

- The comma-separated repeat grammar is the main parsing novelty (multi-value list widths
  cycling across gaps) — check Gecko/Chrome serialization behavior where spec is loose.
- `rule-break`/`rule-overlap` affect painting topology (segments vs continuous lines), not
  layout geometry — no layout-engine intrusion expected beyond reading final gap geometry.
- Vacuous-pass risk is low but nonzero for painting reftests — spot-verify conversions by
  render, per the arc's established methodology.
- Legacy `column-rule` in multicol is unpainted today: PR4 therefore converts pre-existing
  css-multicol failures too — sweep that directory for conversions when PR4 lands.

## Spec grammar extraction (drafts.csswg.org/css-gaps-1, fetched 2026-12-09)

The property surface is larger than the test filenames suggest — per-axis variants of
everything (~40 properties total): `column-rule-break`/`row-rule-break`, `rule-inset` with
cap/junction decomposition (`column-rule-inset-cap-start/end`, `-junction-start/end`, plus
slash shorthand `cap / junction`). Key grammars:

- `column-rule-width` / `row-rule-width`: `<line-width-list> | <auto-line-width-list>`,
  initial `medium` — comma-separated lists cycling across gaps, with an auto-repeat variant.
  Same shape for `-style` (`<line-style-list>`, initial `none`) and `-color`
  (`<line-color-list>`, initial `currentcolor`).
- `rule-break` / per-axis: `none | normal | intersection`, initial `normal` — controls
  interruption at item crossings.
- `rule-overlap`: `row-over-column | column-over-row`, initial `row-over-column`.
- `rule-visibility-items` / per-axis: `all | around | between | normal`, initial `normal`.
- `rule-inset` family: `<inset-value>` lengths trimming segment endpoints; percentages
  resolve against the crossing gap width. Junction insets control behavior at crossings.
- `column-rule`/`row-rule` shorthands: `<gap-rule-list> | <auto-gap-rule-list>`.
- Applies-to: grid/flex/multicol/grid-lanes containers. Not inherited.

Implementation note for PR1: the list types are the work item — define list-valued longhand
types (Vec of width/style/color values with repeat semantics) rather than scalars, with
computed-value serialization that round-trips the comma grammar. The exact list grammar
definitions (`<line-width-list>` etc.) live in the spec's repeating-values section — read
them fresh when implementing.
