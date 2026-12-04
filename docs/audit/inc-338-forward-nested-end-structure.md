# inc-338: forward deletion before nested end-block structure

## Measured defect

```text
<ol><li>foo</ol><p>[bar<ol><li><p>]baz</ol>
```

With either `defaultparagraphseparator` value, forward deletion produced `<ol><li>foo</li></ol><p>baz</p>`. WPT expects the emptied start paragraph to disappear while the untouched trailing nested structure remains: `<ol><li>foo</li></ol><ol><li><p>baz</p></li></ol>`.

Backward deletion intentionally expects the different merge result `<ol><li>foo</li></ol><p>baz</p>`, so this is a forward-selection-deletion behavior rather than a universal block-merge rule.

## Mechanism hypothesis

The selection removes all visible content from the start paragraph but ends before any visible content of the nested trailing paragraph. Pulling that trailing paragraph's contents into the emptied start paragraph destroys list structure that did not participate in the deletion. Forward deletion should instead remove the emptied start block chain and leave the trailing nested end block intact.

Controls that must remain unchanged:

- `<p>foo[</p><p>]bar</p>` still merges because the start paragraph retains `foo`.
- `<ol><li>foo</ol><p>[bar<ol><li>]baz</ol>` still merges because the trailing content is directly in the list item rather than inside a nested end block.
- backward deletion still uses the ordinary merge path.

## Fix

Use a forward-delete-specific trailing-structure mode for non-collapsed selections. When the selection ends before all visible content of an end block nested in a list item outside the start block, and deletion empties the start block down to its caret placeholder, remove that empty start-block chain and skip end-block merging.

## Validation

Exact release validation of the final implementation:

- forwarddelete: 7488→7490 passing assertions; exactly the two nested-list target assertions fixed; zero regressions
- delete: unchanged at 7841 passing assertions; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions

Targeted validation also confirmed that the bare-list-item merge control `<ol><li>foo</ol><p>[bar<ol><li>]baz</ol>` remains passing. After this change all measured compare-innerHTML assertions in the delete, forwarddelete, and insertText matrices pass; the only remaining assertion failures are the known generated-harness `styleWithCSS` state artifacts.
