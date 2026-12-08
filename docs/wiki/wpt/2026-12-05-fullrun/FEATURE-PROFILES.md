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

## Why the metadata root must be explicit

The standard WPT Servo browser launcher includes
`--enable-experimental-web-platform-features`, but the shell's
EXPERIMENTAL_PREFS list does not contain MathML Core, anchor positioning, or
service workers. The underlying Preferences defaults for all three are false.
Feather's separate shell explicitly enables service workers, but does not
enable MathML Core or anchor positioning in its initialization list. Sanitizer
and WebGL 2 are in both shells' enablement lists; WebRTC is explicitly disabled
in Feather. These are source-level settings, not a claim about an arbitrary
binary's actual configuration.

Servo's checked-in `tests/wpt/meta/{mathml,css/css-anchor-position,service-workers}/__dir__.ini`
files request their respective prefs to be true. The WPT executor can apply
these prefs through WebDriver after launch. Thus setting a startup flag to
false while using checked-in metadata does not necessarily produce a
feature-off experiment.

Maintain separate raw default-browser, metadata-free feature-pair, and
normal Servo metadata qualification results. A configuration-induced gain
is not a code fix. A passing parser or DOM probe does not establish complete
MathML rendering, anchor layout, or service-worker lifecycle/security.

## Generate commands for a local builder

From the Servo repository root, create a new results folder and a dedicated
empty metadata folder, and identify the manifest from the exact WPT checkout.
The generator now **requires** both metadata and manifest arguments. It
rejects nonempty metadata folders, missing paths and existing report filenames.
It prints commands only, does not start browsers, and does not modify metadata.

```powershell
New-Item -ItemType Directory -Path .\wpt-profile-results, .\wpt-empty-metadata
python docs/wiki/wpt/2026-12-05-fullrun/run_feature_profile.py mathml-all --binary .\target\release\servoshell.exe --output-dir .\wpt-profile-results --metadata-dir .\wpt-empty-metadata --manifest .\tests\wpt\tests\MANIFEST.json --shell powershell
```

Replace the example manifest and binary with the actual pinned, existing paths.
On Linux/macOS use the corresponding executable, mkdir and POSIX quoting.
Run the same generator with `--list-tests` first and verify the two selections
are identical and nonempty. Available profiles:

| Profile | Scope |
| --- | --- |
| anchor-syntax | Original two parser probes |
| mathml-dom | Original focused DOM probe |
| anchor-all | Complete CSS anchor-position directory |
| mathml-all | Complete MathML directory |
| service-workers-all | Complete service-worker directory |
| sanitizer-all | Complete sanitizer-api directory |

Full profiles do not restrict the runner to testharness: reftests and other
normally supported test types remain in scope. Keep identical runner/OS/binary
and clean profile settings. Confirm the actual effective preference through a
native feature probe, preserve the binary and manifest hashes, command lines,
raw reports and exact test/subtest identities. Do not modify the empty metadata
directory between generation and execution. Review the resulting runner's
resolved configuration and test lists; the generator cannot prove that the
native invocation applies the intended preference or runs the entire suite.

Compare same-subtest transitions, strict file outcomes, harness crashes,
timeouts and tests with missing or changed subtest identities. Do not silently
discard missing results or infer a full-score delta from a focused probe.
Use the existing exact-identity comparison helper for matched raw reports.
Repeat unstable cases and report configuration effects separately from
implementation gains.

## Evidence

Six Python unit tests pass, including all six command pairs, focused versus
full-suite selection, list-only mode, shell quoting, and rejection of metadata
or existing report conflicts. Python syntax checks pass. The tested and
uploaded blobs match. Native runner list probes and full feature-off/on
browser results are still pending; no new compatibility points claimed.
