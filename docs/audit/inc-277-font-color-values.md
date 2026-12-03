# inc-277: font color command values

## Measured defect

For editable legacy font markup such as `<font color=blue>foo</font>`, `queryCommandValue("foreColor")` returned the raw attribute string `blue`, while computed style correctly returned `rgb(0, 0, 255)`. WPT expects the standardized CSS color serialization.

## Refuted approach

Canonicalizing `effective_command_value` itself fixed four query assertions in each deletion matrix, but caused broad restoration regressions: deletion and forwarddelete compare-innerHTML failures increased because internal restoration/provenance logic depends on the legacy font attribute values. Parsing canonical colors when forcing values and comparing equivalent values did not eliminate those regressions. That deeper internal canonicalization is therefore refuted as an incremental fix and needs a separately designed restoration-model change.

## Implemented approach

Keep internal effective values unchanged and canonicalize valid CSS colors at the public `queryCommandValue` boundary for `backColor`, `foreColor`, and `hiliteColor`. This is mechanism-level API serialization, not a test-specific workaround: internal editing behavior is untouched while the exposed value uses CSS color serialization. Value overrides are still returned according to the existing override rules.

Validation is in progress.


## Validation

Exact-commit release-build WPT matrix:

| Matrix | Before | After | Change |
| --- | ---: | ---: | --- |
| delete | 7742/7842 | 7746/7842 | 4 fixed, zero regressions |
| forwarddelete | 7400/7491 | 7404/7491 | 4 fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | exactly unchanged |

Eight exact passing metadata expectations were removed. The remaining query-value failures are boundary-position/restoration semantics (`foreColor` after), legacy font-size restoration, and font-name restoration; they are not addressed by this patch.
