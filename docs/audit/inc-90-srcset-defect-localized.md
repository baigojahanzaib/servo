# Audit increment 90 — srcset defect localized: metadata never reaches the current request; layout sees no intrinsic dimensions

Windows lane, 2026-12-02. Dig over inc-89's bisected repro (idbtest/picbisect.html).

## Decisive empirical chain

1. **Selection works**: the T4 img's `currentSrc` correctly resolves to the width-descriptor candidate; `complete:true`; decode succeeds.
2. **But the box is zero-height**: `getBoundingClientRect` of the srcset img = 200×**0** while plain-img controls are 200×113/134 and paint. Height is `auto` — it derives from intrinsic dimensions, so zero height means layout sees NO intrinsic dimensions for the srcset-selected image.
3. **Smoking gun in the DOM API**: `naturalWidth/naturalHeight` of the srcset img report **300×150 — exactly the spec default object size**, which in servo's `density_corrected_natural_width_and_height` are the `unwrap_or` fallback values used when `current_request.metadata` is **None**. Plain-img controls report correct 550×368. Conclusion: for srcset/picture-selected images, metadata never lands in the current request even though the image itself decodes.

## Mechanism (static analysis, htmlimageelement.rs)

The normal (non-srcset) load path writes metadata into the **current** request (`handle_loaded_image`). The srcset path instead writes everything into the **pending** request (`process_image_response_for_environment_change`) and later promotes pending→current in `finish_reacting_to_environment_change`. Two loss windows in that design:

- the `Loaded` arm only stores metadata `if let Some(pending_request)` — silently dropping image+metadata when no pending request exists at that moment;
- a `MetadataLoaded` response arriving **after** the promotion writes into a freshly-created zombie pending request (`get_or_insert_default()`) that is never promoted — the metadata never reaches current.

Either way the current request ends up image-present but metadata-absent: the element reports default object size, intrinsic-ratio-derived heights collapse to zero, and responsive images render blank across the modern web (bbc mechanism confirmed in inc-89). The repair is narrow — make metadata promotion atomic/ordering-safe in the environment-change path (or mirror the normal path's current-request writes) — lane-scale.

## Symptom index

- symptom: `<img>` with srcset width descriptors reports naturalWidth/Height exactly 300×150 (spec defaults) despite successful decode → metadata-loss defect in the environment-change promotion path (this entry); the tell is the round fallback numbers, not wrong aspect math.
