# inc-271: merge adjacent lists after deleting separating content

## Status

Implementation in progress on `devin/inc-271-adjacent-list-merge`, temporarily based on the inc-270 branch until that list-item deletion fix merges.

## Measured defect

WPT expects deleting a break between two adjacent lists of the same type to merge the lists:

```text
<ol><li>foo</ol>{}<br><ol><li>bar</ol>
=> <ol><li>foo</li><li>bar</li></ol>
```

Servo can delete the separating break after inc-269, but leaves two adjacent `<ol>` elements. Mixed `<ol>`/`<ul>` cases must remain separate.

## Diagnosis

`delete_the_selection` has spec steps 36-37 marked TODO. After block merging, the spec repeatedly finds an inclusive ancestor list whose next sibling is the same type of list in the same editing host, moves all of the sibling list's children into the ancestor list, and removes the empty sibling.

## Fix under test

Implement the adjacent-list merge loop for ordered and unordered lists, preserving ranges while moving children.
