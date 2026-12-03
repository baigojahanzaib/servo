# inc-289: collapsed deletion inside empty current blocks

## Evidence

Post-inc-288 matrices still fail the nested empty-current-block cases in both directions:

```text
<div><div>{}<br></div></div>
got  <div><div><br></div></div>
want "" or <br>
```

Nested editing-host forms have the same mechanism:

```text
<div><div contenteditable=false><div contenteditable><div>{}<br></div></div></div></div>
```

The innermost editable content is an empty block containing only a line-break placeholder; the generated expectations remove that block while allowing the editing host to remain either empty or with one `<br>`.

Related empty flex/grid item cases are still open:

```text
<div style=display:flex><span>{}<br></span></div><div>abc</div>
```

Generated WPT expects the empty flex/grid structure to disappear. Chrome does not do so in control probes, so those cases need separate measurement after the ordinary empty-current-block mechanism.

## Diagnosis

Backward and forward scans correctly stop at the editing-host boundary after inc-287. In the nested-empty case there is no editable deletion target outside the caret's empty block, so the scan reaches that boundary and returns as a no-op. The empty block containing the caret is itself the only plausible deletion target.

This must not run when the scan does find editable content: for example generated forwarddelete tests expect `<p>{}<br></p>foo` to pull `foo` into the paragraph rather than delete the paragraph.

## Mechanism

After a scan reaches the editing-host boundary without a target, deletion checks the post-normalization caret block. If it is a non-host block whose only child is a `<br>`, that block is removed. Editable block ancestors that become empty are removed as well, stopping before the editing host. The cleanup is structural rather than layout-dependent because the placeholder `<br>` is precisely what made the otherwise empty block nonzero-height.

First manual validation showed forwarddelete fixed the ordinary nested and nested-host cases, while backward delete did not. Backward step 4 climbs out of invisible empty blocks before the scan, so the post-step-4 `node` had already become the editing host. The implementation must capture the original caret block before step 4 and use that candidate for empty-current cleanup. Middle empty `<p>` controls were already removed correctly by the existing merge path, and `<p>{}<br></p>foo` still merged forward as required.

Backward deletion treats the empty caret block itself as the deletion target before the ordinary scan. Unlike forward deletion, there is no generated backward case where an empty current paragraph is expected to absorb following content; backward deletion at the start of an empty block otherwise either no-ops or deletes preceding content, neither of which matches the nested-empty expectations. Forward deletion remains scan-gated so `<p>{}<br></p>foo` still merges following text into the paragraph.

The backward no-op was earlier than the delete implementation: `delete` enablement disables collapsed backward deletion when every index along the caret-to-host chain is zero. The empty-current block has no preceding character, so the command was never executed. Enablement now treats a collapsed caret in an empty current block as enabled; the block itself is the deletion target.

Manual flex validation exposed the directional asymmetry in generated WPT: backward deletion in `<div style=display:flex><span>{}<br></span></div><div>abc</div>` must be a no-op, while forward deletion removes the empty flex structure. The backward early cleanup is therefore restricted to empty caret blocks with no following content inside the editing host. Forward cleanup remains scan-gated and may remove those structures when no merge target is valid.

The scan-boundary backward cleanup was redundant once the pre-scan path was introduced, and it bypassed the following-content guard. It was removed: backward empty-current cleanup happens only through the guarded pre-scan path.

The first full matrix showed positional regressions. Backward deletion may remove the empty caret block only when it is the sole editable content inside the host: any preceding content means ordinary backward deletion/outdent semantics win, and generated flex cases show that following content makes backward deletion a no-op. Forward cleanup must be suppressed when preceding editable content exists; generated trailing flex cases expect a no-op even though leading flex cases expect cleanup. This positional split preserves ordinary empty-paragraph merging behavior.

The first positional implementation used `preceding_nodes`, but that iterator can yield ancestors when there is no previous sibling. Nested sole chains therefore falsely appeared to have preceding content and the target fixes disappeared. The final guard walks inclusive ancestors up to the editing host and checks only previous/next siblings along that chain, excluding ancestors themselves as content.

## Final validation

Exact release-build manual probes:

```text
B_NESTED "" 
F_NESTED ""
B_HOSTED <div><div contenteditable="false"><div contenteditable=""></div></div></div>
F_HOSTED <div><div contenteditable="false"><div contenteditable=""></div></div></div>
B_FLEX <div style="display:flex"><span><br></span></div><div>abc</div>
F_FLEX <div style="display:flex"><span>abc</span></div>
B_MIDP <p>foo</p><p>baz</p>
F_MIDP <p>foo</p><p>baz</p>
F_PFOO <p>foo</p>
```

The forward flex item merge remains a separate unresolved failure cluster.

Full WPT matrix comparison against the post-inc-288 baseline (`inc288bfull`):

```text
delete        7806/7842 -> 7814/7842, 8 fixed assertions, 0 regressions
forwarddelete 7457/7491 -> 7459/7491, 2 fixed assertions, 0 regressions
insertText    3008/3009 -> 3008/3009, unchanged
```

Pruned exact passing metadata: eight delete assertions and two forwarddelete assertions. Four of the delete fixed assertions are flex/grid `execCommand` return-value assertions; their compare-innerHTML failures remain part of the separate empty flex/grid item cluster. The nested empty-current-block compare-innerHTML targets are fixed in both directions.
