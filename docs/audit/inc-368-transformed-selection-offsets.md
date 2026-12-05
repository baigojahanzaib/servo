# Increment 368 — transformed-text selection offsets

## Problem

Contenteditable accessibility selections previously carried raw UTF-32 offsets in DOM text.
The exposed accessibility text is layout text after whitespace collapsing and CSS text
transforms, so those offsets did not consistently address the same characters. For example,
DOM text `one  two` renders as `one two`; the caret before `t` is DOM offset 5 but rendered
offset 4. Reverse `SetTextSelection` actions had the inverse problem: positions expressed in
rendered text were installed directly as DOM offsets.

## Mechanism

Layout already maintains exact bidirectional mappings between original DOM text offsets and
transformed inline-formatting-context offsets in `SharedTextRunData`. The fork now exposes
relative per-text-node mapping through `GenericLayoutDataTrait`:

- DOM-to-transformed mapping is applied when script resolves document selection endpoints for
  accessibility. AccessKit character indices therefore address the same rendered text exposed
  on `TextRun` nodes.
- Transformed-to-DOM mapping is applied when script installs a reverse `SetTextSelection`
  action. Rendered accessibility positions therefore become correct DOM selection boundaries.

For expansion transforms such as `ß` uppercasing to `SS`, reverse positions inside an expanded
character resolve to the end of the original character because layout's offset map treats the
expansion as one atomic range. This is the correct boundary-preserving inverse available from
layout's mapping model.

## Validation boundary

Linux engine tests validate:

- forward collapse through collapsed whitespace (`one  two` DOM caret offset 5 becomes rendered
  caret index 4);
- reverse collapse through collapsed whitespace (rendered index 4 becomes DOM offset 5);
- forward expansion through `text-transform: uppercase` (`aßb` DOM caret offset 2 becomes
  rendered `ASSB` caret index 3);
- reverse expansion through `text-transform: uppercase` (rendered index 3 becomes DOM offset 2).

This validates engine serialization and action translation only. It is not native macOS
VoiceOver validation.

## Remaining limitations

- Text split across unusual first-letter or multiple box-tree text runs may still be limited by
  the layout data's primary text box association.
- Positions in text that layout removes entirely still require separate caret-placeholder or
  boundary mechanisms.
- Replaced content and selections crossing outside editing hosts remain unsupported.
