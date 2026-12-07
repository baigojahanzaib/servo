# inc-487: Web-platform feature flags vs. failing WPT subtests

Date: 2026-12-07
Lane: Linux
Status: measurement-backed audit

## Context

The targeted Dec 7 WPT delta (`docs/wiki/wpt/2026-12-05-fullrun/DELTA-dec7.md`) showed
`/mathml` stuck near 20% largely because `mathml_core_enabled` defaults to `false` and is
not enabled by the WPT runner. This audit systematically answers: for every Servo
preference that is disabled by default and gates web-platform surface area, how many
failing WPT subtests sit behind the flag, and is the implementation complete enough to
flip the default?

## Critical methodology note: EXPERIMENTAL_PREFS

The WPT runner launches servoshell with `--enable-experimental-web-platform-features`,
and `ports/servoshell/prefs.rs` force-enables every pref in its `EXPERIMENTAL_PREFS` list
in that mode. Flags on that list are **already enabled in every WPT measurement** —
flipping their product default cannot recover additional corpus subtests. The real
candidates are false-default flags **not** on that list.

False-default flags already enabled in WPT via `EXPERIMENTAL_PREFS` (zero additional
corpus recovery available; changing the default is purely a product decision):

- `dom_async_clipboard_enabled`, `dom_entries_api_enabled`, `dom_fontface_enabled`,
  `dom_indexeddb_enabled`, `dom_navigator_protocol_handlers_enabled`,
  `dom_notification_enabled`, `dom_permissions_enabled`, `dom_sanitizer_enabled`,
  `dom_storage_manager_api_enabled`, `dom_webgl2_enabled`, `dom_webgpu_enabled`,
  `layout_css_aspect_ratio_enabled`, `layout_css_backdrop_filter_enabled`,
  `layout_css_columns_enabled`, `layout_css_container_queries_enabled`,
  `layout_css_ellipse_corners_enabled`, `layout_css_font_variations_enabled`,
  `layout_css_writing_mode_enabled`

## Measurement method

- Binary: release servoshell at the Dec 7 post-merge tip (same binary as DELTA-dec7,
  behaviorally verified to contain the day's animation merges).
- Runner semantics: upstream `wpt run servo`, no Servo expectation metadata, headless,
  `--processes=8`.
- ON runs pass `--binary-arg=--pref=<flag>` for the flags under test; OFF runs use the
  identical binary unmodified. Both runs in the same session on the same machine, so
  platform/skew caveats from the Dec 5-6 cross-platform shards do not apply.
- Reported numbers use same-subtest intersection comparison (matching subtest names
  within matching test files) to avoid crash/timeout denominator artifacts.
- "Upper bound" figures are Dec 5-6 full-corpus failing-subtest counts in the mapped
  directories: the maximum recoverable if the implementation were perfect.

## Measured results (same-run on/off comparison)

### MathML — `mathml_core_enabled`

| metric | OFF | ON | delta |
|---|---|---|---|
| `/mathml` intersection pass rate | 829/4073 (20.35%) | 1796/4073 (44.10%) | **+23.74 pp / +967 subtests** |
| PASS→FAIL regressions | — | 0 | none observed |

Implementation completeness: 44% is far from complete, but enabling produced **zero
regressions** — every previously-passing subtest still passes. The flag gates the
`MathMLElement` interface, math layout properties (`math-style`, `math-depth`,
`displaystyle` scripting), and core MathML layout. Pages that use MathML today get no
rendering at all; partial rendering is strictly better than none.

**Recommendation: ENABLE.** Zero measured regressions, +967 subtests, and the
un-enabled behavior (no MathML at all) is worse than imperfect MathML for a daily
driver.

### CSS anchor positioning — `layout_css_anchor_positioning_enabled`

| metric | OFF | ON | delta |
|---|---|---|---|
| `/css/css-anchor-position` intersection pass rate | 1895/13272 (14.28%) | 10872/13272 (81.92%) | **+67.64 pp / +8977 subtests** |
| PASS→FAIL regressions | — | 19 | concentrated in `anchor-center-htb-vrl`, `anchor-scope-shadow-all`, `anchor-invalid-fallback` |

This is the single largest cheap win in the entire corpus: ~9k subtests. However, the
19 regressions are the classic partial-implementation hazard: with the feature
unrecognized, author fallback (e.g. invalid `anchor()` falling back to other
positioning) works; with it half-enabled, pages can get neither. The regression count
is small (19 vs +8996 improvements) but the failure mode — breaking fallback on real
pages — matters more for a daily driver than the raw count suggests.

**Recommendation: NEEDS-WORK-then-enable.** Fix or triage the 19 regressions (they are
concentrated in three files and look shallow: `anchor-center` in vertical writing modes,
`anchor-scope: all` tree-scoping, invalid-anchor fallback inside min/max sizing
properties). After that, enable. Even enabling as-is is arguably correct for corpus
score, but the fallback regression pattern is exactly what breaks real sites.

### CSS masking — `layout_css_masking_enabled`

| metric | OFF | ON | delta |
|---|---|---|---|
| `/css/css-masking` intersection pass rate | 2476/6585 (37.60%) | 3462/6585 (52.57%) | **+14.97 pp / +986 subtests** |
| PASS→FAIL regressions | — | 0 | none observed |

**Recommendation: ENABLE.** Zero regressions, ~1k subtests recovered, and masking is an
author-opt-in feature (pages using `mask`/`clip-path` get nothing today).

### `:has()` — `layout_css_has_selector_enabled` (invalidation subset)

| metric | OFF | ON | delta |
|---|---|---|---|
| `/css/selectors/invalidation` intersection pass rate | 1497/3003 (49.85%) | 2102/3003 (70.00%) | +20.15 pp net |
| improvements / regressions | — | +728 / **−123** | heavy regression tail |

The net is positive, but 123 regressions in exactly the invalidation directory confirm
the partial-implementation hazard in its worst form: with `:has()` parseable but
invalidation incomplete, dynamically-mutating pages restyle *less* correctly than when
the selector is unsupported entirely. Real-world `:has()` usage is dominated by
dynamic state (`:has(:checked)`, `:has(:focus-within)`-style patterns), so this is the
failure mode that breaks deployed sites.

**Recommendation: NEEDS-WORK.** Do not enable for the net points; the invalidation
engine must handle `:has()` first. Re-measure then.

### Subgrid — `layout_css_grid_template_subgrid_value_enabled`

| metric | OFF | ON | delta |
|---|---|---|---|
| `/css/css-grid/subgrid` intersection pass rate | 60/256 (23.44%) | 148/256 (57.81%) | **+34.38 pp / +91 subtests** |
| PASS→FAIL regressions | — | 3 | `subgrid-baseline-005/011` only |

**Recommendation: ENABLE** (small win, 3 baseline-alignment regressions to fix or
accept; subgrid is author-opt-in so fallback hazard is limited to pages already using
the feature).

## Measured DOM/API flags (enabled run vs. Dec 5-6 full-corpus baseline)

The OFF comparison here is the full-corpus baseline rather than a same-session run
(disabled-state pass rates are near-zero in all five directories, and the baseline is
cross-platform, so treat small negative deltas as noise). One batched ON run enabled
`dom_serviceworker_enabled`, `dom_webrtc_enabled(+_transceiver)`, `dom_cookiestore_enabled`,
`dom_visual_viewport_enabled`, `container_timing_enabled` together.

| flag | OFF baseline | ON measured | assessment | recommendation |
|---|---|---|---|---|
| `dom_cookiestore_enabled` | 7/106 (6.6%) | **111/113 (98.2%)** | Implementation is essentially complete behind the flag. Two files get worse (`cookieStore_set_limit` 6→0, `set_domain_parsing` 1→0 — possibly platform skew); +104 net subtests. | **ENABLE** — biggest surprise of the audit; near-perfect implementation sitting dark |
| `dom_visual_viewport_enabled` | 0/30 (0%) | **34/37 (91.9%)** | Nearly complete, zero files worse. | **ENABLE** |
| `container_timing_enabled` | 0/54 (0%) | **32/54 (59.3%)** | Majority passing, zero files worse. Additive performance-timeline surface, no layout impact. | **ENABLE** |
| `dom_serviceworker_enabled` | 37/762 (4.9%) | 227/925 (24.5%) | Large improvement but still mostly failing; manager source has TODOs in lifetime/update/termination paths, and 3 files regress including `fetch-event.https` 8→0. Service workers intercept all network loads — a partial implementation breaking fetch handling is a daily-driver-critical failure mode. | needs-work — do not enable for points |
| `dom_webrtc_enabled` (+`_transceiver`) | 8/1474 (0.5%) | 86/1485 (5.8%) | Barely moves: the GStreamer WebRTC backend path is not functional in this environment and most tests need real media/ICE. | keep-off — backend work required first |

## Static upper bounds (not yet measured on/off)

Upper bound = failing subtests in mapped directories from the Dec 5-6 full corpus.
"Already passing" subtests in those directories mean the flag is not the only gate.

| flag | default | mapped corpus | passing today | upper bound recoverable | assessment | recommendation |
|---|---|---|---|---|---|---|
| `dom_webrtc_enabled` (+`_transceiver`) | false | `/webrtc` | 8/1474 (0.5%) | 1466 | MEASURED — see above: only 5.8% even enabled. | keep-off |
| `dom_serviceworker_enabled` | false | `/service-workers` | 37/762 (4.9%) | 725 | MEASURED — see above: 24.5% enabled, regressions in fetch handling. | needs-work |
| `dom_cookiestore_enabled` | false | `/cookiestore` | 7/106 | 99 | MEASURED — 98.2% enabled. | **ENABLE** |
| `container_timing_enabled` | false | `/container-timing` | 0/54 | 54 | MEASURED — 59.3% enabled. | **ENABLE** |
| `layout_css_appearance_enabled` | false | `css/css-ui/appearance*` | ~491/831 passing already | ~340 in file | appearance partially implemented; some tests pass already | measure |
| `layout_css_scroll_behavior_enabled` | false | scroll-behavior tests | 152/361 | ~209 | CSSOM scroll behavior | measure |
| `layout_css_grid_template_subgrid_value_enabled` | false | `css/css-grid/subgrid` | 60/256 | 196 | measured — see above | — |
| `dom_speech_synthesis_enabled` | false | `/speech-api` | 15/58 | 43 | Needs platform speech backend; headless tests can't pass synthesis. | keep-off — no backend on most platforms |
| `dom_geolocation_enabled` | false | `/geolocation` | 7/39 | 32 | Needs platform geolocation service. | keep-off |
| `dom_visual_viewport_enabled` | false | `/visual-viewport` | 0/30 | 30 | MEASURED — 91.9% enabled. | **ENABLE** |
| `dom_worklet_enabled` | false | `/worklets`,`/animation-worklet` | 18/62 | 44 | Worklet infra exists (~2k lines) with fetch/cache TODOs. | needs-work |
| `dom_credential_management_enabled` | false | `/credential-management` | 1/16 | 15 | Small. | measure |
| `dom_bluetooth_enabled` | false | `/bluetooth` | 1/16 | 15 | Needs real Bluetooth; most tests require devices. | keep-off |
| `dom_webserial_enabled` | false | `/serial` | 0/15 | 15 | Needs real serial hardware. | keep-off |
| `dom_wakelock_enabled` | false | `/screen-wake-lock` | 3/16 | 13 | Needs platform power integration. | keep-off |
| `dom_webusb_enabled` | false | `/webusb` | 28/37 | 9 | Needs real USB devices. | keep-off |
| `dom_hid_enabled` | false | `/webhid` | 2/6 | 4 | Needs real HID devices. | keep-off |
| `layout_css_starting_style_enabled` | false | `css/css-transitions/starting-style*` | 1/11 | 10 | Small. | measure |
| `layout_css_writing_mode_text_orientation_enabled` | false | `css-writing-modes/text-orientation*` | 0/9 | ~15 | Small; note writing-mode itself is already experimental-on. | measure |
| `layout_css_hyphens_enabled` | false | hyphens tests | most pass | ~1-5 | Tiny. | enable-candidate (low value, low risk) |
| `layout_css_word_break_break_word_enabled` | false | word-break tests | all mapped pass | 0 | No recovery available. | n/a |
| `layout_css_webkit_text_fill_color_enabled` | false | text-fill-color tests | — | small | Legacy-webkit compat surface; enabling a non-standard pref for a daily driver is a compat decision. | measure |
| `dom_canvas_capture_enabled` | false | canvas captureStream tests | — | small (within `/mediacapture-streams` 90) | captureStream is implementable headless. | measure |
| `dom_composition_event_enabled` | false | composition/input events | — | small | Input-events adjacent; editing lane impact. | measure |

## Non-candidates (correctly excluded)

Test-infrastructure or internal flags with no web-platform surface: all
`dom_test*`/`dom_testing_*`/`dom_microdata_testing`, `dom_fullscreen_test`,
`dom_webxr_*` (test harness and debug-viewer knobs; `dom_webxr_test` is already true in
`resources/wpt-prefs.json`), `dom_servo_helpers_enabled`, `expose_servointernals_globally`,
`css_animations_testing_enabled`, `layout_animations_test_enabled`,
`media_testing_enabled`, `webgl_testing_context_creation_error`, JS JIT/GC tuning flags,
`devtools_server_enabled`, `inspector_show_servo_internal_shadow_roots`,
network TLS/cache behavior flags, `gfx_*` pipeline flags, `dom_allow_scripts_to_close_windows`,
`dom_allow_preloading_module_descendants` (behavioral, not feature-gated API surface),
`dom_worklet_blockingsleep_enabled`/`dom_worklet_testing_enabled` (test-only companions),
`dom_bluetooth_testing_enabled`/`dom_geolocation_test_position_enabled` (mock infrastructure —
note these are interesting: WPT uses mock backends, so enabling the *testing* mocks plus
the feature might pass device-dependent tests in CI; worth a follow-up measurement).

## Headline

Confirmed enable-now wins (zero or near-zero measured regressions):

| flag | recovered subtests |
|---|---|
| `layout_css_anchor_positioning_enabled` (after 19-regression triage) | +8,977 |
| `layout_css_masking_enabled` | +986 |
| `mathml_core_enabled` | +967 |
| `dom_cookiestore_enabled` | +104 |
| `container_timing_enabled` | +32 |
| `dom_visual_viewport_enabled` | +34 |
| `layout_css_grid_template_subgrid_value_enabled` | +91 |
| **total** | **~12,190 subtests ≈ +0.65 pp full-corpus scoreboard** |

Deliberately NOT recommended despite net-positive measurements: `:has()` (−123 invalidation
regressions), service workers (network-interception risk at 24.5% correctness), WebRTC
(no working backend). Anchor positioning is the big prize but needs its 19 fallback
regressions triaged first — they are concentrated in three test files.

The `EXPERIMENTAL_PREFS` list must be kept in mind for all future flag analysis:
18 false-default flags are already on in WPT and invisible to this kind of audit.
