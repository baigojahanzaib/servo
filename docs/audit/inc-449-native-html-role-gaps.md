# inc-449: native HTML role mapping gaps

## Evidence

A systematic comparison of the HTML-AAM native-element role table against
Servo's accessibility role map found four small concrete omissions:

- `dfn` maps to the ARIA `term` role;
- `address` maps to `group`;
- `hgroup` maps to `group`;
- `s` maps to `deletion`.

Chromium CDP evidence agrees: these elements expose `term`, `group`, `group`,
and `deletion` respectively. Servo previously exposed all four as generic
containers. The same comparison was used to avoid false positives: `sub` and
`sup` already expose the correct text semantics through AccessKit vertical
offset metadata rather than element roles, while newer AccessKit roles such as
`DescriptionList`, `FigureCaption`, and `Details` are intentional matches for
their native elements.

## Rebase outcome

The upstream merge in feather-engine #969 independently brought equivalent
native mappings for these four elements. The implementation half of the original
branch therefore became redundant during rebase; the retained changes are direct
regression coverage, this consolidated audit record, and removal of a duplicate
`blockquote` entry introduced by the merge conflict resolution.

## Validation

`cargo test -p servo --test accessibility test_accessibility_native_semantic_container_roles --release -- --nocapture`
passes on macOS against the post-upstream-merge implementation. The serialized
tree exposes `<dfn>` as `Term`, `<address>` and `<hgroup>` as `Group`, and `<s>`
as `ContentDeletion`.

## Limitations

Select/datalist internal roles (`listbox`, `option`, grouped options) require
separate analysis because Servo intentionally hides most user-agent widget
internals from the accessibility tree. Non-focusable `hr` separator semantics
also remain a design question because AccessKit currently has `Splitter` but no
distinct non-interactive `Separator` role.
