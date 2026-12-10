# Compact per-node pseudo-element layout storage

## Mechanism
InnerDOMLayoutData previously embedded SmallVec<[PseudoLayoutData; 2]> in every allocated layout node, including text nodes and ordinary elements without generated pseudo-elements. Replace the field with an optional boxed SmallVec. The common case stores one nullable pointer and does not allocate a pseudo collection. Nodes with pseudos keep the existing inline capacity, order, Arc identity and secondary-pseudo ownership. Clearing the collection frees its backing allocation rather than preserving spilled capacity.

The theoretical inline savings on 64-bit targets are the actual sizeof(old SmallVec) minus sizeof(new pointer), per allocated layout node. Based on the earlier source estimate of 48 bytes versus 8 bytes this would be approximately 40 bytes per node, or 3.81 MiB at 100,000 layout nodes before allocator effects and rare-node overhead. This is an estimate, not a native size measurement or RSS result. The new allocation adds overhead to nodes with pseudos; measure the break-even distribution. Do not generalize to all DOM nodes, since layout data is allocated selectively.

## Acceptance
1. Build the exact baseline and PR in the same release configuration. Run cargo test -p servo-layout --lib compact_pseudo_layout_tests -- --nocapture. Compare actual native type sizes printed by the test. The second test checks ordering, nested pseudos, spill beyond two entries, clearing and retained Arc handles. Audit all field consumers in a complete checkout (rg 'pseudo_boxes' components) and compile the workspace.
2. Serve identical local HTML fixtures with 10k, 50k and 100k rendered elements. Use variants with no generated pseudo-elements, realistic density (5–20%), and two pseudos per element. Include list markers and nested generated markers, ::first-letter, display:contents, display:none toggling and Shadow DOM. Count actually initialized DOMLayoutData and pseudo-bearing nodes, and report type sizes and allocated bytes; measure full process-tree private/PSS RAM, peak and settled memory, allocation count and reflow CPU across 5 runs. Use identical engine/shell settings and rendering.
3. Run CSS pseudo, generated content, lists, first-letter, editing/selection, layout incremental reflow, accessibility and relevant CSSOM WPT suites unchanged. Compare exact test identities. Test live mutation of generated content and nested pseudos; verify screenshots, selection, hit testing and accessible alternative text remain correct.
4. Reject if ordinary-node improvements are offset by severe common real-site regressions or pseudo allocation costs. No change to styles, semantics, pointer sharing, or feature prefs.

## Evidence
Source edits and two Rust regression tests authored. Native compiler, layout type sizes and browser measurements are unavailable here; no new measured memory/compatibility improvement claimed.
