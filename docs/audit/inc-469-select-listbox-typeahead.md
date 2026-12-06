# Increment 469: select listbox typeahead

Status: implemented and locally validated; prepared for review.

## Mechanism

Persistent select listboxes handle printable non-whitespace character keys as incremental typeahead.
Characters typed within one second accumulate into a case-insensitive prefix search against the
normalized labels of enabled options. Search starts at the current selection when refining a prefix,
so typing additional letters can keep or narrow the current match, and wraps through the option list.

Repeating the same single character resets the search to that character and starts after the current
selection. This gives the familiar cycling behavior through options that share the same initial
letter. Navigation keys clear the typeahead buffer, so a subsequent character starts a new search.
Successful typeahead uses the same activation path as arrows, pointer rows and page keys, including
selection notifications and scroll-into-view.

Whitespace keys are intentionally not typeahead input yet because Space has separate future
multiple-selection semantics. Ctrl, Meta and Alt modified character input is ignored; Shift is
permitted because uppercase letters are meaningful typeahead input but matching is case-insensitive.

## Test

`test_select_listbox_typeahead_navigation` verifies initial-letter selection, repeated-letter cycling
between two matching options, prefix refinement that keeps the current matching option, and starting
a fresh `b` search after navigation clears the buffer.

## Deferred

- multiple-selection keyboard semantics (Shift/Ctrl/Space and focus-vs-selection state);
- whitespace/typeahead interaction once Space selection semantics are defined;
- optgroup/separator rows;
- active descendant/focused-option exposure, if required by platform accessibility clients.
