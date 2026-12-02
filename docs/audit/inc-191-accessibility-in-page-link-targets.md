# Increment 191 — in-page link targets

Fragment-only links such as `<a href="#target">` now resolve their target element into AccessKit
`InPageLinkTarget` metadata. Resolution uses the same post-tree DOM-id relationship pass as ARIA
IDREF relationships, so changing the fragment updates or clears the relationship dynamically.

Only explicitly in-page fragment URLs (`#id`) are serialized. Full-URL fragments are conservatively
omitted because determining same-document identity requires document-url comparison not currently
available to layout accessibility serialization.

Verification: `test_accessibility_in_page_link_target` passes in release.
