# Audit increment 95 — icon-font class exonerated (ligature shaping works); youtube re-verified post-fix

Windows lane, 2026-12-02. Evidence: `inc95-fonttest.png`, `inc95-youtube.png`.

## Icon fonts — healthy (negative result, decisive)

Probe with Google Material Icons (ligature-based icon font — the hardest icon-font case, requiring OpenType GSUB ligature substitution during text shaping): **home/favorite/settings render as correct glyphs**. Roboto webfont renders in correct typeface; system-font control correct. The icon-font class is healthy including ligature shaping — weather.com's missing glyph icons (scoreboard, minor) are NOT explained by a general icon-font defect; follow-up probe with PUA-codepoint delivery (`inc95-fonttest-pua.png`) ALSO renders correct glyphs — both dominant icon-font technologies are healthy; remaining suspects narrow to COLR/SVG-in-font variants or site-specific font delivery. Low priority (cosmetic, single-site evidence).

## YouTube post-#413 — unchanged, correct

Logged-out youtube.com renders the standard empty-feed shell ("Try searching to get started") identical to inc-71 — correct behavior for the logged-out state, no regression from the image work.

## Symptom index

- negative: ligature icon fonts + webfonts verified working — do not dig general font shaping for missing-icon reports; check font technology variant (PUA/COLR/SVG-in-font) first.
