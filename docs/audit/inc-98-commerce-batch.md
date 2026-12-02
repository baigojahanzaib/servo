# Audit increment 98 — commerce/social batch post-fix: pinterest flawless, walmart strong, target bot-walled (environmental)

Windows lane, 2026-12-02. Post-#413 binary, 50s captures. Evidence: `inc98-pinv.png`, `inc98-walmv.png`, `inc98-tgtv.png`.

- **pinterest.com — flawless.** Hero collage photographs painting across multiple rounded-corner cards, typography exact, nav complete. One of the most image-dense properties on the web.
- **walmart.com — strong.** Full header/nav, complete category-icon rail painting (groceries/toys/tech/etc correct artwork); product carousel still skeleton at capture — consistent with documented healing latency on heavy SPAs.
- **target.com — bot-walled, environmental.** Target's perimeter serves a press-and-hold verification wall to the datacenter IP — the wall itself renders correctly (logo, challenge UI, reference id), which is itself evidence the page pipeline works. Not an engine defect; same class as other anti-bot interstitials.

Visual coverage now spans ~20 major properties post-fix with zero crash-era regressions observed anywhere in the sweep program.

## Symptom index

- symptom: retailer site shows press-and-hold/captcha wall → environmental bot-perimeter, not engine; verify the wall UI renders (it did) and move on.
