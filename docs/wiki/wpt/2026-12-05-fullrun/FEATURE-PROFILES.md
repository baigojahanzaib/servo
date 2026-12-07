# Focused feature profiles: anchor syntax and MathML DOM

The [full sharded run](FINAL.md) omitted Servo expectation metadata and used
one pinned build, so it also omitted explicit per-directory feature preferences.
Do not replace its reported result with results from a different profile.

## Anchor syntax

The compact baseline reports zero passes out of 4,305 in
`anchor-size-parse-valid.html` and zero out of 2,359 in
`anchor-parse-valid.html`. The Servo metadata for this directory requests
`layout_css_anchor_positioning_enabled: true`, while Servo defaults it off.

An isolated build of the vendored Stylo parser generated input directly from
both checked-in WPT test bodies and checked CSS declaration parsing, allowed
serialization, and round-tripping. It rejected all 6,664 cases with the
preference off and passed all 6,664 on. This is parser evidence, not a native
WPT result or proof of used values and layout. Run a matched, focused
feature-off and feature-on browser check before treating these as WPT gains.
Writing modes, scopes, fallback placement, resizing and scrolling are separate
layout checks.

## MathML and other pref-gated results

MathML's DOM suite has a similar feature preference in the Servo metadata:
`mathml_core_enabled: true`, also default-off in servoshell. Its event handlers
already exist in source. Do not call them absent based on a feature-off result.
Run the pair before ranking remaining DOM gaps. Service workers also have a
per-directory preference; their result needs a separate configuration audit,
not a production preference flip.

## Generate commands for a local builder

From the Servo repository root, create the output directory and generate a pair
using the same binary, OS and WPT revision for both:

```sh
mkdir -p ./wpt-profile-results
python3 docs/wiki/wpt/2026-12-05-fullrun/run_feature_profile.py anchor-syntax \
  --binary ./target/release/servoshell --output-dir ./wpt-profile-results
```

The helper only prints commands. Substitute `mathml-dom` for that focused pair.
The commands use per-process preferences and do not change defaults or checked-in
expectations. Compare exact file and subtest IDs, preserve harness failures, and
keep feature-on results distinct from the original full run.
