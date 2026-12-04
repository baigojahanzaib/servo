/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use js::context::JSContext;
use servo_base::text::{AssumeUnder4GB, Utf16CodeUnits};
use unicode_segmentation::UnicodeSegmentation;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::codegen::GenericBindings::SelectionBinding::SelectionMethods;
use script_bindings::inheritance::Castable;

use crate::dom::bindings::codegen::Bindings::CharacterDataBinding::CharacterDataMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::characterdata::CharacterData;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::html::htmlbrelement::HTMLBRElement;
use crate::dom::html::htmlelement::HTMLElement;
use crate::dom::html::htmlhrelement::HTMLHRElement;
use crate::dom::html::htmlimageelement::HTMLImageElement;
use crate::dom::html::htmltablecellelement::HTMLTableCellElement;
use crate::dom::html::htmltableelement::HTMLTableElement;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::Node;
use crate::dom::selection::Selection;
use crate::dom::text::Text;

struct RemovedInvisibleNode {
    node: DomRoot<Node>,
    parent: DomRoot<Node>,
    next_sibling: Option<DomRoot<Node>>,
}

fn remove_invisible_node_recording(
    cx: &mut JSContext,
    node: &Node,
    removed: &mut Vec<RemovedInvisibleNode>,
) {
    let Some(parent) = node.GetParentNode() else {
        return;
    };
    let next_sibling = node.GetNextSibling();
    removed.push(RemovedInvisibleNode {
        node: DomRoot::from_ref(node),
        parent,
        next_sibling,
    });
    node.remove_self(cx);
}

fn restore_removed_invisible_nodes(cx: &mut JSContext, removed: &[RemovedInvisibleNode]) {
    for removed_node in removed.iter().rev() {
        let reference = removed_node.next_sibling.as_ref().filter(|next| {
            next.GetParentNode().as_deref() == Some(&*removed_node.parent)
        });
        if removed_node
            .parent
            .InsertBefore(cx, &removed_node.node, reference.map(|node| &**node))
            .is_err()
        {
            let _ = removed_node.parent.AppendChild(cx, &removed_node.node);
        }
    }
}


fn nearest_table_cell(node: &Node) -> Option<DomRoot<Node>> {
    node.inclusive_ancestors(ShadowIncluding::No)
        .find(|ancestor| ancestor.is::<HTMLTableCellElement>())
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-forwarddelete-command>
pub(crate) fn execute_forward_delete_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
) -> bool {
    // Step 1. If the active range is not collapsed, delete the selection and return true.
    let active_range = selection
        .active_range(cx)
        .expect("Must always have an active range");
    let editing_host = active_range.start_container().editing_host_of();
    if !active_range.collapsed() {
        selection.delete_the_selection_preserving_nested_end_blocks(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );
        return true;
    }

    // Step 2. Canonicalize whitespace at the active range's start.
    // Collapsible whitespace at the end of a line is invisible, so it is not
    // a forward-deletion target. Canonicalization would otherwise turn it
    // into a non-breaking space and make one invisible byte visible to the
    // deletion algorithm.
    let mut node = active_range.start_container();
    let mut offset = active_range.start_offset();
    let ends_before_invisible_whitespace = node.downcast::<Text>().is_some_and(|text| {
        text.suffix_is_invisible_collapsible_whitespace(cx, offset)
    });
    let invisible_whitespace_text = if ends_before_invisible_whitespace {
        node.downcast::<Text>().map(DomRoot::from_ref)
    } else {
        None
    };
    if ends_before_invisible_whitespace {
        offset = node.len();
    } else {
        node.canonicalize_whitespace_preserving_inline_boundaries(cx, offset, true);
        node = active_range.start_container();
        offset = active_range.start_offset();
    }

    // Step 3. Let node and offset be the active range's start node and offset.
    let mut removed_invisible_nodes = Vec::new();

    // An empty blockified flex/grid item is itself the deletion target. Removing
    // the placeholder break in step 4 first would make the item invisible and let
    // the scan merge following block content back into the flex/grid container.
    let empty_flex_item_candidate = node.clone();
    let empty_flex_item_has_preceding_content = editing_host.as_ref().is_some_and(|host| {
        empty_flex_item_candidate.has_preceding_content_in_editing_host(host)
    });
    if !empty_flex_item_has_preceding_content &&
        empty_flex_item_candidate.is_empty_flex_or_grid_item(cx) &&
        empty_flex_item_candidate.remove_empty_current_block_chain(
            cx,
            editing_host.as_ref().map(|host| &**host),
        )
    {
        return true;
    }

    // Step 4. Repeat the following steps:
    loop {
        // Step 4.1. If offset is the length of node and node's nextSibling is an editable invisible node,
        //           remove node's nextSibling from its parent.
        if offset == node.len() &&
            let Some(sibling) = node.GetNextSibling() &&
            sibling.is_editable(cx) &&
            sibling.is_invisible(cx)
        {
            remove_invisible_node_recording(cx, &sibling, &mut removed_invisible_nodes);
            continue;
        }

        // Step 4.2. Otherwise, if node has a child with index offset and that child is an editable invisible node,
        //           remove that child from node.
        if let Some(child) = node.children().nth(offset as usize) &&
            child.is_editable(cx) &&
            child.is_invisible(cx)
        {
            remove_invisible_node_recording(cx, &child, &mut removed_invisible_nodes);
            continue;
        }

        // Step 4.3. Otherwise, if offset is the length of node and node is an inline node, or if node is invisible,
        //           set offset to one plus the index of node, then set node to its parent.
        if (offset == node.len() && node.is_inline_node(cx)) || node.is_invisible(cx) {
            offset = 1 + node.index();
            node = node
                .GetParentNode()
                .expect("Node should always have a parent.");
            continue;
        }

        // Otherwise, if node has a child with index offset and that child is not editable,
        // treat it as an atomic island and remove it. Generated editing tests expect forward
        // deletion before a non-editable island to remove the island rather than descend into it.
        if let Some(child) = node.children().nth(offset as usize) &&
            !child.is_editable(cx)
        {
            child.remove_self(cx);
            return true;
        }

        // Step 4.4. Otherwise, if node has a child with index offset and that child is neither a block node nor a br
        //           nor an img nor a collapsed block prop, set node to that child, then set offset to zero.
        if let Some(child) = node.children().nth(offset as usize) &&
            !(child.is_block_node(cx) ||
                child.is::<HTMLBRElement>() ||
                child.is::<HTMLImageElement>() ||
                child.is_atomic_replaced_editing_element() ||
                child.is_collapsed_block_prop(cx))
        {
            node = child;
            offset = 0;
            continue;
        }

        // Step 4.5. Otherwise, break from this loop.
        break;
    }

    // Step 5. If node is a Text node and offset is not node's length:
    if node.is::<Text>() && offset != node.len() {
        // Steps 5.1-5.2. Delete the grapheme cluster that starts at offset.
        // The spec phrases this as one code unit plus following general-category-M
        // code points, with a note preferring UAX#29 grapheme cluster boundaries.
        let end_offset = {
            let text_node = node
                .downcast::<Text>()
                .expect("Already checked node is a text node");
            let text = text_node.upcast::<CharacterData>().Data();
            let text = text.str();
            let text = text.as_ref();
            let utf8_offset = Utf16CodeUnits(offset)
                .to_utf8_code_units_in(AssumeUnder4GB, text)
                .0 as usize;
            let end_utf8_offset = text
                .grapheme_indices(true)
                .map(|(index, grapheme)| index + grapheme.len())
                .find(|end| *end > utf8_offset)
                .unwrap_or(text.len());
            Utf16CodeUnits::length_of(AssumeUnder4GB, &text[..end_utf8_offset]).0
        };

        // A preserved newline is a hard line break, but collapsible spaces
        // immediately after it are invisible line-start whitespace. They belong
        // to the same forward-deletion unit as the newline itself.
        let end_offset = if let Some(text) = node.downcast::<Text>() &&
            text.has_preserved_newline_at(cx, offset)
        {
            let mut end_offset = end_offset;
            while end_offset < node.len() && text.is_collapsible_whitespace_at(cx, end_offset) {
                end_offset += 1;
            }
            end_offset
        } else {
            end_offset
        };

        let deletion_consumes_text_end = end_offset == node.len();
        let text_parent = if deletion_consumes_text_end && !removed_invisible_nodes.is_empty() {
            node.GetParentNode()
        } else {
            None
        };

        // Step 5.3. Call collapse(node, offset) on the context object's selection.
        if selection.Collapse(cx, Some(&node), offset).is_err() {
            unreachable!("Must always be able to collapse the selection");
        }

        // Step 5.4. Call extend(node, end offset) on the context object's selection.
        if selection.Extend(cx, &node, end_offset).is_err() {
            unreachable!("Must always be able to extend the selection");
        }

        // Step 5.5. Delete the selection.
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );

        // When the scan has already consumed invisible block-edge content and
        // this deletion consumes the final visible whitespace in the block,
        // following invisible whitespace and a placeholder-only empty block
        // belong to the same logical deletion position.
        if let Some(parent) = text_parent {
            let mut following = parent.GetNextSibling();
            while let Some(invisible) = following.clone() {
                if !invisible.is_invisible(cx) {
                    break;
                }
                let next = invisible.GetNextSibling();
                invisible.remove_self(cx);
                following = next;
            }
            if following
                .as_ref()
                .is_some_and(|following| following.is_empty_current_block_container(cx))
            {
                following
                    .expect("checked above")
                    .remove_empty_current_block_chain(cx, editing_host.as_ref().map(|host| &**host));
            }
        }

        // Step 5.6. Return true.
        return true;
    }

    // Step 6. If node is an inline node, return true.
    // Inline-level flex and grid containers still contain blockified items, so their
    // interior editing boundaries need the block-boundary logic below rather than
    // the inline-node early return.
    let next_child = node.children().nth(offset as usize);
    let next_child_is_atomic_replaced = next_child
        .as_ref()
        .is_some_and(|child| child.is_atomic_replaced_editing_element());
    let next_child_is_br_in_block_wrapper = next_child
        .as_ref()
        .is_some_and(|child| child.is::<HTMLBRElement>()) &&
        node.inline_node_has_block_child(cx);
    if node.is_inline_node(cx) &&
        !next_child_is_atomic_replaced &&
        !next_child_is_br_in_block_wrapper &&
        !node
            .downcast::<Element>()
            .is_some_and(|element| element.is_flex_or_grid_container(cx))
    {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
        return true;
    }

    // A line break directly in the editing host is itself the deletion target,
    // even when it is a collapsed block prop because it precedes a block. Removing
    // it must not merge or unwrap the blocks around it.
    if node.is_editing_host() &&
        let Some(child) = node.children().nth(offset as usize) &&
        child.is::<HTMLBRElement>() &&
        child.GetNextSibling().is_some()
    {
        child.remove_self(cx);
        return true;
    }

    // Step 7. If node has a child with index offset and that child is a br or hr or img, but is not a collapsed block prop:
    if let Some(child) = node.children().nth(offset as usize) &&
        (child.is::<HTMLBRElement>() ||
            child.is::<HTMLHRElement>() ||
            child.is::<HTMLImageElement>() ||
            child.is_atomic_replaced_editing_element()) &&
        !child.is_collapsed_block_prop(cx)
    {
        // Step 7.1. Call collapse(node, offset) on the context object's selection.
        if selection.Collapse(cx, Some(&node), offset).is_err() {
            unreachable!("Must always be able to collapse the selection");
        }

        // Step 7.2. Call extend(node, offset + 1) on the context object's selection.
        if selection.Extend(cx, &node, offset + 1).is_err() {
            unreachable!("Must always be able to extend the selection");
        }

        // Step 7.3. Delete the selection.
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );

        // Step 7.4. Return true.
        return true;
    }

    // Step 8. Let end node equal node and let end offset equal offset.
    let mut end_node = node.clone();
    let mut end_offset = offset;

    // Step 9. If end node has a child with index end offset, and that child is a collapsed block prop, add one to end offset.
    if let Some(child) = end_node.children().nth(end_offset as usize) &&
        child.is_collapsed_block_prop(cx)
    {
        end_offset += 1;
    }

    let has_preceding_content_in_host = editing_host.as_ref().is_some_and(|host| {
        node.has_preceding_content_in_editing_host(host)
    });
    let mut scan_hit_editing_host_boundary = false;
    let mut scan_stopped_at_trailing_empty_block = false;

    // Step 10. Repeat the following steps:
    loop {
        // Step 10.1. If end offset is the length of end node, set end offset to one plus the index of end node and then set end node to its parent.
        if end_offset == end_node.len() {
            if editing_host
                .as_ref()
                .is_some_and(|host| **host == *end_node)
            {
                scan_hit_editing_host_boundary = true;
                break;
            }
            // The spec doesn't account for there not being a parent, but we need to just bail in case there is none,
            // because we can't exactly walk out of the tree.
            if let Some(parent) = end_node.GetParentNode() {
                end_offset = 1 + end_node.index();
                end_node = parent;
            } else {
                break;
            }
            continue;
        }

        // Step 10.2. Otherwise, if end node has an editable invisible child with index end offset, remove it from end node.
        if let Some(child) = end_node.children().nth(end_offset as usize) &&
            child.is_editable(cx) &&
            (child.is_invisible(cx) ||
                (child.is_empty_block_container(cx) &&
                    editing_host.as_ref().is_some_and(|host| {
                        child
                            .following_nodes(host, ShadowIncluding::No)
                            .next()
                            .is_some()
                    })))
        {
            remove_invisible_node_recording(cx, &child, &mut removed_invisible_nodes);
            continue;
        }

        if let Some(child) = end_node.children().nth(end_offset as usize) &&
            child.is_editable(cx) &&
            child.is_empty_block_container(cx) &&
            !node.is_editing_host()
        {
            scan_stopped_at_trailing_empty_block = true;
        }

        // Step 10.3. Otherwise, break from this loop.
        break;
    }

    if scan_stopped_at_trailing_empty_block {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
        return true;
    }

    let scan_left_editing_host = scan_hit_editing_host_boundary ||
        editing_host
            .as_ref()
            .is_some_and(|host| !host.is_inclusive_ancestor_of(&end_node));
    if scan_left_editing_host {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
        if ends_before_invisible_whitespace {
            return true;
        }
        if !has_preceding_content_in_host &&
            node.remove_empty_current_block_chain(
                cx,
                editing_host.as_ref().map(|host| &**host),
            )
        {
            return true;
        }
        if !removed_invisible_nodes.is_empty() {
            return true;
        }
    }

    // Step 11. If the child of end node with index end offset minus one is a table, return true.
    if end_offset > 0 &&
        let Some(child) = end_node.children().nth((end_offset - 1) as usize) &&
        child.is::<HTMLTableElement>()
    {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
        return true;
    }

    // Step 12. If the child of end node with index end offset is a table:
    if let Some(child) = end_node.children().nth(end_offset as usize) &&
        child.is::<HTMLTableElement>()
    {
        // Step 12.1. Call collapse(end node, end offset) on the context object's selection.
        if selection.Collapse(cx, Some(&end_node), end_offset).is_err() {
            unreachable!("Must always be able to collapse the selection");
        }

        // Step 12.2. Call extend(end node, end offset + 1) on the context object's selection.
        if selection.Extend(cx, &end_node, end_offset + 1).is_err() {
            unreachable!("Must always be able to extend the selection");
        }

        // Step 12.3. Return true.
        return true;
    }

    // Step 13. If offset is the length of node, and the child of end node with index end offset is an hr or br:
    if offset == node.len() &&
        let Some(child) = end_node.children().nth(end_offset as usize) &&
        (child.is::<HTMLHRElement>() || child.is::<HTMLBRElement>())
    {
        // Step 13.1. Call collapse(end node, end offset) on the context object's selection.
        if selection.Collapse(cx, Some(&end_node), end_offset).is_err() {
            unreachable!("Must always be able to collapse the selection");
        }

        // Step 13.2. Call extend(end node, end offset + 1) on the context object's selection.
        if selection.Extend(cx, &end_node, end_offset + 1).is_err() {
            unreachable!("Must always be able to extend the selection");
        }

        // Step 13.3. Delete the selection.
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );

        // Step 13.4. Call collapse(node, offset) on the selection.
        if selection.Collapse(cx, Some(&node), offset).is_err() {
            unreachable!("Must always be able to collapse the selection");
        }

        // Step 13.5. Return true.
        return true;
    }

    // Step 14. While end node has a child with index end offset:
    while let Some(child) = end_node.children().nth(end_offset as usize) {
        // Non-editable block islands are atomic for forward deletion. Remove the
        // island and keep scanning at the same index so following editable content
        // can participate in the boundary merge.
        if child.is::<HTMLElement>() &&
            !child.is_editing_host() &&
            !child.is_editable(cx) &&
            editing_host
                .as_ref()
                .is_some_and(|host| host.is_inclusive_ancestor_of(&child))
        {
            let mut parent = child.GetParentNode();
            child.remove_self(cx);
            while let Some(empty_parent) = parent {
                if empty_parent.is_editing_host() ||
                    !empty_parent.is_editable(cx) ||
                    empty_parent.children_count() != 0
                {
                    break;
                }
                let next_parent = empty_parent.GetParentNode();
                empty_parent.remove_self(cx);
                parent = next_parent;
            }
            return execute_forward_delete_command(cx, document, selection);
        }

        // Step 14.1. If end node's child with index end offset is editable and invisible, remove it from end node.
        if child.is_editable(cx) &&
            (child.is_invisible(cx) ||
                (child.is_empty_block_container(cx) &&
                    editing_host.as_ref().is_some_and(|host| {
                        child
                            .following_nodes(host, ShadowIncluding::No)
                            .next()
                            .is_some()
                    })))
        {
            remove_invisible_node_recording(cx, &child, &mut removed_invisible_nodes);
            continue;
        }

        // Step 14.2. Otherwise, set end node to its child with index end offset and set end offset to zero.
        end_node = child;
        end_offset = 0;
    }

    // Table cells are atomic editing boundaries: scanning into another cell
    // must not make the range non-collapsed when no visible content there can
    // be deleted or merged. In particular, an invisible trailing break removed
    // while leaving the original cell must be restored in that case.
    let start_table_cell = nearest_table_cell(&node);
    let end_table_cell = nearest_table_cell(&end_node);
    if start_table_cell.is_some() &&
        end_table_cell.is_some() &&
        start_table_cell != end_table_cell
    {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
        return true;
    }

    let deletion_is_collapsed = node == end_node && offset == end_offset;
    if !deletion_is_collapsed &&
        let Some(text) = invisible_whitespace_text
    {
        text.delete_invisible_whitespace_suffix(cx, active_range.start_offset());
    }

    // Step 15. Call collapse(node, offset) on the context object's selection.
    if selection.Collapse(cx, Some(&node), offset).is_err() {
        unreachable!("Must always be able to collapse the selection");
    }

    // Step 16. Call extend(end node, end offset) on the context object's selection.
    if selection.Extend(cx, &end_node, end_offset).is_err() {
        unreachable!("Must always be able to extend the selection");
    }

    // Invisible nodes removed while looking for a visible deletion target are
    // part of that deletion. If the scan did not find anything visible to
    // delete, restore them so a forward-delete no-op leaves the document
    // unchanged. Step 11 means the scan walked past a table without finding a
    // visible target, so it restores the removals. Step 12 selects the table as
    // a visible target, so it intentionally keeps them.
    // Step 17. Delete the selection.
    selection.delete_the_selection(
        cx,
        document,
        Default::default(),
        Default::default(),
        Default::default(),
    );
    if deletion_is_collapsed {
        restore_removed_invisible_nodes(cx, &removed_invisible_nodes);
    }

    // This isn't in the spec, but it probably should be.
    true
}
