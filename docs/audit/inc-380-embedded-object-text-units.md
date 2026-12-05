# Increment 380: embedded-object text units in editable selections

## Problem

Contenteditable selection endpoints adjacent to atomic replaced content had no faithful accessibility representation. Layout inserts U+FFFC object replacement characters into inline formatting text for atomic inline boxes, but those characters are not owned by DOM text nodes and therefore were absent from accessibility text positions. A caret or selection boundary before or after an image, canvas, video, or similar object collapsed onto neighboring text or disappeared entirely.

## Mechanism

This fork now has an explicit AccessKit `EmbeddedObjectTextUnit` marker. It is intentionally separate from `value`: images, canvas elements, media, meter/progress controls, and plugin objects keep their semantic role, accessible name, and control value while also participating as one object replacement character in an editable text sequence.

The pieces are:

- layout marks editable atomic replaced elements with `EmbeddedObjectTextUnit`, one-character segmentation for U+FFFC, inline direction, and one-character geometry derived from the object's rendered border box;
- the atomic-element classification mirrors script's editing-deletion classification and additionally includes `<img>`, which the editing algorithms handle atomically alongside that classification;
- vendored `accesskit_consumer` treats marked non-text nodes as text-positionable leaves and synthesizes U+FFFC for range text and global text indices, without changing their semantic role or value;
- forward DOM selection serialization maps the boundary before such an object to character index 0 and the boundary after it to character index 1;
- a child-index boundary after an atomic object keeps end-of-object affinity even when the following sibling is text. The two positions are visually adjacent, but the object replacement character is the faithful representation of that boundary;
- reverse `SetTextSelection` translation maps object index 0/1 back to the parent child boundary before/after the object.

## Validation

Linux validation, not native macOS VoiceOver validation:

- `cargo check -p accesskit_consumer` passes;
- all 220 `accesskit_consumer` unit tests pass, including a mixed text/canvas/text range test whose text is `a\u{fffc}b`;
- `cargo check -p servo --no-default-features --features harfrust` passes;
- `test_accessibility_contenteditable_embedded_object_selection_endpoints` passes for caret positions before and after a canvas;
- `test_accessibility_contenteditable_embedded_object_set_text_selection_action` passes for reverse positions before and after a canvas, including 10/10 isolated repetitions;
- the reverse line-break and embedded-object action tests now wait for the asynchronous layout/script action round trip, removing a pre-existing race that made the line-break test fail intermittently;
- the full isolated accessibility suite passes 164/164;
- the vendored macOS adapter typechecks for `x86_64-apple-darwin` against the extended forked AccessKit consumer.

## Boundaries and remaining limitations

- This covers atomic replaced editing elements: images, iframes, embeds, canvas, meter, progress, video, audio with controls, and data-bearing objects. It does not yet model every non-textual inline object or form control as an embedded object character.
- Rendered object geometry is represented as one unit spanning the object's border box in its inline direction. Complex fragmentation, transforms, and vertical writing-mode details remain approximate.
- Selections crossing outside the editing host were a remaining limitation at this increment; increment 381 adds host-local clamping.
- This is an accessibility text-position representation, not visual caret painting or editing deletion behavior itself.
