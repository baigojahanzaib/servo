# Increment 361: accessibility test semantic alignment

## Finding

Several accessibility tests were failing for test-harness reasons rather than engine regressions:

- `find_all_matching_nodes_in_tree_order` pushed each child onto the front of its queue in forward order, reversing sibling order. This made list items appear to have reversed positions and levels.
- Older tests still expected all light-DOM text to use `TextRun` and inline elements such as `<em>`, `<strong>`, and `<code>` to be generic containers. The fork now intentionally exposes meaningful static text as `Label` and uses semantic inline roles; whitespace-only text remains `TextRun`.
- The `aria-hidden` mutation test counted queued updates rather than waiting for the target hidden or visible state. In particular, the final mutation could consume a stale pre-mutation update before the visible `Updated` button state was serialized.

## Change

Corrected tree-order traversal, updated the stale role expectations, and made all `aria-hidden` mutations wait for the resulting accessibility state. The final wait requires both the visible region and the mutated `Updated` button label so a stale intermediate update cannot satisfy it. Also corrected the root-web-area focus expectation in inc-360.

## Validation

On the Linux development VM, all nine previously failing targeted tests passed individually: navigation creation, navigate-and-back, text change, heading child/descendant changes, inline bounds, list position/size, list level, `aria-hidden`, and focus movement. No native macOS validation is claimed.
