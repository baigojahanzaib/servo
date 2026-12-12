/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;

use html5ever::local_name;
use js::context::JSContext;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::inheritance::Castable;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::ElementBinding::ElementMethods;
use crate::dom::bindings::codegen::Bindings::RangeBinding::RangeMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::execcommand::commands::outdent::outdent;
use crate::dom::execcommand::contenteditable::node::{
    NodeOrString, is_allowed_child, move_preserving_ranges, record_the_values, restore_the_values,
    split_the_parent, wrap_node_list,
};
use crate::dom::bindings::root::UnrootedDom;
use crate::dom::html::htmlbrelement::HTMLBRElement;
use crate::dom::html::htmlelement::HTMLElement;
use crate::dom::node::Node;
use crate::dom::selection::Selection;
use crate::dom::text::Text;

fn is_ol_or_ul(node: &Node) -> bool {
    node.downcast::<Element>().is_some_and(|element| {
        element.is_html_element() &&
            (*element.local_name() == local_name!("ol") || *element.local_name() == local_name!("ul"))
    })
}

fn is_html_element_named(node: &Node, name: &str) -> bool {
    node.downcast::<Element>().is_some_and(|element| {
        element.is_html_element() && &**element.local_name() == name
    })
}

fn is_li(node: &Node) -> bool {
    is_html_element_named(node, "li")
}

/// <https://w3c.github.io/editing/docs/execCommand/#normalize-sublists>
fn normalize_sublists(cx: &mut JSContext, document: &Document, item: &Node) {
    // Step 1. If item is not an li or it is not editable or its parent is not
    // editable, abort these steps.
    if !is_li(item) || !item.is_editable(cx) {
        return;
    }
    let Some(parent) = item.GetParentNode() else {
        return;
    };
    if !parent.is_editable(cx) {
        return;
    }

    // Step 2. Let new item be null.
    let mut new_item: Option<DomRoot<Node>> = None;

    // Step 3. While item has an ol or ul child:
    while item.children().any(|child| is_ol_or_ul(&child)) {
        // Step 3.1. Let child be the last child of item.
        let Some(child) = item.GetLastChild() else {
            break;
        };

        let child_is_list = is_ol_or_ul(&child);
        let child_is_whitespace_text = new_item.is_none() &&
            child.downcast::<Text>().is_some_and(|text| {
                text.upcast::<Node>()
                    .GetTextContent()
                    .is_some_and(|content| {
                        content
                            .str()
                            .chars()
                            .all(|c| matches!(c, ' ' | '\t' | '\n' | '\x0c' | '\r'))
                    })
            });

        if child_is_list || child_is_whitespace_text {
            // Step 3.2. If child is an ol or ul, or new item is null and child
            // is a Text node whose data consists of zero or more space
            // characters: set new item to null, insert child into the parent
            // of item immediately following item, preserving ranges.
            new_item = None;
            move_preserving_ranges(cx, &child, |cx| {
                let next = item.GetNextSibling();
                parent.InsertBefore(cx, &child, next.as_deref())
            });
            if child.GetParentNode().as_deref() == Some(item) {
                // The move was skipped as structurally invalid; continuing
                // the loop would spin on the same child forever.
                break;
            }
        } else {
            // Step 3.3. Otherwise: if new item is null, let new item be the
            // result of calling createElement("li") on the ownerDocument of
            // item, then insert new item into the parent of item immediately
            // after item.
            if new_item.is_none() {
                let li = document.create_element(cx, "li");
                let li_node = DomRoot::upcast::<Node>(li);
                let next = item.GetNextSibling();
                let _ = parent.InsertBefore(cx, &li_node, next.as_deref());
                new_item = Some(li_node);
            }

            // Step 3.4. Insert child into new item as its first child,
            // preserving ranges.
            if let Some(ref new_item_node) = new_item {
                let first = new_item_node.GetFirstChild();
                move_preserving_ranges(cx, &child, |cx| {
                    new_item_node.InsertBefore(cx, &child, first.as_deref())
                });
            }
            if child.GetParentNode().as_deref() == Some(item) {
                // The move was skipped as structurally invalid; continuing
                // the loop would spin on the same child forever.
                break;
            }
        }
    }
}

/// <https://w3c.github.io/editing/docs/execCommand/#selection's-list-state>
fn selection_list_state(cx: &mut JSContext, document: &Document, selection: &Selection) -> &'static str {
    // Step 1. If the active range is null, return "none".
    let Some(active_range) = selection.active_range(cx) else {
        return "none";
    };

    // Step 2. Block-extend the active range, and let new range be the result.
    let new_range = active_range.block_extend(cx, document);

    // Step 3. For each node contained in new range, append node to node list
    // if the last member of node list (if any) is not an ancestor of node;
    // node is editable; node is not an indentation element; and node is
    // either an ol or ul, or the child of an ol or ul, or an allowed child
    // of "li".
    let mut node_list: Vec<DomRoot<Node>> = vec![];
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if let Some(last) = node_list.last() &&
            last.is_ancestor_of(&node)
        {
            continue;
        }
        if !node.is_editable(cx) {
            continue;
        }
        if node
            .downcast::<Element>()
            .is_some_and(|element| element.is_indentation_element())
        {
            continue;
        }
        let parent_is_list = node.GetParentNode().is_some_and(|p| is_ol_or_ul(&p));
        let allowed_in_li = is_allowed_child(
            NodeOrString::Node(UnrootedDom::from_ref(&*node, cx.no_gc())),
            NodeOrString::String("li".to_owned()),
        );
        if !(is_ol_or_ul(&node) || parent_is_list || allowed_in_li) {
            continue;
        }
        node_list.push(node);
    }

    // Step 4. If node list is empty, return "none".
    if node_list.is_empty() {
        return "none";
    }

    let has_list_in_subtree = |node: &Node, name: &str| {
        node.traverse_preorder(crate::dom::iterators::ShadowIncluding::No)
            .skip(1)
            .any(|descendant| is_html_element_named(&descendant, name))
    };

    let is_olish = |node: &Node| {
        is_html_element_named(node, "ol") ||
            node.GetParentNode().is_some_and(|p| is_html_element_named(&p, "ol")) ||
            (node.GetParentNode().is_some_and(|p| is_li(&p)) &&
                node.GetParentNode()
                    .and_then(|p| p.GetParentNode())
                    .is_some_and(|gp| is_html_element_named(&gp, "ol")))
    };
    let is_ulish = |node: &Node| {
        is_html_element_named(node, "ul") ||
            node.GetParentNode().is_some_and(|p| is_html_element_named(&p, "ul")) ||
            (node.GetParentNode().is_some_and(|p| is_li(&p)) &&
                node.GetParentNode()
                    .and_then(|p| p.GetParentNode())
                    .is_some_and(|gp| is_html_element_named(&gp, "ul")))
    };

    // Step 5. If every member of node list is either an ol or the child of an
    // ol or the child of an li child of an ol, and none is a ul or an
    // ancestor of a ul, return "ol".
    if node_list.iter().all(|node| is_olish(node)) &&
        !node_list
            .iter()
            .any(|node| is_html_element_named(node, "ul") || has_list_in_subtree(node, "ul"))
    {
        return "ol";
    }

    // Step 6. If every member of node list is either a ul or the child of a
    // ul or the child of an li child of a ul, and none is an ol or an
    // ancestor of an ol, return "ul".
    if node_list.iter().all(|node| is_ulish(node)) &&
        !node_list
            .iter()
            .any(|node| is_html_element_named(node, "ol") || has_list_in_subtree(node, "ol"))
    {
        return "ul";
    }

    let has_ol = node_list.iter().any(|node| {
        is_olish(node) || has_list_in_subtree(node, "ol")
    });
    let has_ul = node_list.iter().any(|node| {
        is_ulish(node) || has_list_in_subtree(node, "ul")
    });

    // Step 7. Mixed cases.
    if has_ol && has_ul {
        return "mixed";
    }
    if has_ol {
        return "mixed ol";
    }
    if has_ul {
        return "mixed ul";
    }
    "none"
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-insertorderedlist-command>
/// (shared implementation: toggle lists)
pub(crate) fn execute_insert_list_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    tag_name: &'static str,
) -> bool {
    toggle_lists(cx, document, selection, tag_name);
    true
}

pub(crate) fn insert_list_indeterminate(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    tag_name: &str,
) -> bool {
    let state = selection_list_state(cx, document, selection);
    state == "mixed" || state == format!("mixed {}", tag_name)
}

pub(crate) fn insert_list_state(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    tag_name: &str,
) -> bool {
    selection_list_state(cx, document, selection) == tag_name
}

/// <https://w3c.github.io/editing/docs/execCommand/#toggle-lists>
fn toggle_lists(cx: &mut JSContext, document: &Document, selection: &Selection, tag_name: &'static str) {
    // Step 1. Let mode be "disable" if the selection's list state is tag
    // name, and "enable" otherwise.
    let mode = if selection_list_state(cx, document, selection) == tag_name {
        "disable"
    } else {
        "enable"
    };

    let Some(range) = selection.active_range(cx) else {
        return;
    };

    // Step 2. Let other tag name be "ol" if tag name is "ul", and "ul" if
    // tag name is "ol".
    let other_tag_name = if tag_name == "ol" { "ul" } else { "ol" };

    // Step 3. Let items be a list of all lis that are ancestor containers of
    // the range's start and/or end node.
    let mut items: Vec<DomRoot<Node>> = vec![];
    // end side first (exclusive of common ancestor), then start side
    let mut ancestor = Some(range.end_container());
    let common = range.CommonAncestorContainer();
    while let Some(node) = ancestor.clone() {
        if &*node == &*common {
            break;
        }
        if is_li(&node) && !items.iter().any(|item| &**item == &*node) {
            items.insert(0, node.clone());
        }
        ancestor = node.GetParentNode();
    }
    let mut ancestor = Some(range.start_container());
    while let Some(node) = ancestor.clone() {
        if is_li(&node) && !items.iter().any(|item| &**item == &*node) {
            items.insert(0, node.clone());
        }
        ancestor = node.GetParentNode();
    }

    // Step 4. For each item in items, normalize sublists of item.
    for item in items {
        normalize_sublists(cx, document, &item);
    }

    // Step 5. Block-extend the range, and let new range be the result.
    let Some(range) = selection.active_range(cx) else {
        return;
    };
    let new_range = range.block_extend(cx, document);

    // Step 6. If mode is "enable", then let lists to convert consist of
    // every editable HTML element with local name other tag name that is
    // contained in new range, and for every list in lists to convert:
    if mode == "enable" {
        let mut lists_to_convert = vec![];
        let mut contained = new_range.contained_nodes_rooted();
        while let Some(node) = contained.next(cx.no_gc()) {
            if node.is_editable(cx) && is_html_element_named(&node, other_tag_name) {
                lists_to_convert.push(node);
            }
        }
        for list in lists_to_convert {
            let prev_is_target = list.GetPreviousSibling().is_some_and(|s| {
                s.is_editable(cx) && is_html_element_named(&s, tag_name)
            });
            let next_is_target = list.GetNextSibling().is_some_and(|s| {
                s.is_editable(cx) && is_html_element_named(&s, tag_name)
            });
            if prev_is_target || next_is_target {
                // If list's previousSibling or nextSibling is an editable
                // HTML element with local name tag name: split the parent of
                // children, wrap children in tag name, with values recorded.
                let children: Vec<DomRoot<Node>> = list.children().collect();
                let values = record_the_values(cx, children.clone());
                let child_refs: Vec<&Node> = children.iter().map(|n| &**n).collect();
                split_the_parent(cx, &child_refs);
                wrap_node_list(
                    cx,
                    children.into(),
                    move |_cx, sibling| is_html_element_named(sibling, tag_name),
                    move |cx| {
                        let element = document.create_element(cx, tag_name);
                        Some(DomRoot::upcast(element))
                    },
                );
                restore_the_values(cx, values);
            } else {
                // Otherwise, set the tag name of list to tag name.
                if let Some(element) = list.downcast::<Element>() {
                    element.set_the_tag_name(cx, tag_name);
                }
            }
        }
    }

    // Step 7. For each node node contained in new range, if node is editable;
    // the last member of node list (if any) is not an ancestor of node; node
    // is not an indentation element; and either node is an ol or ul, or its
    // parent is an ol or ul, or it is an allowed child of "li"; then append
    // node to node list.
    let mut node_list: VecDeque<DomRoot<Node>> = VecDeque::new();
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if !node.is_editable(cx) {
            continue;
        }
        if let Some(last) = node_list.back() &&
            last.is_ancestor_of(&node)
        {
            continue;
        }
        if node
            .downcast::<Element>()
            .is_some_and(|element| element.is_indentation_element())
        {
            continue;
        }
        let parent_is_list = node.GetParentNode().is_some_and(|p| is_ol_or_ul(&p));
        let allowed_in_li = is_allowed_child(
            NodeOrString::Node(UnrootedDom::from_ref(&*node, cx.no_gc())),
            NodeOrString::String("li".to_owned()),
        );
        if !(is_ol_or_ul(&node) || parent_is_list || allowed_in_li) {
            continue;
        }
        node_list.push_back(node);
    }

    // Step 8. If mode is "enable", remove from node list any ol or ul whose
    // parent is not also an ol or ul.
    if mode == "enable" {
        node_list = node_list
            .into_iter()
            .filter(|node| {
                !is_ol_or_ul(node) ||
                    node.GetParentNode().is_some_and(|p| is_ol_or_ul(&p))
            })
            .collect();
    }

    if mode == "disable" {
        // Step 9. If mode is "disable", then while node list is not empty:
        while !node_list.is_empty() {
            // Let sublist be an empty list of nodes. Remove the first member
            // from node list and append it to sublist.
            let mut sublist: Vec<DomRoot<Node>> = vec![];
            if let Some(first) = node_list.pop_front() {
                sublist.push(first);
            }

            // If the first member of sublist is an HTML element with local
            // name tag name, outdent it and continue this loop from the
            // beginning.
            if is_html_element_named(&sublist[0], tag_name) {
                outdent(cx, document, &sublist[0]);
                continue;
            }

            // While node list is not empty, and the first member of node
            // list is the nextSibling of the last member of sublist and is
            // not an HTML element with local name tag name, remove the first
            // member from node list and append it to sublist.
            while let (Some(front), Some(last)) = (node_list.front(), sublist.last()) {
                let is_next = last
                    .GetNextSibling()
                    .is_some_and(|next| &*next == &**front);
                if !is_next || is_html_element_named(front, tag_name) {
                    break;
                }
                let node = node_list.pop_front().expect("checked non-empty");
                sublist.push(node);
            }

            // Record the values of sublist; split the parent of sublist; fix
            // disallowed ancestors of each member; restore the values.
            let values = record_the_values(cx, sublist.clone());
            let sublist_refs: Vec<&Node> = sublist.iter().map(|n| &**n).collect();
            split_the_parent(cx, &sublist_refs);
            for node in &sublist {
                node.fix_disallowed_ancestors(cx, document);
            }
            restore_the_values(cx, values);
        }
    } else {
        // Step 10. Otherwise, while node list is not empty:
        while !node_list.is_empty() {
            // Let sublist be an empty list of nodes.
            let mut sublist: Vec<DomRoot<Node>> = vec![];

            // While either sublist is empty, or node list is not empty and
            // its first member is the nextSibling of sublist's last member:
            loop {
                if !sublist.is_empty() {
                    let contiguous = match (node_list.front(), sublist.last()) {
                        (Some(front), Some(last)) => last
                            .GetNextSibling()
                            .is_some_and(|next| &*next == &**front),
                        _ => false,
                    };
                    if !contiguous {
                        break;
                    }
                }
                let Some(front) = node_list.front().cloned() else {
                    break;
                };

                if is_html_element_named(&front, "p") || is_html_element_named(&front, "div") {
                    // If node list's first member is a p or div, set the tag
                    // name of node list's first member to "li", and append
                    // the result to sublist. Remove the first member from
                    // node list.
                    if let Some(element) = front.downcast::<Element>() {
                        element.set_the_tag_name(cx, "li");
                    }
                    sublist.push(front);
                    node_list.pop_front();
                } else if is_li(&front) || is_ol_or_ul(&front) {
                    // Otherwise, if the first member of node list is an li or
                    // ol or ul, remove it from node list and append it to
                    // sublist.
                    sublist.push(front);
                    node_list.pop_front();
                } else {
                    // Otherwise: gather inline nodes to wrap in an li.
                    let mut nodes_to_wrap: VecDeque<DomRoot<Node>> = VecDeque::new();
                    loop {
                        if !nodes_to_wrap.is_empty() {
                            let contiguous = match (node_list.front(), nodes_to_wrap.back()) {
                                (Some(front), Some(last)) => {
                                    last.GetNextSibling()
                                        .is_some_and(|next| &*next == &**front) &&
                                        front.is_inline_node(cx) &&
                                        last.is_inline_node(cx) &&
                                        !last.is::<HTMLBRElement>()
                                },
                                _ => false,
                            };
                            if !contiguous {
                                break;
                            }
                        }
                        let Some(front) = node_list.pop_front() else {
                            break;
                        };
                        nodes_to_wrap.push_back(front);
                    }

                    // Wrap nodes to wrap, with new parent instructions
                    // returning the result of calling createElement("li") on
                    // the context object. Append the result to sublist.
                    if let Some(wrapped) = wrap_node_list(
                        cx,
                        nodes_to_wrap,
                        |_cx, _sibling| false,
                        move |cx| {
                            let element = document.create_element(cx, "li");
                            Some(DomRoot::upcast(element))
                        },
                    ) {
                        sublist.push(wrapped);
                    }
                }
            }

            if sublist.is_empty() {
                continue;
            }

            // If sublist's first member's parent is an HTML element with
            // local name tag name, or if every member of sublist is an ol or
            // ul, continue this loop from the beginning.
            let first_parent_is_target = sublist[0]
                .GetParentNode()
                .is_some_and(|p| is_html_element_named(&p, tag_name));
            if first_parent_is_target || sublist.iter().all(|node| is_ol_or_ul(node)) {
                continue;
            }

            // If sublist's first member's parent is an HTML element with
            // local name other tag name:
            let first_parent_is_other = sublist[0]
                .GetParentNode()
                .is_some_and(|p| is_html_element_named(&p, other_tag_name));
            if first_parent_is_other {
                // Record values, split parent, wrap in tag name, restore.
                let values = record_the_values(cx, sublist.clone());
                let sublist_refs: Vec<&Node> = sublist.iter().map(|n| &**n).collect();
                split_the_parent(cx, &sublist_refs);
                wrap_node_list(
                    cx,
                    sublist.into(),
                    move |_cx, sibling| is_html_element_named(sibling, tag_name),
                    move |cx| {
                        let element = document.create_element(cx, tag_name);
                        Some(DomRoot::upcast(element))
                    },
                );
                restore_the_values(cx, values);
                continue;
            }

            // Wrap sublist with merge-into-previous new parent instructions,
            // then fix disallowed ancestors of the result.
            let first_member = sublist.first().cloned();
            let wrapped = wrap_node_list(
                cx,
                sublist.into(),
                move |_cx, sibling| is_html_element_named(sibling, tag_name),
                move |cx| {
                    // If sublist's first member's parent is not an editable
                    // simple indentation element, or its previousSibling is
                    // not an editable HTML element with local name tag name,
                    // call createElement(tag name) and return the result.
                    let first = first_member.as_ref().expect("sublist non-empty");
                    let parent = first.GetParentNode();
                    let parent_is_simple_indentation = parent.as_ref().is_some_and(|p| {
                        p.is_editable(cx) &&
                            p.downcast::<Element>()
                                .is_some_and(|element| element.is_simple_indentation_element())
                    });
                    let parent_prev = parent.as_ref().and_then(|p| p.GetPreviousSibling());
                    let prev_is_target_list = parent_prev.as_ref().is_some_and(|prev| {
                        prev.is_editable(cx) && is_html_element_named(prev, tag_name)
                    });
                    if !parent_is_simple_indentation || !prev_is_target_list {
                        let element = document.create_element(cx, tag_name);
                        return Some(DomRoot::upcast(element));
                    }

                    // Let list be sublist's first member's parent's
                    // previousSibling. Normalize sublists of list's
                    // lastChild.
                    let list = parent_prev.expect("checked above");
                    if let Some(last_child) = list.GetLastChild() {
                        normalize_sublists(cx, document, &last_child);
                    }

                    // If list's lastChild is not an editable HTML element
                    // with local name tag name, call createElement(tag name)
                    // and append the result as the last child of list.
                    let last_child_is_target = list.GetLastChild().is_some_and(|lc| {
                        lc.is_editable(cx) && is_html_element_named(&lc, tag_name)
                    });
                    if !last_child_is_target {
                        let element = document.create_element(cx, tag_name);
                        let node = DomRoot::upcast::<Node>(element);
                        let _ = list.AppendChild(cx, &node);
                    }

                    // Return the last child of list.
                    list.GetLastChild()
                },
            );
            if let Some(wrapped) = wrapped {
                wrapped.fix_disallowed_ancestors(cx, document);
            }
        }
    }
}
