# inc-283: forwarddelete break merging

## Measured defect

Forward deletion of an isolated `<br>` currently lets `delete_the_selection` perform block merging even though the break itself is the selected deletion target. This corrupts the following block instead of merely removing the break.

Manual reproductions on the post-inc-282 build:

- `<ol><li>foo</li></ol><br><ol><li>bar</li></ol>` → `<ol><li>foo</li></ol>bar`
- `<div>foo</div><br><div>bar</div>` → `<div>foo</div>bar`
- `<p>foo</p><br><p>bar</p>` → `<p>foo</p>bar`

WPT expects the list wrappers to survive in cases such as `<ol><li>foo</ol>{}<br><ol><li>bar</ol>`.

## Experiment under validation

Pass `SelectionDeletionBlockMerging::Skip` for the atomic br/hr deletion paths in forwarddelete steps 7 and 13. The key open question is whether any generated tests rely on block merging after deleting such a break; full delete/forwarddelete/insertText matrices are required because these paths are shared by non-list cases.


## First result

Refuted: skipping block merging in the atomic break paths did not change the manual OL/div/p reproductions. The unwrapping happens earlier in selection deletion, before the block-merging phase.


## Second hypothesis under validation

Chrome removes only the isolated break in the OL/div/p reproductions and preserves the following block wrappers. The Servo scan instead treats the break as an invisible node, removes it, and continues into the following block; `split_the_parent` then extracts `bar` from its list/div/p wrappers. The next experiment stops forward deletion immediately when the initial scan removes an invisible `<br>`, since one keypress should delete that break rather than continue into the next visible block.


Refinement: the early stop must apply only to a break whose parent is the editing host. Breaks inside paragraphs or other blocks can be part of a larger merge; for example WPT expects `<ol><li>foo</ol><p>{}<br></p><ol><li>bar</ol>` to pull `bar` into the paragraph. The implementation is therefore limited to top-level breaks.


The refined scan experiment also did not change the reproductions: these breaks are visible rather than invisible scan nodes, so execution reaches atomic step 7. Routing step 7 through `delete_the_selection` is what allows the following block to be unwrapped. The implementation now removes a visible top-level editing-host `<br>` directly and returns. This matches Chrome for OL/div/p cases and preserves the one-keypress-one-break behavior required by existing multi-break WPT cases.


Further diagnosis: the direct step-7 branch was still inert because these breaks are collapsed block props and are explicitly excluded from step 7. Step 9 then skips past them and scans into the following block, producing the unwrap. The implementation now handles visible/collapsed top-level editing-host breaks before the collapsed-block-prop exclusion.


Chrome control probes show that a trailing editing-host break is a required placeholder and must not be deleted: `<br>` alone and `<div>foo</div><br>` remain unchanged, while `foo<br>bar` becomes `foobar`. The implementation therefore requires a following sibling before removing a top-level break.

## Validation

Exact-tree release validation with the full generated editing matrices:

| matrix | before | after | result |
| --- | ---: | ---: | --- |
| delete | 7784/7842 | 7784/7842 | unchanged |
| forwarddelete | 7435/7491 | 7443/7491 | eight compare-innerHTML assertions fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | unchanged |

The fixed cases are the eight top-level break cases between ordered/unordered lists, including id/class and mixed-list variants. Eight newly passing stale expectations were pruned from WPT metadata.

The mechanism is intentionally narrower than the general selection-deletion defect: a visible or collapsed `<br>` directly in an editing host is an atomic forward-deletion target when it has a following sibling. Trailing editing-host breaks are preserved as placeholders, matching Chrome control probes.
