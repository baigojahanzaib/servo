# Increment 397: ordered mixed generated-content accessibility objects

Chromium does not collapse CSS generated content containing both text and images into one
accessibility object. CDP inspection of `content: "pre " url(...) " post"` shows sibling objects in
render order: `StaticText "pre "`, an `image` object, then `StaticText " post"`. Adjacent string
items with no intervening image remain one text object. This ordering matters because assistive
technology otherwise announces all text before or after the image rather than at its visual position.

Servo now exposes the same ordered structure for generated content without alternative text. The
accessibility tree builder walks the generated fragment tree in order, coalesces adjacent generated
text, starts a new virtual text node at each generated image fragment, and exposes generated images
as `Role::Image` nodes. Virtual node identity is retained by position within each pseudo-element so
dynamic content mutations reuse stable nodes where possible and remove shrunken tails.

The existing single-node behavior is retained for the common cases: text-only generated content
keeps exact concatenated character geometry, image-only generated content remains one image object
even while the image is loading, and alternative text after `/` still replaces the entire visual
sequence with one text or image object as required by CSS Content.

Validation on Linux: `cargo check -p servo --no-default-features --features harfrust` passes, and
focused accessibility tests pass individually for static generated text, dynamic text replacement,
multi-item text geometry, alternative text, empty alternative text, image alternative text, unnamed
image objects, and mixed text/image sequencing. The new mixed test also verifies that replacing a
three-node mixed sequence with a single text node removes stale image and text nodes.

Remaining limitations: generated image fragments do not exist in Servo until image data is available,
so a pending mixed image cannot yet split surrounding text during the initial loading frame. Split
text parts in mixed sequences do not expose per-character geometry yet; the existing concatenated
geometry mechanism applies only to one generated text node spanning the whole pseudo-element. Quote
nesting, `attr()`, and full CSS counters remain separate unsupported generated-content mechanisms.
