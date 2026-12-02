# inc-111 — a11y Linux end-to-end verification batch 2: empty-alt, static text, chrome roles; whitespace-noise finding

Date: 2026-12-02. Lane: linux. Status: verification — all items confirmed through the real AT-SPI consumer chain.

## Method

Same harness as inc-108 (release binary, Xvfb, AT-SPI bus, pyatspi client walk) plus
FEATHER_DIAGNOSTICS=accessibility-tree engine-side ground truth where the consumer
walk is ambiguous.

## Verdicts

- **Empty-alt presentational (#459): WORKS end-to-end.** Probe: `<img alt="">` +
  `<img alt="RealAltText">` side by side. AT-SPI walk exposes ONLY the real-alt
  image (`image : RealAltText`); the empty-alt image is absent from the consumer
  tree. Engine-side print confirms: no visible Image node for the empty-alt img.
- **Static text exposure (#455): WORKS end-to-end.** Text reaches ATs as
  Label-role nodes carrying the text as their accessible name: links expose
  `label : NavLinkOne` children, paragraph text appears as `Label "TextAfter"`
  in the engine tree. Screen readers can now speak static content — the worst
  gap noted in inc-108 is closed.
- **Shell chrome roles (feather#727): WORKS end-to-end.** Tabs are `page tab`
  with titles and selected state, all toolbar buttons are `push button` with
  correct names, the omnibox is a labeled `entry`. Before: everything `unknown`.

## Findings / remaining gaps (ranked)

1. **Whitespace-only Label noise** — engine tree serializes whitespace-only text
   runs as visible `Label " "` nodes (e.g. `#8: Label " "` between elements).
   They reach AT-SPI as bare empty `label` entries, polluting the linearized
   reader output. Fix: skip whitespace-only (or zero-width) text when serializing
   static text nodes. Lane-scale, one filter in the text serialization path.
2. **No AT-SPI Text interface semantics** — text reaches ATs as flat Label names,
   but caret/selection/offset navigation (the Text interface) remains absent:
   accesskit_atspi gates it on `supports_text_ranges()`, which requires
   character-level positional data the engine does not produce. Architectural,
   engine-side; partially mitigated now that flat text at least REACHES ATs.
3. **Passive chrome widgets still `unknown`** — window controls and the
   workspace dot row lack roles. Cosmetic, low priority.

## Note on parallelism

The mac lane's inc-108/109/110 cover engine-side unit verification of the same
producer features. This increment is the Linux consumer-chain complement: what a
real screen reader actually receives.
