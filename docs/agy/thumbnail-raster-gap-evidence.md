# Thumbnail rasterization gap — evidence package for deep consult
Session: Linux lane, post-#229 (scroll re-raster) + post-#231 (saturation phase 1). Branch context: feather-engine tip.

## Symptom
On complex saturated pages (youtube.com/results), images that are scrolled into view NEVER paint — even though text/badges/metadata in the same regions now rasterize correctly after #229+#231. Blank white rectangles where <img> thumbnails should be. Sidebar icons paint; shorts shelf eventually paints (see below); regular video thumbnails don't.

## Eliminated causes (each experimentally)
1. NOT FEATHER_IMGMEM eviction: reproduces identically with FEATHER_IMGMEM=0 (no eviction possible). Eviction/reupload cycle eliminated.
2. NOT lazy-load starvation: devtools probe of visible blank-region images shows complete=true, naturalWidth=720, currentSrc set — fully loaded AND decoded.
3. NOT geometry/layout: getBoundingClientRect on the blank images: correct 500x281 rects at correct viewport positions, display:inline-block, object-fit:cover, visible.
4. NOT missing WR bytes/keys per se: scroll-wiggle (up 6 clicks, down 6) makes the SAME thumbnails paint fully — bytes were already in WebRender, the display-list inclusion or frame update was missing at first exposure.
5. NOT simple timing/IO: minimal repro (24 static imgs, loading=lazy variant, IO-triggered src-set variant, 3s-delayed-delivery variant) — ALL paint correctly when scrolled into view. Simple pages are fine even with genuinely-late images.
6. NOT initial-viewport problem: initial YouTube viewport paints thumbnails correctly (rich full-color). Only scroll-exposed images fail.

## Selective healing observation (critical)
After deep scroll + 40s idle: Shorts-shelf thumbnails HEALED (painted, full color) while regular ytd-video-renderer thumbnails in the same viewport stayed blank. After scroll-wiggle: video thumbnails appear too. So: invalidation eventually reaches some nodes but not others; re-scroll forces a rebuild that picks up everything.

## Mechanism analysis so far (static)
- Image completion in htmlimageelement.rs dirties with NodeDamage::Other only (lines ~501/1031/1349).
- NodeDamage::Other → restyle with no style change → LayoutDamage::Repaint at most.
- layout/traversal.rs box_damage_action(): Repaint-only damage → BoxDamageAction::None — NO box reconstruction, NO fragment invalidation.
- layout/replaced.rs ~537: Fragment::Image construction depends on image_info.image captured in ReplacedContent at BOX-TREE build time. If the image wasn't loaded when the box was built, image=None → no image fragment ever, until the box is reconstructed.
- TENSION: minimal repros show late-loading images DO paint — so either the box-capture theory is wrong in some path, or a different update path exists (pending_images in ImageResolver → ReflowResult → script). Unresolved contradiction — explain it.

## Questions for the consult
1. Complete mechanism trace: for an <img> that finishes decoding AFTER its box tree + display list were built, what is the exact chain of events that should get its pixels on screen in stock servo? Include: NodeDamage::Other → restyle damage computation → whether/where box reconstruction or fragment rebuild happens → display list rebuild → WR frame. Identify exactly where Repaint-only damage is insufficient and what upstream servo does about it (or whether upstream has the same bug).
2. Why do minimal repros paint late images correctly? What differs on YouTube — saturation (dropped/coalesced rendering updates?), custom-element nesting, intersection-observer-driven src assignment timing relative to reflows, or the Lever-C culled display-list interaction?
3. Given #229 (invalidation record retention) + #231 (coalescing) are in, what exactly still drops the image-invalidation on complex pages? Rank hypotheses with exact file:line refs.
4. Propose the minimal correct fix design — including whether image completion should use stronger damage (box reconstruction) or whether the fragment/display-list path should re-resolve images per-build.

Key files: components/script/dom/html/embedded_content/htmlimageelement.rs, components/layout/traversal.rs (box_damage_action, apply_damage), components/layout/replaced.rs (~360-570), components/layout/context.rs (ImageResolver), components/layout/layout_impl.rs (build_display_list, handle_reflow, pending_images handling ~1350), components/layout/display_list/ (image item emission), components/net/image_cache.rs (set_webrender_image_key ~148).
