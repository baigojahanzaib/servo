/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;

use html5ever::local_name;
use js::context::JSContext;
use script_bindings::codegen::GenericBindings::CSSStyleDeclarationBinding::CSSStyleDeclarationMethods;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::dom::UnrootedDom;
use script_bindings::inheritance::Castable;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::ElementBinding::ElementMethods;
use crate::dom::bindings::codegen::Bindings::NamedNodeMapBinding::NamedNodeMapMethods;
use crate::dom::bindings::codegen::Bindings::HTMLElementBinding::HTMLElementMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::css::cssstyledeclaration::CSSStyleDeclaration;
use crate::dom::document::Document;
use crate::dom::element::Element;
use crate::dom::execcommand::contenteditable::node::{NodeOrString, is_allowed_child, wrap_node_list};
use crate::dom::html::htmlelement::HTMLElement;
use crate::dom::node::Node;
use crate::dom::selection::Selection;

/// <https://w3c.github.io/editing/docs/execCommand/#alignment-value>
///
/// This is basically like the resolved value of text-align, except it only
/// evaluates to center/justify/left/right and it ignores inline elements,
/// whose alignment is governed by their nearest block ancestor.
pub(crate) fn alignment_value(cx: &mut JSContext, node: &Node) -> DOMString {
    use style::values::specified::TextAlignKeyword;
    use style::values::specified::box_::{DirectionProperty, DisplayOutside};

    // Step 1. While node is neither null nor an Element, or it is an Element
    // but its "display" property has resolved value "inline" or "none", set
    // node to its parent.
    let mut current = Some(DomRoot::from_ref(node));
    while let Some(node) = current.clone() {
        let Some(element) = node.downcast::<Element>() else {
            current = node.GetParentNode();
            continue;
        };
        if element.resolved_display_value(cx) == Some(DisplayOutside::Inline) ||
            element.resolved_display_is_none(cx)
        {
            current = node.GetParentNode();
            continue;
        }
        break;
    }

    // Step 2. If node is not an Element, return "left".
    let Some(node) = current else {
        return DOMString::from_static("left");
    };
    let Some(element) = node.downcast::<Element>() else {
        return DOMString::from_static("left");
    };

    let Some(style) = element.style(cx) else {
        return DOMString::from_static("left");
    };
    let direction_is_rtl =
        style.get_inherited_box().direction == DirectionProperty::Rtl;
    match style.get_inherited_text().text_align {
        // Step 3. If node's "text-align" property has resolved value "start",
        // return "left" if the directionality of node is "ltr", "right" if
        // it is "rtl".
        TextAlignKeyword::Start => {
            if direction_is_rtl {
                DOMString::from_static("right")
            } else {
                DOMString::from_static("left")
            }
        },
        // Step 4. If node's "text-align" property has resolved value "end",
        // return "right" if the directionality of node is "ltr", "left" if it
        // is "rtl".
        TextAlignKeyword::End => {
            if direction_is_rtl {
                DOMString::from_static("left")
            } else {
                DOMString::from_static("right")
            }
        },
        // Step 5. If node's "text-align" property has resolved value "center",
        // "justify", "left", or "right", return that value.
        TextAlignKeyword::Center | TextAlignKeyword::MozCenter => {
            DOMString::from_static("center")
        },
        TextAlignKeyword::Justify => DOMString::from_static("justify"),
        TextAlignKeyword::Left | TextAlignKeyword::MozLeft => DOMString::from_static("left"),
        TextAlignKeyword::Right | TextAlignKeyword::MozRight => DOMString::from_static("right"),
        // Step 6. Return "left".
        _ => DOMString::from_static("left"),
    }
}

/// The visible editable nodes without children that are contained in the
/// block-extended active range — the node set the justify state, value and
/// indeterminacy queries are defined over.
fn visible_editable_childless_contained_nodes(
    cx: &mut JSContext,
    selection: &Selection,
) -> Vec<DomRoot<Node>> {
    let Some(active_range) = selection.active_range(cx) else {
        return vec![];
    };
    let document = active_range.start_container().owner_doc();
    let new_range = active_range.block_extend(cx, &document);
    let mut result = vec![];
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if node.is_editable(cx) && node.is_visible(cx) && !node.HasChildNodes() {
            result.push(node);
        }
    }
    result
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-justifycenter-command>
/// (shared by all four justify commands, parameterized by alignment)
pub(crate) fn execute_justify_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    alignment: &str,
) -> bool {
    justify_the_selection(cx, document, selection, alignment);
    true
}

/// <https://w3c.github.io/editing/docs/execCommand/#justify-the-selection>
fn justify_the_selection(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    alignment: &str,
) {
    // Step 1. Block-extend the active range, and let new range be the result.
    let Some(active_range) = selection.active_range(cx) else {
        return;
    };
    let new_range = active_range.block_extend(cx, document);

    // Step 2. Let element list be a list of all editable Elements contained
    // in new range that either has an attribute in the HTML namespace whose
    // local name is "align", or has a style attribute that sets "text-align",
    // or is a center.
    let mut element_list: Vec<DomRoot<Element>> = vec![];
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if !node.is_editable(cx) {
            continue;
        }
        let Some(element) = node.downcast::<Element>().map(DomRoot::from_ref) else {
            continue;
        };
        let has_align = element.has_attribute(&local_name!("align"));
        let is_center = *element.local_name() == local_name!("center");
        let has_text_align = element
            .downcast::<HTMLElement>()
            .is_some_and(|html_element| {
                !html_element
                    .Style(cx)
                    .upcast::<CSSStyleDeclaration>()
                    .GetPropertyValue(cx, DOMString::from_static("text-align"))
                    .is_empty()
            });
        if has_align || is_center || has_text_align {
            element_list.push(element);
        }
    }

    // Step 3. For each element in element list:
    for element in element_list {
        // Step 3.1. If element has an attribute in the HTML namespace whose
        // local name is "align", remove that attribute.
        if element.has_attribute(&local_name!("align")) {
            element.remove_attribute_by_name(cx, &local_name!("align"));
        }

        // Step 3.2. Unset the CSS property "text-align" on element, if it's
        // set by a style attribute.
        if let Some(html_element) = element.downcast::<HTMLElement>() {
            let _ = html_element
                .Style(cx)
                .upcast::<CSSStyleDeclaration>()
                .RemoveProperty(cx, DOMString::from_static("text-align"));
        }

        // Step 3.3. If element is a div or span or center with no attributes,
        // remove it, preserving its descendants.
        let is_div_span_center = *element.local_name() == local_name!("div") ||
            *element.local_name() == local_name!("span") ||
            *element.local_name() == local_name!("center");
        if is_div_span_center && !element.HasAttributes() {
            element
                .upcast::<Node>()
                .remove_preserving_its_descendants(cx);
            continue;
        }

        // Step 3.4. If element is a center with one or more attributes, set
        // the tag name of element to "div".
        if *element.local_name() == local_name!("center") {
            element.set_the_tag_name(cx, "div");
        }
    }

    // Step 4. Block-extend the active range, and let new range be the result.
    let Some(active_range) = selection.active_range(cx) else {
        return;
    };
    let new_range = active_range.block_extend(cx, document);

    // Step 5. Let node list be a list of nodes, initially empty.
    // Step 6. For each node node contained in new range, append node to node
    // list if the last member of node list (if any) is not an ancestor of
    // node; node is editable; node is an allowed child of "div"; and node's
    // alignment value is not alignment.
    let mut node_list: VecDeque<DomRoot<Node>> = VecDeque::new();
    let mut contained = new_range.contained_nodes_rooted();
    while let Some(node) = contained.next(cx.no_gc()) {
        if let Some(last) = node_list.back() &&
            last.is_ancestor_of(&node)
        {
            continue;
        }
        if !node.is_editable(cx) {
            continue;
        }
        if !is_allowed_child(
            NodeOrString::Node(UnrootedDom::from_ref(&*node, cx.no_gc())),
            NodeOrString::String("div".to_owned()),
        ) {
            continue;
        }
        if &*alignment_value(cx, &node).str() == alignment {
            continue;
        }
        node_list.push_back(node);
    }

    // Step 7. While node list is not empty:
    while !node_list.is_empty() {
        // Step 7.1. Let sublist be a list of nodes, initially empty.
        // Step 7.2. Remove the first member of node list and append it to
        // sublist.
        let mut sublist: VecDeque<DomRoot<Node>> = VecDeque::new();
        if let Some(first) = node_list.pop_front() {
            sublist.push_back(first);
        }

        // Step 7.3. While node list is not empty, and the first member of
        // node list is the nextSibling of the last member of sublist, remove
        // the first member of node list and append it to sublist.
        while let (Some(first), Some(last)) = (node_list.front(), sublist.back()) {
            let is_next_sibling = last
                .GetNextSibling()
                .is_some_and(|next| &*next == &**first);
            if !is_next_sibling {
                break;
            }
            let node = node_list.pop_front().expect("checked non-empty");
            sublist.push_back(node);
        }

        // Step 7.4. Wrap sublist. Sibling criteria returns true for any div
        // that has one or both of the following two attributes and no other
        // attributes, and false otherwise: an align attribute whose value is
        // an ASCII case-insensitive match for alignment; or a style attribute
        // which sets exactly one CSS property, which is "text-align", set to
        // alignment. New parent instructions are to call createElement("div")
        // on the context object, then set its CSS property "text-align" to
        // alignment and return the result.
        let alignment_string = alignment.to_string();
        wrap_node_list(
            cx,
            sublist,
            {
                let alignment_string = alignment_string.clone();
                move |cx, sibling| {
                    let Some(element) = sibling.downcast::<Element>() else {
                        return false;
                    };
                    if *element.local_name() != local_name!("div") {
                        return false;
                    }
                    let has_align = element.has_attribute(&local_name!("align"));
                    let has_style = element.has_attribute(&local_name!("style"));
                    let attribute_count = element.Attributes(cx).Length() as usize;
                    if attribute_count !=
                        (has_align as usize) + (has_style as usize)
                    {
                        return false;
                    }
                    let align_matches = has_align &&
                        element
                            .get_string_attribute(&local_name!("align"))
                            .str()
                            .eq_ignore_ascii_case(&alignment_string);
                    let style_matches = has_style &&
                        element
                            .downcast::<HTMLElement>()
                            .is_some_and(|html_element| {
                                let style = html_element.Style(cx);
                                let style = style.upcast::<CSSStyleDeclaration>();
                                style.Length(cx.no_gc()) == 1 &&
                                    &*style
                                        .GetPropertyValue(cx, DOMString::from_static("text-align"))
                                        .str() ==
                                        alignment_string
                            });
                    align_matches || style_matches
                }
            },
            {
                let alignment_string = alignment_string.clone();
                move |cx| {
                    let new_parent = document.create_element(cx, "div");
                    let Some(html_element) = new_parent.downcast::<HTMLElement>() else {
                        return None;
                    };
                    let _ = html_element
                        .Style(cx)
                        .upcast::<CSSStyleDeclaration>()
                        .SetProperty(
                            cx,
                            DOMString::from_static("text-align"),
                            DOMString::from(alignment_string.clone()),
                            DOMString::new(),
                        );
                    Some(DomRoot::upcast(new_parent))
                }
            },
        );
    }
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-justifycenter-command>
/// State query, shared by all four justify commands.
pub(crate) fn justify_state(cx: &mut JSContext, selection: &Selection, alignment: &str) -> bool {
    // > Return true if there is at least one visible editable node that is
    // > contained in the [block-extended] result and has no children, and all
    // > such nodes have alignment value alignment. Otherwise return false.
    let nodes = visible_editable_childless_contained_nodes(cx, selection);
    !nodes.is_empty() &&
        nodes
            .iter()
            .all(|node| &*alignment_value(cx, node).str() == alignment)
}

/// Indeterminacy query, shared by all four justify commands.
pub(crate) fn justify_indeterminate(
    cx: &mut JSContext,
    selection: &Selection,
    alignment: &str,
) -> bool {
    // > Return true if among visible editable nodes that are contained in the
    // > result and have no children, at least one has alignment value
    // > alignment and at least one does not. Otherwise return false.
    let nodes = visible_editable_childless_contained_nodes(cx, selection);
    let matching = nodes
        .iter()
        .filter(|node| &*alignment_value(cx, node).str() == alignment)
        .count();
    matching >= 1 && matching < nodes.len()
}

/// Value query, shared by all four justify commands.
pub(crate) fn justify_value(cx: &mut JSContext, selection: &Selection) -> DOMString {
    // > Return the alignment value of the first visible editable node that is
    // > contained in the result and has no children. If there is no such
    // > node, return "left".
    visible_editable_childless_contained_nodes(cx, selection)
        .first()
        .map(|node| alignment_value(cx, node))
        .unwrap_or_else(|| DOMString::from_static("left"))
}
