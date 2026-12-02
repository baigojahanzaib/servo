# Increment 215 — embedded container roles

Native `<blockquote>` now serializes as AccessKit `Blockquote`, and the `<iframe>` element itself
serializes as `Iframe`. The iframe role identifies the embedding frame boundary in the parent tree;
nested document content remains separately grafted by the existing multi-pipeline accessibility
architecture. The iframe's `title` is also exposed as its accessible name per HTML-AAM rather than
only as generic tooltip metadata.
