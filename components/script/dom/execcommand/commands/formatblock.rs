/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;

use html5ever::{local_name, LocalName};
use js::context::JSContext;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::inheritance::Castable;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::ElementBinding::ElementMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::execcommand::contenteditable::node::{
    NodeOrString, is_allowed_child, record_the_values, restore_the_values, split_the_parent,
    wrap_node_list,
};
use crate::dom::bindings::root::UnrootedDom;
use crate::dom::html::htmlbrelement::HTMLBRElement;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::Node;
use crate::dom::selection::Selection;

/// <https://w3c.github.io/editing/docs/execCommand/#formattable-block-name>
const FORMATTABLE_BLOCK_NAMES: &[LocalName] = &[
    local_name!("address"),
    local_name!("dd"),
    local_name!("div"),
    local_name!("dt"),
    local_name!("h1"),
    local_name!("h2"),
    local_name!("h3"),
    local_name!("h4"),
    local_name!("h5"),
    local_name!("h6"),
    local_name!("p"),
    local_name!("pre"),
];

fn is_formattable_block_name(name: &LocalName) -> bool {
    FORMATTABLE_BLOCK_NAMES.contains(name)
}

fn is_formattable_block_element(node: &Node) -> bool {
    node.downcast::<Element>()
        .is_some_and(|element| element.is_html_element() && is_formattable_block_name(element.local_name()))
}

fn has_prohibited_paragraph_child_descendant(node: &Node) -> bool {
    // Note: the spec's "ancestor of a prohibited paragraph child" is strict —
    // traverse_preorder includes the node itself, so skip it.
    node.traverse_preorder(ShadowIncluding::No)
        .skip(1)
        .any(|descendant| descendant.is_prohibited_paragraph_child())
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-formatblock-command>
pub(crate) fn execute_formatblock_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    value: &str,
) -> bool {
    // Step 1. If value begins with a "<" character and ends with a ">"
    // character, remove the first and last characters from it.
    let stripped = if value.starts_with('<') && value.ends_with('>') && value.len() >= 2 {
        &value[1..value.len() - 1]
    } else {
        value
    };

    // Step 2. Let value be converted to ASCII lowercase.
    let value = stripped.to_ascii_lowercase();

    // Step 3. If value is not a formattable block name, return false.
    if !FORMATTABLE_BLOCK_NAMES.iter().any(|name| &**name == value.as_str()) {
        return false;
    }

    // Step 4. Block-extend the active range, and let new range be the result.
    let Some(active_range) = selection.active_range(cx) else {
        return false;
    };
    let new_range = active_range.block_extend(cx, document);

    // Step 5. Let node list be an empty list of nodes.
    // Step 6. For each node node contained in new range, append node to node
    // list if it is editable, the last member of original node list (if any)
    // is not an ancestor of node, node is either a non-list single-line
    // container or an allowed child of "p" or a dd or dt, and node is not the
    // ancestor of a prohibited paragraph child.
    let mut node_list: Vec<DomRoot<Node>> = vec![];
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if !node.is_editable(cx) {
            continue;
        }
        if let Some(last) = node_list.last() &&
            last.is_ancestor_of(&node)
        {
            continue;
        }
        let is_non_list_single_line = node
            .downcast::<Element>()
            .is_some_and(|element| element.is_non_list_single_line_container());
        let is_dd_dt = node.downcast::<Element>().is_some_and(|element| {
            *element.local_name() == local_name!("dd") || *element.local_name() == local_name!("dt")
        });
        let allowed_child_of_p = is_allowed_child(
            NodeOrString::Node(UnrootedDom::from_ref(&*node, cx.no_gc())),
            NodeOrString::String("p".to_owned()),
        );
        if !(is_non_list_single_line || allowed_child_of_p || is_dd_dt) {
            continue;
        }
        if has_prohibited_paragraph_child_descendant(&node) {
            continue;
        }
        node_list.push(node);
    }

    // Step 7. Record the values of node list, and let values be the result.
    let values = record_the_values(cx, node_list.clone());

    // Step 8. For each node in node list, while node is the descendant of an
    // editable HTML element in the same editing host, whose local name is a
    // formattable block name, and which is not the ancestor of a prohibited
    // paragraph child, split the parent of the one-node list consisting of
    // node.
    for node in &node_list {
        loop {
            let qualifies = node
                .inclusive_ancestors(ShadowIncluding::No)
                .skip(1)
                .any(|ancestor| {
                    ancestor.is_editable(cx) &&
                        ancestor.same_editing_host(node) &&
                        is_formattable_block_element(&ancestor) &&
                        !has_prohibited_paragraph_child_descendant(&ancestor)
                });
            if !qualifies {
                break;
            }
            split_the_parent(cx, &[&**node]);
        }
    }

    // Step 9. Restore the values from values.
    restore_the_values(cx, values);

    // Step 10. While node list is not empty:
    let mut node_list: VecDeque<DomRoot<Node>> = node_list.into();
    while !node_list.is_empty() {
        let first = node_list.front().expect("checked non-empty").clone();
        let mut sublist: VecDeque<DomRoot<Node>> = VecDeque::new();

        if first.is_single_line_container() {
            // Step 10.1. If the first member of node list is a single-line
            // container: let sublist be the children of the first member of
            // node list.
            sublist = first.children().collect();

            // Step 10.2. Record the values of sublist, and let values be the
            // result.
            let values = record_the_values(cx, sublist.iter().cloned().collect());

            // Step 10.3. Remove the first member of node list from its
            // parent, preserving its descendants.
            first.remove_preserving_its_descendants(cx);

            // Step 10.4. Restore the values from values.
            restore_the_values(cx, values);

            // Step 10.5. Remove the first member from node list.
            node_list.pop_front();
        } else {
            // Step 10.6. Otherwise: let sublist be an empty list of nodes;
            // remove the first member of node list and append it to sublist.
            if let Some(first) = node_list.pop_front() {
                sublist.push_back(first);
            }

            // Step 10.7. While node list is not empty, and the first member
            // of node list is the nextSibling of the last member of sublist,
            // and the first member of node list is not a single-line
            // container, and the last member of sublist is not a br, remove
            // the first member of node list and append it to sublist.
            while let (Some(front), Some(last)) = (node_list.front(), sublist.back()) {
                let is_next_sibling = last
                    .GetNextSibling()
                    .is_some_and(|next| &*next == &**front);
                if !is_next_sibling ||
                    front.is_single_line_container() ||
                    last.is::<HTMLBRElement>()
                {
                    break;
                }
                let node = node_list.pop_front().expect("checked non-empty");
                sublist.push_back(node);
            }
        }

        // Step 10.8. Wrap sublist. If value is "div" or "p", sibling criteria
        // returns false; otherwise it returns true for an HTML element with
        // local name value and no attributes, and false otherwise. New parent
        // instructions return the result of running createElement(value) on
        // the context object. Then fix disallowed ancestors of the result.
        let value_string = value.clone();
        let is_div_or_p = value == "div" || value == "p";
        let wrapped = wrap_node_list(
            cx,
            sublist,
            move |_cx, sibling| {
                if is_div_or_p {
                    return false;
                }
                let Some(element) = sibling.downcast::<Element>() else {
                    return false;
                };
                element.is_html_element() &&
                    &**element.local_name() == value_string &&
                    !element.HasAttributes()
            },
            {
                let value_string = value.clone();
                move |cx| {
                    let element = document.create_element(cx, &value_string);
                    Some(DomRoot::upcast(element))
                }
            },
        );
        if let Some(wrapped) = wrapped {
            wrapped.fix_disallowed_ancestors(cx, document);
        }
    }

    // Step 11. Return true.
    true
}

/// Shared helper for the formatBlock indeterminacy and value queries: the
/// visible editable childless nodes contained in the block-extended active
/// range.
fn visible_editable_childless_contained_nodes(
    cx: &mut JSContext,
    selection: &Selection,
    document: &Document,
) -> Vec<DomRoot<Node>> {
    let Some(active_range) = selection.active_range(cx) else {
        return vec![];
    };
    let new_range = active_range.block_extend(cx, document);
    let mut nodes = vec![];
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if node.is_visible(cx) && node.is_editable(cx) && !node.HasChildNodes() {
            nodes.push(node);
        }
    }
    nodes
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-formatblock-command>
/// Climb from a childless node to the nearest formattable block ancestor per
/// the query algorithms.
fn climb_to_formattable_block(node: &Node, cx: &mut JSContext) -> DomRoot<Node> {
    let mut node = DomRoot::from_ref(node);
    loop {
        let Some(parent) = node.GetParentNode() else {
            break;
        };
        if !(parent.is_editable(cx) &&
            node.same_editing_host(&parent) &&
            !is_formattable_block_element(&node))
        {
            break;
        }
        node = DomRoot::from_ref(&*parent);
    }
    node
}

pub(crate) fn formatblock_indeterminate(
    cx: &mut JSContext,
    selection: &Selection,
    document: &Document,
) -> bool {
    // > If the active range is null, return false.
    let nodes = visible_editable_childless_contained_nodes(cx, selection, document);

    // > If node list is empty, return false.
    if nodes.is_empty() {
        return false;
    }

    // > Let type be null. For each node in node list: while node's parent is
    // > editable and in the same editing host as node, and node is not an
    // > HTML element whose local name is a formattable block name, set node
    // > to its parent. Let current type be the empty string. If node is an
    // > editable HTML element whose local name is a formattable block name,
    // > and node is not the ancestor of a prohibited paragraph child, set
    // > current type to node's local name. If type is null, set type to
    // > current type. Otherwise, if type does not equal current type, return
    // > true.
    let mut type_: Option<String> = None;
    for node in nodes {
        let node = climb_to_formattable_block(&node, cx);
        let mut current_type = String::new();
        if node.is_editable(cx) &&
            is_formattable_block_element(&node) &&
            !has_prohibited_paragraph_child_descendant(&node)
        {
            if let Some(element) = node.downcast::<Element>() {
                current_type = element.local_name().to_string();
            }
        }
        match &type_ {
            None => type_ = Some(current_type),
            Some(t) if *t != current_type => return true,
            _ => {},
        }
    }

    // > Return false.
    false
}

pub(crate) fn formatblock_value(
    cx: &mut JSContext,
    selection: &Selection,
    document: &Document,
) -> DOMString {
    // > Let node be the first visible editable node that is contained in new
    // > range and has no children. If there is no such node, return the empty
    // > string.
    let nodes = visible_editable_childless_contained_nodes(cx, selection, document);
    let Some(node) = nodes.first() else {
        return DOMString::new();
    };
    let node = climb_to_formattable_block(node, cx);

    // > If node is an editable HTML element whose local name is a formattable
    // > block name, and node is not the ancestor of a prohibited paragraph
    // > child, return node's local name, converted to ASCII lowercase.
    if node.is_editable(cx) &&
        is_formattable_block_element(&node) &&
        !has_prohibited_paragraph_child_descendant(&node)
    {
        if let Some(element) = node.downcast::<Element>() {
            return DOMString::from(element.local_name().to_string().to_ascii_lowercase());
        }
    }

    // > Return the empty string.
    DOMString::new()
}
