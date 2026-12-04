# inc-335: whole-list deletion

## Measured defect

```text
{<ul><li>abc<span>def</span>ghi</li><li>jkl<span>opq</span>rst</li></ul>}
```

Deleting or forward-deleting the whole list left a bare `<br>` in the editing host. WPT expects the innermost list structure to survive as the final empty block: `<ul><li><br></li></ul>`.

## Mechanism hypothesis

The generic contained-node deletion removes the selected `ul` itself before block merging can preserve any structure. The editing tests explicitly describe this case as selecting all list-item children when list items have multiple nodes: the list shell is the final block container and must not be treated as ordinary deletable contents when it is the sole content of the editing host.

## Fix

When a deletion selection exactly covers the sole `ol`/`ul` child of its editing host, delete the list-item contents and following items while preserving the first item and giving it a placeholder `<br>`. The hook is limited to wrapper-stripping deletion calls so `insertText`'s wrapper-preserving deletion path is unchanged.

## Validation

Exact release validation at the final commit:

- delete: 7837→7838 passing assertions; exactly the target fixed; zero regressions
- forwarddelete: 7484→7485 passing assertions; exactly the target fixed; zero regressions
- insertText: unchanged at 3008 passing assertions; zero regressions
