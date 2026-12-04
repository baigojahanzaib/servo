/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use html5ever::local_name;
use script_bindings::codegen::GenericBindings::RangeBinding::RangeMethods;
use script_bindings::codegen::GenericBindings::SelectionBinding::SelectionMethods;
use script_bindings::inheritance::Castable;

use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::codegen::Bindings::DocumentBinding::DocumentMethods;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::execcommand::contenteditable::node::{
    node_matches_local_name, record_the_values, restore_the_values, split_the_parent,
};
use crate::dom::execcommand::commands::outdent::outdent;
use crate::dom::execcommand::contenteditable::selection::SelectionDeleteDirection;
use crate::dom::html::htmlanchorelement::HTMLAnchorElement;
use crate::dom::html::htmlbrelement::HTMLBRElement;
use crate::dom::html::htmlelement::HTMLElement;
use crate::dom::html::htmlhrelement::HTMLHRElement;
use crate::dom::html::htmlimageelement::HTMLImageElement;
use crate::dom::html::htmllielement::HTMLLIElement;
use crate::dom::html::htmltableelement::HTMLTableElement;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::selection::Selection;
use crate::dom::text::Text;

struct RemovedEmptyBlock {
    node: crate::dom::bindings::root::DomRoot<crate::dom::node::Node>,
    parent: crate::dom::bindings::root::DomRoot<crate::dom::node::Node>,
    next_sibling: Option<crate::dom::bindings::root::DomRoot<crate::dom::node::Node>>,
}

fn remove_empty_block_recording(
    cx: &mut js::context::JSContext,
    node: &crate::dom::node::Node,
    removed: &mut Vec<RemovedEmptyBlock>,
) {
    let Some(parent) = node.GetParentNode() else {
        return;
    };
    let next_sibling = node.GetNextSibling();
    removed.push(RemovedEmptyBlock {
        node: crate::dom::bindings::root::DomRoot::from_ref(node),
        parent,
        next_sibling,
    });
    node.remove_self(cx);
}

fn restore_removed_empty_blocks(cx: &mut js::context::JSContext, removed: &[RemovedEmptyBlock]) {
    for removed_block in removed.iter().rev() {
        let reference = removed_block.next_sibling.as_ref().filter(|next| {
            next.GetParentNode().as_deref() == Some(&*removed_block.parent)
        });
        if removed_block
            .parent
            .InsertBefore(cx, &removed_block.node, reference.map(|node| &**node))
            .is_err()
        {
            let _ = removed_block.parent.AppendChild(cx, &removed_block.node);
        }
    }
}

fn remove_trailing_noneditable_island(
    cx: &mut js::context::JSContext,
    node: &crate::dom::node::Node,
    editing_host: Option<&crate::dom::node::Node>,
) -> bool {
    let is_island = node.is::<HTMLElement>() &&
        !node.is_editing_host() &&
        !node.is_editable(cx) &&
        editing_host.is_some_and(|host| host.is_inclusive_ancestor_of(node));
    if is_island {
        let mut parent = node.GetParentNode();
        node.remove_self(cx);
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
        return true;
    }
    if !node.is_editable(cx) ||
        !node.downcast::<Element>().is_some_and(|element| {
            matches!(
                *element.local_name(),
                local_name!("ul") | local_name!("ol")
            )
        })
    {
        return false;
    }
    let mut index = node.children_count();
    while index > 0 {
        index -= 1;
        let Some(child) = node.children().nth(index as usize) else {
            continue;
        };
        return remove_trailing_noneditable_island(cx, &child, editing_host);
    }
    false
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-delete-command>
pub(crate) fn execute_delete_command(
    cx: &mut js::context::JSContext,
    document: &Document,
    selection: &Selection,
) -> bool {
    let active_range = selection
        .active_range(cx)
        .expect("Must always have an active range");
    let editing_host = active_range.start_container().editing_host_of();
    // Step 1. If the active range is not collapsed, delete the selection and return true.
    if !active_range.collapsed() {
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );
        return true;
    }

    // Step 2. Canonicalize whitespace at the active range's start.
    // Collapsible whitespace at the start of a line is invisible, so it is
    // not a backward-deletion target. Canonicalization would otherwise turn
    // it into a non-breaking space and make one invisible byte visible to the
    // deletion algorithm.
    let mut node = active_range.start_container();
    let mut offset = active_range.start_offset();
    let starts_after_invisible_whitespace = node.downcast::<Text>().is_some_and(|text| {
        text.prefix_is_invisible_collapsible_whitespace(cx, offset)
    });
    let invisible_whitespace_text = if starts_after_invisible_whitespace {
        node.downcast::<Text>().map(DomRoot::from_ref)
    } else {
        None
    };
    if starts_after_invisible_whitespace {
        offset = 0;
    } else {
        node.canonicalize_whitespace_preserving_inline_boundaries(cx, offset, true);
        node = active_range.start_container();
        offset = active_range.start_offset();
    }

    // Step 3. Let node and offset be the active range's start node and offset.

    let empty_current_block_candidate = node.clone();
    let has_following_content_in_host = editing_host.as_ref().is_some_and(|host| {
        empty_current_block_candidate.has_following_content_in_editing_host(host)
    });
    let has_preceding_content_in_host = editing_host.as_ref().is_some_and(|host| {
        empty_current_block_candidate.has_preceding_content_in_editing_host(host)
    });
    if !has_following_content_in_host &&
        !has_preceding_content_in_host &&
        empty_current_block_candidate.remove_empty_current_block_chain(
            cx,
            editing_host.as_ref().map(|host| &**host),
        )
    {
        return true;
    }

    // Step 4. Repeat the following steps:
    loop {
        // Step 4.1. If offset is zero and node's previousSibling is an editable invisible node,
        // remove node's previousSibling from its parent.
        if offset == 0 &&
            let Some(sibling) = node.GetPreviousSibling() &&
            sibling.is_editable(cx) &&
            sibling.is_invisible(cx)
        {
            sibling.remove_self(cx);
            continue;
        }
        // Step 4.2. Otherwise, if node has a child with index offset − 1 and that child is an editable invisible node,
        // remove that child from node, then subtract one from offset.
        if offset > 0 {
            let child = node
                .children_unrooted(cx.no_gc())
                .nth(offset as usize - 1)
                .map(|node| node.as_rooted());
            if let Some(child) = child &&
                child.is_editable(cx) &&
                child.is_invisible(cx)
            {
                child.remove_self(cx);
                offset -= 1;
                continue;
            }
        }
        // Step 4.3. Otherwise, if offset is zero and node is an inline node, or if node is an invisible node,
        // set offset to the index of node, then set node to its parent.
        if (offset == 0 && node.is_inline_node(cx)) || node.is_invisible(cx) {
            offset = node.index();
            node = node.GetParentNode().expect("Must always have a parent");
            continue;
        }
        if offset > 0 {
            let child = node
                .children_unrooted(cx.no_gc())
                .nth(offset as usize - 1)
                .map(|node| node.as_rooted());
            if let Some(child) = child {
                // Direct inline non-editable islands are atomic backward deletion targets.
                if child.is::<HTMLElement>() &&
                    !child.is_editing_host() &&
                    !child.is_editable(cx) &&
                    child.is_inline_node(cx) &&
                    editing_host
                        .as_ref()
                        .is_some_and(|host| host.is_inclusive_ancestor_of(&child))
                {
                    child.remove_self(cx);
                    return true;
                }
                // Step 4.4. Otherwise, if node has a child with index offset − 1 and that child is an editable a,
                // remove that child from node, preserving its descendants. Then return true.
                if child.is_editable(cx) && child.is::<HTMLAnchorElement>() {
                    child.remove_preserving_its_descendants(cx);
                    return true;
                }
                // Step 4.5. Otherwise, if node has a child with index offset − 1 and that child is not a block node or a br or an img,
                // set node to that child, then set offset to the length of node.
                if !(child.is_block_node(cx) ||
                    child.is::<HTMLBRElement>() ||
                    child.is::<HTMLImageElement>() ||
                    child.is_atomic_replaced_editing_element())
                {
                    node = child;
                    offset = node.len();
                    continue;
                }
            }
        }
        // Step 4.6. Otherwise, break from this loop.
        break;
    }

    // Step 5. If node is a Text node and offset is not zero, or if node is
    // a block node that has a child with index offset − 1 and that child is a br or hr or img:
    let node_is_block = node.is_block_node(cx);
    let node_is_inline_block_wrapper = node.inline_node_has_block_child(cx);
    if (node.is::<Text>() && offset != 0) ||
        (offset > 0 &&
            node.children_unrooted(cx.no_gc())
                .nth(offset as usize - 1)
                .is_some_and(|child| {
                    child.is_atomic_replaced_editing_element() ||
                        ((node_is_block ||
                            (child.is::<HTMLBRElement>() && node_is_inline_block_wrapper)) &&
                            (child.is::<HTMLBRElement>() ||
                                child.is::<HTMLHRElement>() ||
                                child.is::<HTMLImageElement>()))
                }))
    {
        // Step 5.1. Call collapse(node, offset) on the context object's selection.
        let _ = selection.Collapse(cx, Some(&node), offset);
        // Step 5.2. Call extend(node, offset − 1) on the context object's selection.
        let _ = selection.Extend(cx, &node, offset - 1);
        // Step 5.3. Delete the selection.
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );
        // A final preserved newline does not create a visible empty line by
        // itself. If deleting the preceding visible character makes it the
        // terminal content of a block, add the explicit line break that keeps
        // the empty line selectable and visible.
        if let Some(text) = node.downcast::<Text>() &&
            text.terminal_preserved_newline_needs_break(cx) &&
            node.GetNextSibling().is_none() &&
            let Some(parent) = node.GetParentNode() &&
            parent.is_block_node(cx)
        {
            let br = document.create_element(cx, "br");
            if parent.AppendChild(cx, br.upcast()).is_err() {
                unreachable!("Must always be able to append");
            }
        }
        // Step 5.4. Return true.
        return true;
    }

    // Step 6. If node is an inline node, return true.
    // Inline-level flex and grid containers still contain blockified items, so their
    // interior editing boundaries need the block-boundary logic below rather than
    // the inline-node early return.
    if node.is_inline_node(cx) &&
        !node
            .downcast::<Element>()
            .is_some_and(|element| element.is_flex_or_grid_container(cx))
    {
        return true;
    }

    // Step 7. If node is an li or dt or dd and is the first child of its parent, and offset is zero:
    if node_matches_local_name!(
        node,
        local_name!("li") | local_name!("dt") | local_name!("dd")
    ) && node
        .GetParentNode()
        .and_then(|parent| parent.children_unrooted(cx.no_gc()).next())
        .is_some_and(|first| **first == *node) &&
        offset == 0
    {
        // Step 7.1. Let items be a list of all lis that are ancestors of node.
        let items = node
            .ancestors()
            .filter(|ancestor| ancestor.is::<HTMLLIElement>());
        // Step 7.2. Normalize sublists of each item in items.
        for item in items {
            item.normalize_sublists(cx);
        }
        // Step 7.3. Record the values of the one-node list consisting of node, and let values be the result.
        let values = record_the_values(cx, vec![node.clone()]);
        // Step 7.4. Split the parent of the one-node list consisting of node.
        split_the_parent(cx, &[&node]);
        // Step 7.5. Restore the values from values.
        restore_the_values(cx, values);
        // Step 7.6. If node is a dd or dt, and it is not an allowed child of
        // any of its ancestors in the same editing host,
        // set the tag name of node to the default single-line container name
        // and let node be the result.
        if node_matches_local_name!(node, local_name!("dd") | local_name!("dt")) &&
            node.is_no_allowed_child_in_same_editing_host(cx.no_gc())
        {
            node = node
                .downcast::<Element>()
                .expect("Must always be an element")
                .set_the_tag_name(cx, document.default_single_line_container_name().str());
        }
        // Step 7.7. Fix disallowed ancestors of node.
        node.fix_disallowed_ancestors(cx, document);
        // Step 7.8. Return true.
        return true;
    }

    // Step 8. Let start node equal node and let start offset equal offset.
    let mut start_node = node.clone();
    let mut start_offset = offset;
    let mut removed_empty_blocks = Vec::new();
    let mut scan_hit_editing_host_boundary = false;
    let mut removed_noneditable_island_during_scan = false;

    // Step 9. Repeat the following steps:
    loop {
        // Step 9.1. If start offset is zero,
        // set start offset to the index of start node and then set start node to its parent.
        if start_offset == 0 {
            if editing_host
                .as_ref()
                .is_some_and(|host| **host == *start_node)
            {
                scan_hit_editing_host_boundary = true;
                break;
            }
            // NOTE: This is not in the spec, but required in case we are traversing out of
            // an editing host and end up at the root node. Since below we start deleting
            // backwards and stop at the editing host, it's fine to stop at the root node
            // as well.
            let Some(parent) = start_node.GetParentNode() else {
                break;
            };
            start_offset = start_node.index();
            start_node = parent;
            continue;
        }
        // Step 9.2. Otherwise, if start node has an editable invisible child with index start offset minus one,
        // remove it from start node and subtract one from start offset.
        assert!(
            start_offset > 0,
            "Must always have a start_offset greater than one"
        );
        let child = start_node
            .children_unrooted(cx.no_gc())
            .nth(start_offset as usize - 1)
            .map(|node| node.as_rooted());
        if let Some(child) = child {
            if child.is_editable(cx) && child.is_invisible(cx) {
                child.remove_self(cx);
                start_offset -= 1;
                continue;
            }
            if child.is_editable(cx) &&
                child.is_empty_block_container(cx) &&
                editing_host.as_ref().is_some_and(|host| {
                    child.preceding_nodes(host).next().is_some()
                })
            {
                remove_empty_block_recording(cx, &child, &mut removed_empty_blocks);
                start_offset -= 1;
                continue;
            }
            if remove_trailing_noneditable_island(
                cx,
                &child,
                editing_host.as_ref().map(|host| &**host),
            ) {
                removed_noneditable_island_during_scan = true;
                if child.GetParentNode().as_deref() != Some(&*start_node) {
                    if node == start_node && offset >= start_offset {
                        offset -= 1;
                    }
                    start_offset -= 1;
                }
                continue;
            }
        }
        // Step 9.3. Otherwise, break from this loop.
        break;
    }

    let scan_left_editing_host = scan_hit_editing_host_boundary ||
        editing_host
            .as_ref()
            .is_some_and(|host| !host.is_inclusive_ancestor_of(&start_node));
    if scan_left_editing_host {
        restore_removed_empty_blocks(cx, &removed_empty_blocks);
    }

    // Step 10. If offset is zero, and node has an editable inclusive ancestor in the same editing host that's an indentation element:
    if offset == 0 &&
        node.inclusive_ancestors(ShadowIncluding::No).any(|ancestor| {
            ancestor.is_editable(cx) &&
                ancestor.same_editing_host(&node) &&
                ancestor
                    .downcast::<Element>()
                    .is_some_and(|element| element.is_indentation_element())
        })
    {
        // Step 10.1. Block-extend the range whose start and end are both (node, 0),
        // and let new range be the result.
        let collapsed_range = document.CreateRange(cx);
        let _ = collapsed_range.SetStart(cx.no_gc(), &node, 0);
        let _ = collapsed_range.SetEnd(cx.no_gc(), &node, 0);
        let new_range = collapsed_range.block_extend(cx, document);

        // Step 10.2. Let node list be a list of nodes, initially empty.
        rooted_vec!(let mut node_list);

        // Step 10.3. For each node current node contained in new range, append current node
        // to node list if the last member of node list (if any) is not an ancestor of current node,
        // and current node is editable but has no editable descendants.
        let mut contained_nodes = new_range.contained_nodes_rooted();
        while let Some(current_node) = contained_nodes.next(cx.no_gc()) {
            type DomRootNode = crate::dom::bindings::root::DomRoot<crate::dom::node::Node>;
            if !node_list
                .last()
                .is_some_and(|last: &DomRootNode| last.is_ancestor_of(&current_node)) &&
                current_node.is_editable(cx) &&
                !current_node.has_editable_descendant(cx)
            {
                node_list.push(current_node);
            }
        }

        // Step 10.4. Outdent each node in node list.
        for node in node_list.iter() {
            outdent(cx, document, node);
        }

        // Step 10.5. Return true.
        return true;
    }

    if scan_left_editing_host {
        return true;
    }

    // Step 11. If the child of start node with index start offset is a table, return true.
    if start_node
        .children_unrooted(cx.no_gc())
        .nth(start_offset as usize)
        .is_some_and(|child| child.is::<HTMLTableElement>())
    {
        restore_removed_empty_blocks(cx, &removed_empty_blocks);
        return true;
    }

    // Step 12. If start node has a child with index start offset − 1, and that child is a table:
    if start_offset > 0 &&
        start_node
            .children_unrooted(cx.no_gc())
            .nth((start_offset - 1) as usize)
            .is_some_and(|child| child.is::<HTMLTableElement>())
    {
        // Step 12.1. Call collapse(start node, start offset − 1) on the context object's selection.
        let _ = selection.Collapse(cx, Some(&start_node), start_offset - 1);

        // Step 12.2. Call extend(start node, start offset) on the context object's selection.
        let _ = selection.Extend(cx, &start_node, start_offset);

        // Step 12.3. Return true.
        restore_removed_empty_blocks(cx, &removed_empty_blocks);
        return true;
    }

    // Step 13. If offset is zero; and either the child of start node with index start offset
    // minus one is an hr, or the child is a br whose previousSibling is either a br or not an inline node:
    if offset == 0 && start_offset > 0 {
        let child = start_node
            .children_unrooted(cx.no_gc())
            .nth(start_offset as usize - 1)
            .map(|node| node.as_rooted());
        if child.is_some_and(|child| {
            child.is::<HTMLHRElement>() ||
                (child.is::<HTMLBRElement>() &&
                    child.GetPreviousSibling().is_some_and(|previous| {
                        previous.is::<HTMLBRElement>() || !previous.is_inline_node(cx)
                    }))
        }) {
            // Step 13.1. Call collapse(start node, start offset − 1) on the context object's selection.
            let _ = selection.Collapse(cx, Some(&start_node), start_offset - 1);
            // Step 13.2. Call extend(start node, start offset) on the context object's selection.
            let _ = selection.Extend(cx, &start_node, start_offset);
            // Step 13.3. Delete the selection.
            selection.delete_the_selection(
                cx,
                document,
                Default::default(),
                Default::default(),
                Default::default(),
            );
            // Step 13.4. Call collapse(node, offset) on the selection.
            let _ = selection.Collapse(cx, Some(&node), offset);
            // Step 13.5. Return true.
            return true;
        }
    }

    // Step 14. If the child of start node with index start offset is an li or dt or dd, and
    // that child's firstChild is an inline node, and start offset is not zero:
    let item = start_node
        .children_unrooted(cx.no_gc())
        .nth(start_offset as usize)
        .map(|node| node.as_rooted());
    if start_offset != 0 &&
        let Some(item) = item &&
        node_matches_local_name!(
            item,
            local_name!("li") | local_name!("dt") | local_name!("dd")
        ) &&
        item.GetFirstChild()
            .is_some_and(|first_child| first_child.is_inline_node(cx))
    {
        // Step 14.1. Let previous item be the child of start node with index
        // start offset minus one.
        let previous_item = start_node
            .children_unrooted(cx.no_gc())
            .nth(start_offset as usize - 1)
            .map(|node| node.as_rooted())
            .expect("Already checked start offset is nonzero");
        // Removing a non-editable island consumes the intervening block separation
        // itself. Treat the merge as one deletion operation rather than inserting
        // the temporary line breaks used for ordinary adjacent list-item deletion.
        if !removed_noneditable_island_during_scan {
            // Step 14.2. If previous item's lastChild is an inline node other than a br,
            // append a br to previous item.
            if previous_item
                .children()
                .last()
                .is_some_and(|last_child| {
                    last_child.is_inline_node(cx) && !last_child.is::<HTMLBRElement>()
                })
            {
                let br = document.create_element(cx, "br");
                if previous_item.AppendChild(cx, br.upcast()).is_err() {
                    unreachable!("Must always be able to append");
                }
            }
            // Step 14.3. If previous item's lastChild is an inline node,
            // append a br to previous item.
            if previous_item
                .children()
                .last()
                .is_some_and(|last_child| last_child.is_inline_node(cx))
            {
                let br = document.create_element(cx, "br");
                if previous_item.AppendChild(cx, br.upcast()).is_err() {
                    unreachable!("Must always be able to append");
                }
            }
        }
    }

    // Step 15. If start node's child with index start offset is an li or dt or dd, and
    // that child's previousSibling is also an li or dt or dd:
    let item = start_node
        .children_unrooted(cx.no_gc())
        .nth(start_offset as usize)
        .map(|node| node.as_rooted());
    if let Some(item) = item &&
        node_matches_local_name!(
            item,
            local_name!("li") | local_name!("dt") | local_name!("dd")
        ) &&
        item.GetPreviousSibling().is_some_and(|previous| {
            node_matches_local_name!(
                previous,
                local_name!("li") | local_name!("dt") | local_name!("dd")
            )
        })
    {
        // Step 15.1. Call cloneRange() on the active range, and let original
        // range be the result.
        let original_range = active_range.CloneRange(cx);
        // Step 15.2. Set start node to its child with index start offset − 1.
        start_node = start_node
            .children_unrooted(cx.no_gc())
            .nth(start_offset as usize - 1)
            .map(|node| node.as_rooted())
            .expect("Adjacent list items always have a previous item");
        // Step 15.3. Set start offset to start node's length.
        start_offset = start_node.len();
        // Step 15.4. Set node to start node's nextSibling.
        node = start_node
            .GetNextSibling()
            .expect("Adjacent list items always have a next item");
        // Step 15.5. Call collapse(start node, start offset) on the context object's selection.
        let _ = selection.Collapse(cx, Some(&start_node), start_offset);
        // Step 15.6. Call extend(node, 0) on the context object's selection.
        let _ = selection.Extend(cx, &node, 0);
        // Step 15.7. Delete the selection.
        selection.delete_the_selection(
            cx,
            document,
            Default::default(),
            Default::default(),
            Default::default(),
        );
        // Step 15.8. Restore the original range.
        selection.RemoveAllRanges(cx.no_gc());
        selection.AddRange(cx.no_gc(), &original_range);
        // Step 15.9. Return true.
        return true;
    }

    // Step 16. While start node has a child with index start offset minus one:
    loop {
        if start_offset == 0 {
            break;
        }
        let child = start_node
            .children_unrooted(cx.no_gc())
            .nth(start_offset as usize - 1)
            .map(|node| node.as_rooted());
        let Some(child) = child else {
            break;
        };
        // Step 16.1. If start node's child with index start offset minus one
        // is editable and invisible, remove it from start node, then subtract one from start offset.
        if child.is_editable(cx) && child.is_invisible(cx) {
            child.remove_self(cx);
            start_offset -= 1;
        } else {
            // Step 16.2. Otherwise, set start node to its child with index start offset minus one,
            // then set start offset to the length of start node.
            start_node = child;
            start_offset = start_node.len();
        }
    }

    let deletion_is_collapsed = start_node == node && start_offset == offset;
    if !deletion_is_collapsed &&
        let Some(text) = invisible_whitespace_text
    {
        text.delete_invisible_whitespace_prefix(cx, active_range.start_offset());
    }

    // Step 17. Call collapse(start node, start offset) on the context object's selection.
    let _ = selection.Collapse(cx, Some(&start_node), start_offset);

    // Step 18. Call extend(node, offset) on the context object's selection.
    let _ = selection.Extend(cx, &node, offset);

    // Step 19. Delete the selection, with direction "backward".
    selection.delete_the_selection(
        cx,
        document,
        Default::default(),
        Default::default(),
        SelectionDeleteDirection::Backward,
    );

    // Step 20. Return true.
    true
}
