# Increment 348: layout-safe accessibility URLs

## Finding

Accessibility URL serialization called `Node::owner_doc()` and `Document::base_url()` from layout. Those script-thread accessors assert in debug builds because layout accessibility serialization runs under layout thread state, causing the accessibility integration tests to panic before producing a tree.

## Change

`Document` and `HTMLBaseElement` now expose layout-safe frozen/base URL accessors using the existing layout borrowing rules. Root web-area URLs and hyperlink target resolution use those accessors while preserving `<base>` and about-base-URL semantics.

## Validation

- `cargo check -p servo --no-default-features --features harfrust` passes.
- `cargo test -p servo --test accessibility test_basic_accessibility_update --no-default-features --features harfrust` passes with `XDG_RUNTIME_DIR` and media/freetype library paths set; this test previously panicked in `Node::owner_doc()` before producing a tree.
