# inc-290: forwarddelete inside empty flex/grid items

## Evidence

Post-inc-289 forwarddelete still fails four generated WPT cases:

```text
<div style=display:flex><span>{}<br></span></div><div>abc</div>
<div style=display:inline-flex><span>{}<br></span></div><div>abc</div>
<div style=display:grid><span>{}<br></span></div><div>abc</div>
<div style=display:inline-grid><span>{}<br></span></div><div>abc</div>
```

Generated WPT expects `<div>abc</div>`: the empty flex/grid structure is removed and the following block is not merged into it. Servo instead deletes across the boundary and produces, for example:

```text
<div style="display:flex"><span>abc</span></div>
```

Trailing forms already pass as no-ops:

```text
<div>abc</div><div style=display:flex><span>{}<br></span></div>
```

Chrome control measurement diverges from generated WPT: Chrome leaves both leading and trailing forms unchanged. As with prior editing increments, the implementation target here is the measured generated-WPT expectation, with the Chrome divergence recorded explicitly.

## Diagnosis

The caret is inside a blockified flex/grid item whose only child is a placeholder `<br>`. Forwarddelete step 4 first removes that invisible break, climbs out of the now-invisible item, scans forward into the following `<div>abc</div>`, and uses the ordinary cross-block selection deletion path. That path merges `abc` back into the empty item. For these generated cases, the empty item itself is the intended structural deletion target; the following block must remain a sibling block rather than becoming flex/grid item content.

The positional asymmetry matches inc-289: leading empty flex/grid structures may be removed, but trailing structures have preceding editable content and remain a forwarddelete no-op.

## Implementation note

The first implementation fixed block-level `flex` and `grid` manual cases but left empty `inline-flex` and `inline-grid` containers behind. Those containers are inline-level for `is_block_node`, even though their children are blockified items. Empty-chain cleanup therefore treats a flex/grid container as removable structure when the item removal has made it empty, regardless of whether the container itself is block-level or inline-level.

## Manual validation

Exact release-build probe results:

```text
F_LEAD_flex          <div>abc</div>
F_LEAD_inline-flex   <div>abc</div>
F_LEAD_grid          <div>abc</div>
F_LEAD_inline-grid   <div>abc</div>
F_TRAIL_*            unchanged, preserving the trailing empty flex/grid structure
B_LEAD_*             unchanged, preserving backward-delete no-op semantics
F_NESTED/B_NESTED    empty editing host, preserving inc-289 behavior
F_MIDP               <p>foo</p><p>baz</p>
F_PFOO               <p>foo</p>
```

## Final WPT validation

Full matrix comparison against the exact post-inc-289 baseline (`inc289bfull`):

```text
delete        7814/7842 -> 7814/7842, unchanged
forwarddelete 7459/7491 -> 7463/7491, 4 fixed assertions, 0 regressions
insertText    3008/3009 -> 3008/3009, unchanged
```

Pruned exact passing metadata: the four leading empty flex/grid item forwarddelete compare-innerHTML assertions. No delete or forwarddelete regressions were measured.
