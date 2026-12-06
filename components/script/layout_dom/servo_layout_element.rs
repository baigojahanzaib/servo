/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#![expect(unsafe_code)]
#![deny(missing_docs)]

use std::cmp::Ordering;
use std::fmt;
use std::hash::Hash;

use html5ever::{LocalName, Namespace, local_name, ns};
use layout_api::{
    AccessibilityDocumentSelection, AccessibilityDocumentSelectionEndpoint, LayoutDataTrait,
    LayoutElement, LayoutNode, LayoutNodeType, PseudoElementChain, StyleData,
};
use servo_arc::Arc;
use servo_base::text::{AssumeUnder4GB, RangeAny, Utf16CodeUnits, Utf32CodeUnits};
use style::attr::AttrValue;
use style::context::SharedStyleContext;
use style::dom::OpaqueNode;
use style::data::{ElementDataMut, ElementDataRef};
use style::properties::ComputedValues;
use style::selector_parser::{PseudoElement, PseudoElementCascadeType};
use style::stylist::RuleInclusion;
use stylo_dom::ElementState;

use crate::dom::bindings::root::{LayoutDom, ToLayout};
use crate::dom::element::Element;
use crate::dom::html::form_controls::htmlinputelement::HTMLInputElement;
use crate::dom::html::form_controls::htmloptionelement::HTMLOptionElement;
use crate::dom::html::form_controls::htmltextareaelement::HTMLTextAreaElement;
use crate::dom::node::{Node, NodeFlags};
use crate::layout_dom::{
    ServoDangerousStyleElement, ServoDangerousStyleShadowRoot, ServoLayoutDomTypeBundle,
    ServoLayoutNode,
};


fn layout_node_is_within(node: LayoutDom<'_, Node>, ancestor: LayoutDom<'_, Node>) -> bool {
    let mut current = Some(node);
    while let Some(candidate) = current {
        if candidate == ancestor {
            return true;
        }
        current = candidate.parent_node_ref();
    }
    false
}

fn is_editable_line_break(node: LayoutDom<'_, Node>) -> bool {
    let node = ServoLayoutNode::from(node);
    node.as_element()
        .is_some_and(|element| element.local_name() == &local_name!("br")) &&
        node.is_editable_or_editing_host()
}

fn is_editable_embedded_object(node: LayoutDom<'_, Node>) -> bool {
    let node = ServoLayoutNode::from(node);
    node.is_editable_or_editing_host() &&
        node
            .as_element()
            .is_some_and(|element| element.is_replaced_text_emission_element_for_layout())
}

fn first_text_node_in_subtree(node: LayoutDom<'_, Node>) -> Option<LayoutDom<'_, Node>> {
    if node.is_text_node_for_layout() ||
        is_editable_line_break(node) ||
        is_editable_embedded_object(node)
    {
        return Some(node);
    }
    let mut child = node.first_child_ref();
    while let Some(current) = child {
        if let Some(found) = first_text_node_in_subtree(current) {
            return Some(found);
        }
        child = current.next_sibling_ref();
    }
    None
}

fn last_text_node_in_subtree(node: LayoutDom<'_, Node>) -> Option<LayoutDom<'_, Node>> {
    if node.is_text_node_for_layout() ||
        is_editable_line_break(node) ||
        is_editable_embedded_object(node)
    {
        return Some(node);
    }
    let mut child = node.last_child_ref();
    while let Some(current) = child {
        if let Some(found) = last_text_node_in_subtree(current) {
            return Some(found);
        }
        child = current.prev_sibling_ref();
    }
    None
}

fn transformed_text_selection_offset(
    node: LayoutDom<'_, Node>,
    dom_offset: Utf32CodeUnits,
) -> Utf32CodeUnits {
    node.layout_data()
        .and_then(|layout_data| {
            layout_data.map_dom_offset_to_transformed_text_offset(dom_offset)
        })
        .unwrap_or(dom_offset)
}

fn text_selection_endpoint(
    node: LayoutDom<'_, Node>,
    utf16_offset: u32,
) -> Option<AccessibilityDocumentSelectionEndpoint> {
    if is_editable_line_break(node) {
        return Some(AccessibilityDocumentSelectionEndpoint {
            node: node.opaque(),
            offset: Utf32CodeUnits(utf16_offset.min(1)),
        });
    }
    if is_editable_embedded_object(node) {
        return Some(AccessibilityDocumentSelectionEndpoint {
            node: node.opaque(),
            offset: Utf32CodeUnits(utf16_offset.min(1)),
        });
    }
    if !node.is_text_node_for_layout() {
        return None;
    }
    let text = node.text_content();
    let dom_offset = Utf16CodeUnits(utf16_offset).to_utf32_code_units_in(&text);
    Some(AccessibilityDocumentSelectionEndpoint {
        node: node.opaque(),
        offset: transformed_text_selection_offset(node, dom_offset),
    })
}

fn text_selection_endpoint_at_text_end(
    node: LayoutDom<'_, Node>,
) -> Option<AccessibilityDocumentSelectionEndpoint> {
    if is_editable_line_break(node) || is_editable_embedded_object(node) {
        return Some(AccessibilityDocumentSelectionEndpoint {
            node: node.opaque(),
            offset: Utf32CodeUnits(1),
        });
    }
    if !node.is_text_node_for_layout() {
        return None;
    }
    let text = node.text_content();
    let dom_offset = Utf32CodeUnits::length_of(AssumeUnder4GB, &text);
    Some(AccessibilityDocumentSelectionEndpoint {
        node: node.opaque(),
        offset: transformed_text_selection_offset(node, dom_offset),
    })
}

fn layout_child_index(node: LayoutDom<'_, Node>) -> u32 {
    let mut index = 0;
    let mut sibling = node.prev_sibling_ref();
    while let Some(current) = sibling {
        index += 1;
        sibling = current.prev_sibling_ref();
    }
    index
}

fn layout_child_count(node: LayoutDom<'_, Node>) -> u32 {
    let mut count = 0;
    let mut child = node.first_child_ref();
    while let Some(current) = child {
        count += 1;
        child = current.next_sibling_ref();
    }
    count
}

fn layout_node_path(node: LayoutDom<'_, Node>) -> Vec<LayoutDom<'_, Node>> {
    let mut path = vec![node];
    let mut current = node.parent_node_ref();
    while let Some(parent) = current {
        path.push(parent);
        current = parent.parent_node_ref();
    }
    path.reverse();
    path
}

/// Compare two light-DOM boundary points in tree order. This is the ordering needed
/// to clamp a document selection to the part intersecting an editing host; it is not
/// a general flat-tree comparison.
fn compare_layout_boundaries(
    a_container: LayoutDom<'_, Node>,
    a_offset: u32,
    b_container: LayoutDom<'_, Node>,
    b_offset: u32,
) -> Ordering {
    if a_container == b_container {
        return a_offset.cmp(&b_offset);
    }

    let a_path = layout_node_path(a_container);
    let b_path = layout_node_path(b_container);
    let common_len = a_path
        .iter()
        .zip(b_path.iter())
        .take_while(|(a, b)| a == b)
        .count();

    if common_len == a_path.len() {
        let child = b_path[common_len];
        return if a_offset <= layout_child_index(child) {
            Ordering::Less
        } else {
            Ordering::Greater
        };
    }
    if common_len == b_path.len() {
        let child = a_path[common_len];
        return if b_offset <= layout_child_index(child) {
            Ordering::Greater
        } else {
            Ordering::Less
        };
    }

    layout_child_index(a_path[common_len]).cmp(&layout_child_index(b_path[common_len]))
}

fn selection_intersects_host(
    host: LayoutDom<'_, Node>,
    start_container: LayoutDom<'_, Node>,
    start_offset: u32,
    end_container: LayoutDom<'_, Node>,
    end_offset: u32,
) -> bool {
    if layout_node_is_within(start_container, host) ||
        layout_node_is_within(end_container, host)
    {
        return true;
    }
    let Some(parent) = host.parent_node_ref() else {
        return true;
    };
    let host_index = layout_child_index(host);
    compare_layout_boundaries(start_container, start_offset, parent, host_index + 1) ==
        Ordering::Less &&
        compare_layout_boundaries(end_container, end_offset, parent, host_index) ==
            Ordering::Greater
}

fn resolve_document_selection_endpoint(
    host: LayoutDom<'_, Node>,
    mut container: LayoutDom<'_, Node>,
    mut offset: u32,
) -> Option<AccessibilityDocumentSelectionEndpoint> {
    if let Some(endpoint) = text_selection_endpoint(container, offset) {
        return Some(endpoint);
    }

    // A boundary inside a childless element has no text position of its own.
    // Treat it as the parent child-index boundary occupied by that empty element;
    // nested empty elements likewise collapse to their nearest non-empty ancestor
    // boundary. This preserves the visible insertion position without inventing a
    // text node inside the empty element. Atomic text-position leaves such as
    // editable line breaks and embedded objects are resolved before this rewrite.
    while container != host && container.first_child_ref().is_none() {
        let Some(parent) = container.parent_node_ref() else {
            break;
        };
        offset = layout_child_index(container);
        container = parent;
    }

    let mut child_at_offset = container.first_child_ref();
    for _ in 0..offset {
        child_at_offset = child_at_offset.and_then(|child| child.next_sibling_ref());
    }
    if offset > 0 {
        let mut child_before_offset = container.first_child_ref();
        for _ in 0..offset - 1 {
            child_before_offset = child_before_offset.and_then(|child| child.next_sibling_ref());
        }
        // A child-index boundary after an atomic object has end-of-object affinity even
        // when the following sibling is text. Those positions are visually adjacent, but
        // the object replacement character is the faithful representation of this boundary.
        if let Some(child) = child_before_offset &&
            is_editable_embedded_object(child)
        {
            return text_selection_endpoint_at_text_end(child);
        }
    }

    if let Some(child) = child_at_offset &&
        let Some(text_node) = first_text_node_in_subtree(child)
    {
        return text_selection_endpoint(text_node, 0);
    }

    if offset > 0 {
        let mut child_before_offset = container.first_child_ref();
        for _ in 0..offset - 1 {
            child_before_offset = child_before_offset.and_then(|child| child.next_sibling_ref());
        }
        if let Some(child) = child_before_offset &&
            let Some(text_node) = last_text_node_in_subtree(child)
        {
            return text_selection_endpoint_at_text_end(text_node);
        }
    }

    (container == host).then(|| AccessibilityDocumentSelectionEndpoint {
        node: host.opaque(),
        offset: Utf32CodeUnits(0),
    })
}

fn append_layout_text_content(node: LayoutDom<'_, Node>, text: &mut String) {
    if node.is_text_node_for_layout() {
        text.push_str(&node.text_content());
        return;
    }
    let mut child = node.first_child_ref();
    while let Some(current) = child {
        append_layout_text_content(current, text);
        child = current.next_sibling_ref();
    }
}

fn normalized_layout_text_content(node: LayoutDom<'_, Node>) -> String {
    let mut text = String::new();
    append_layout_text_content(node, &mut text);
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn document_root_for_layout(
    mut node: LayoutDom<'_, Node>,
) -> LayoutDom<'_, Node> {
    while let Some(parent) = node.parent_node_ref() {
        node = parent;
    }
    node
}

fn find_layout_element_by_id<'dom>(
    node: LayoutDom<'dom, Node>,
    id: &str,
) -> Option<LayoutDom<'dom, Element>> {
    if let Some(element) = node.downcast::<Element>() &&
        element.get_attr_val_for_layout(&ns!(), &local_name!("id")) == Some(id)
    {
        return Some(element);
    }

    let mut child = node.first_child_ref();
    while let Some(current) = child {
        if let Some(found) = find_layout_element_by_id(current, id) {
            return Some(found);
        }
        child = current.next_sibling_ref();
    }
    None
}

fn collect_layout_label_elements<'dom>(
    node: LayoutDom<'dom, Node>,
    labels: &mut Vec<LayoutDom<'dom, Element>>,
) {
    if let Some(element) = node.downcast::<Element>() &&
        element.local_name() == &local_name!("label")
    {
        labels.push(element);
    }

    let mut child = node.first_child_ref();
    while let Some(current) = child {
        collect_layout_label_elements(current, labels);
        child = current.next_sibling_ref();
    }
}

fn collect_select_options_for_layout<'dom>(
    node: LayoutDom<'dom, Node>,
    has_optgroup_ancestor: bool,
    options: &mut Vec<LayoutDom<'dom, Element>>,
) {
    let mut child = node.first_child_ref();
    while let Some(current) = child {
        if let Some(element) = current.downcast::<Element>() {
            let local_name = element.local_name();
            if local_name == &local_name!("option") {
                options.push(element);
            } else if local_name != &local_name!("select") &&
                local_name != &local_name!("hr") &&
                local_name != &local_name!("datalist")
            {
                let is_optgroup = local_name == &local_name!("optgroup");
                if !(is_optgroup && has_optgroup_ancestor) {
                    collect_select_options_for_layout(
                        current,
                        has_optgroup_ancestor || is_optgroup,
                        options,
                    );
                }
            }
        }
        child = current.next_sibling_ref();
    }
}

fn append_option_text_for_layout(node: LayoutDom<'_, Node>, text: &mut String) {
    if node.is_text_node_for_layout() {
        text.push_str(&node.text_content());
        return;
    }
    if node
        .downcast::<Element>()
        .is_some_and(|element| element.local_name() == &local_name!("script"))
    {
        return;
    }
    let mut child = node.first_child_ref();
    while let Some(current) = child {
        append_option_text_for_layout(current, text);
        child = current.next_sibling_ref();
    }
}

fn option_displayed_label_for_layout(option: LayoutDom<'_, Element>) -> String {
    let label = option
        .get_attr_val_for_layout(&ns!(), &local_name!("label"))
        .filter(|label| !label.is_empty());
    let text = if let Some(label) = label {
        label.to_owned()
    } else {
        let mut text = String::new();
        append_option_text_for_layout(option.upcast::<Node>(), &mut text);
        text
    };
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn select_value_for_layout(element: LayoutDom<'_, Element>) -> Option<String> {
    if element.local_name() != &local_name!("select") {
        return None;
    }
    let mut options = Vec::new();
    collect_select_options_for_layout(element.upcast::<Node>(), false, &mut options);
    let selected_options = options
        .iter()
        .copied()
        .filter(|option| {
            option
                .downcast::<HTMLOptionElement>()
                .is_some_and(|option| option.selectedness_for_layout())
        })
        .collect::<Vec<_>>();

    let value = if selected_options.len() == 1 {
        option_displayed_label_for_layout(selected_options[0])
    } else {
        format!("{} selected", selected_options.len())
    };
    (!value.is_empty()).then_some(value)
}

fn document_title_for_layout<'dom>(node: LayoutDom<'dom, Node>) -> Option<String> {
    if let Some(element) = node.downcast::<Element>() &&
        element.namespace() == &ns!(html) &&
        element.local_name() == &local_name!("title")
    {
        let text = normalized_layout_text_content(element.upcast::<Node>());
        return (!text.is_empty()).then_some(text);
    }

    let mut child = node.first_child_ref();
    while let Some(current) = child {
        if let Some(title) = document_title_for_layout(current) {
            return Some(title);
        }
        child = current.next_sibling_ref();
    }
    None
}

fn aria_referenced_text_for_layout<'dom>(
    element: LayoutDom<'dom, Element>,
    attribute_name: &LocalName,
) -> Option<String> {
    let references = element.get_attr_val_for_layout(&ns!(), attribute_name)?;
    let root = document_root_for_layout(element.upcast::<Node>());
    let mut parts = Vec::new();
    for id in references.split_whitespace() {
        if let Some(referenced_element) = find_layout_element_by_id(root, id) {
            let text = normalized_layout_text_content(referenced_element.upcast::<Node>());
            if !text.is_empty() {
                parts.push(text);
            }
        }
    }
    (!parts.is_empty()).then(|| parts.join(" "))
}

fn aria_labelledby_name_for_layout<'dom>(
    element: LayoutDom<'dom, Element>,
) -> Option<String> {
    aria_referenced_text_for_layout(element, &local_name!("aria-labelledby"))
}

fn associated_label_name_for_layout<'dom>(
    element: LayoutDom<'dom, Element>,
) -> Option<String> {
    let mut parts = Vec::new();
    let root = document_root_for_layout(element.upcast::<Node>());
    if let Some(id) = element.get_attr_val_for_layout(&ns!(), &local_name!("id")) {
        let mut labels = Vec::new();
        collect_layout_label_elements(root, &mut labels);
        for label in labels {
            if label.get_attr_val_for_layout(&ns!(), &local_name!("for")) != Some(id) {
                continue;
            }
            let text = normalized_layout_text_content(label.upcast::<Node>());
            if !text.is_empty() {
                parts.push(text);
            }
        }
    }

    let mut ancestor = element.upcast::<Node>().parent_node_ref();
    while let Some(node) = ancestor {
        if let Some(ancestor_element) = node.downcast::<Element>() {
            if ancestor_element.local_name() == &local_name!("label") &&
                ancestor_element
                    .get_attr_val_for_layout(&ns!(), &local_name!("for"))
                    .is_none()
            {
                let text = normalized_layout_text_content(ancestor_element.upcast::<Node>());
                if !text.is_empty() {
                    parts.push(text);
                }
                break;
            }
        }
        ancestor = node.parent_node_ref();
    }

    (!parts.is_empty()).then(|| parts.join(" "))
}

fn aria_name_for_layout(element: LayoutDom<'_, Element>) -> Option<String> {
    if let Some(name) = aria_labelledby_name_for_layout(element) {
        return Some(name);
    }
    if let Some(name) = element.get_attr_val_for_layout(&ns!(), &local_name!("aria-label")) {
        let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
        if !name.is_empty() {
            return Some(name);
        }
    }
    None
}

fn normalized_nonempty_attribute_for_layout<'dom>(
    element: LayoutDom<'dom, Element>,
    name: &LocalName,
) -> Option<String> {
    let value = element.get_attr_val_for_layout(&ns!(), name)?;
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    (!value.is_empty()).then_some(value)
}

fn numeric_attribute_for_layout(element: LayoutDom<'_, Element>, name: &LocalName) -> Option<f64> {
    element
        .get_attr_val_for_layout(&ns!(), name)
        .and_then(script_bindings::domstring::parse_floating_point_number)
}

fn accessibility_name_for_layout(element: LayoutDom<'_, Element>) -> Option<String> {
    aria_name_for_layout(element)
        .or_else(|| associated_label_name_for_layout(element))
        .or_else(|| {
            let is_text_control = element.local_name() == &local_name!("input") ||
                element.local_name() == &local_name!("textarea");
            is_text_control
                .then(|| normalized_nonempty_attribute_for_layout(element, &local_name!("placeholder")))
                .flatten()
        })
}

impl fmt::Debug for LayoutDom<'_, Element> {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "<{}", self.local_name())?;
        if let Some(id) = self.id_attribute() {
            write!(f, " id={}", *id)?;
        }
        write!(f, "> ({:#x})", self.upcast::<Node>().opaque().0)
    }
}

/// An implementation of [`LayoutElement`] for Servo's `script` crate.
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
pub struct ServoLayoutElement<'dom> {
    /// The wrapped private DOM Element.
    pub(super) element: LayoutDom<'dom, Element>,
    /// The possibly nested [`PseudoElementChain`] for this element.
    pub(super) pseudo_element_chain: PseudoElementChain,
}

unsafe impl Send for ServoLayoutElement<'_> {}
unsafe impl Sync for ServoLayoutElement<'_> {}

impl<'dom> ServoLayoutElement<'dom> {
    pub(super) fn is_html_element(&self) -> bool {
        self.element.is_html_element()
    }

    /// The shadow root that this [`ServoLayoutElement`] is a host of, if it has one.
    ///
    /// Note: This should *not* be exposed to layout as it allows access to an ancestor element.
    pub(super) fn shadow_root(&self) -> Option<ServoDangerousStyleShadowRoot<'dom>> {
        self.element.get_shadow_root_for_layout().map(Into::into)
    }

    /// Whether this element is emitted as one object replacement character in
    /// accessibility text.
    ///
    /// This mirrors WebKit's `isRendererReplacedElement` accessibility-text
    /// classification rather than CSS inline formatting. Blockified, floating,
    /// and out-of-flow replaced elements still occupy one logical text position,
    /// while the object remains a platform leaf in the accessibility tree.
    pub fn is_replaced_text_emission_element_for_layout(&self) -> bool {
        let local_name = self.element.local_name();
        if matches!(
            local_name,
            &local_name!("img") |
                &local_name!("iframe") |
                &local_name!("embed") |
                &local_name!("canvas") |
                &local_name!("meter") |
                &local_name!("progress") |
                &local_name!("video") |
                &local_name!("button") |
                &local_name!("fieldset") |
                &local_name!("input") |
                &local_name!("legend") |
                &local_name!("output") |
                &local_name!("select") |
                &local_name!("textarea")
        ) {
            return true;
        }
        if self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("role"))
            .is_some_and(|role| role.eq_ignore_ascii_case("img"))
        {
            return true;
        }
        if local_name == &local_name!("audio") {
            return self
                .element
                .get_attr_val_for_layout(&ns!(), &local_name!("controls"))
                .is_some();
        }
        local_name == &local_name!("object") &&
            self.element
                .get_attr_val_for_layout(&ns!(), &local_name!("data"))
                .is_some()
    }

    /// The explicit or label-derived accessible name for this element, if one is available.
    /// This uses the layout-safe DOM snapshot and does not include every accessible-name
    /// rule, but covers `aria-labelledby`, `aria-label`, and associated label elements.
    pub fn accessibility_name(&self) -> Option<String> {
        accessibility_name_for_layout(self.element)
    }

    /// The document title for a body element, used as the root web area's fallback
    /// accessible name.
    pub fn accessibility_document_title(&self) -> Option<String> {
        if self.element.local_name() != &local_name!("body") {
            return None;
        }
        document_title_for_layout(document_root_for_layout(self.element.upcast::<Node>()))
    }

    /// The displayed value of a `<select>` control, computed directly from its light-DOM options.
    pub fn accessibility_select_value(&self) -> Option<String> {
        select_value_for_layout(self.element)
    }

    /// The id of this input's datalist suggestions source when HTML-AAM scopes
    /// the control to combobox semantics: text-family input types only, with
    /// unknown types falling back to the text state.
    pub fn accessibility_datalist_combobox_target(&self) -> Option<String> {
        if self.element.local_name() != &local_name!("input") {
            return None;
        }
        let input_type = self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("type"))
            .unwrap_or("text")
            .to_ascii_lowercase();
        let scoped_type = matches!(
            input_type.as_str(),
            "text" | "search" | "tel" | "url" | "email"
        ) || !matches!(
            input_type.as_str(),
            "hidden"
                | "password"
                | "date"
                | "month"
                | "week"
                | "time"
                | "datetime-local"
                | "number"
                | "range"
                | "color"
                | "checkbox"
                | "radio"
                | "file"
                | "submit"
                | "image"
                | "reset"
                | "button"
        );
        if !scoped_type {
            return None;
        }
        let list = self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("list"))
            .filter(|list| !list.is_empty())?;
        let root = document_root_for_layout(self.element.upcast::<Node>());
        let target = find_layout_element_by_id(root, list)?;
        (target.local_name() == &local_name!("datalist")).then(|| list.to_owned())
    }

    /// The grouping key for a native radio button: non-empty name, form-owner identity,
    /// and tree-root identity. Radio buttons with a missing or empty name are singletons.
    pub fn accessibility_radio_group_key(
        &self,
    ) -> Option<(Option<String>, Option<OpaqueNode>, OpaqueNode)> {
        let input = self.element.downcast::<HTMLInputElement>()?;
        if !input.is_radio_for_layout() {
            return None;
        }
        let name = self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("name"))
            .filter(|name| !name.is_empty())
            .map(str::to_owned);
        let root = document_root_for_layout(self.element.upcast::<Node>());
        Some((name, input.form_owner_opaque_for_layout(), root.opaque()))
    }

    /// Whether this option is in the HTML list-of-options context scoped by
    /// HTML-AAM: a descendant of a select or datalist element.
    pub fn accessibility_option_has_list_context(&self) -> bool {
        if self.element.local_name() != &local_name!("option") {
            return false;
        }
        let mut ancestor = self.element.upcast::<Node>().parent_node_ref();
        while let Some(node) = ancestor {
            if let Some(element) = node.downcast::<Element>() &&
                matches!(
                    element.local_name(),
                    &local_name!("select") | &local_name!("datalist")
                )
            {
                return true;
            }
            ancestor = node.parent_node_ref();
        }
        false
    }

    /// The native selectedness of an option in list context, for HTML-AAM's
    /// implicit aria-selected state.
    pub fn accessibility_native_option_selected(&self) -> Option<bool> {
        if !self.accessibility_option_has_list_context() {
            return None;
        }
        self.element
            .downcast::<HTMLOptionElement>()
            .map(|option| option.selectedness_for_layout())
    }

    /// Whether this element is contained in sectioning content. HTML-AAM exposes
    /// top-level `<header>` and `<footer>` elements as landmarks, while scoped
    /// instances have section-specific semantics instead.
    pub fn accessibility_is_in_sectioning_content(&self) -> bool {
        let mut ancestor = self.element.upcast::<Node>().parent_node_ref();
        while let Some(node) = ancestor {
            if let Some(element) = node.downcast::<Element>() {
                if matches!(
                    element.local_name(),
                    &local_name!("article") |
                        &local_name!("aside") |
                        &local_name!("main") |
                        &local_name!("nav") |
                        &local_name!("section")
                ) {
                    return true;
                }
            }
            ancestor = node.parent_node_ref();
        }
        false
    }

    /// Whether this table header cell should be exposed as a row header rather
    /// than a column header. This implements the common automatic cases from
    /// HTML-AAM: explicit `scope` first, headers in `thead` as column headers,
    /// all-header rows as column headers, and a leading header in a mixed row
    /// as a row header.
    pub fn accessibility_table_header_is_row(&self) -> bool {
        if self.element.local_name() != &local_name!("th") {
            return false;
        }
        let scope = self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("scope"))
            .map(str::to_ascii_lowercase)
            .unwrap_or_default();
        match scope.as_str() {
            "row" | "rowgroup" => return true,
            "col" | "colgroup" => return false,
            _ => {},
        }

        let node = self.element.upcast::<Node>();
        let mut row = None;
        let mut section_is_thead = false;
        let mut ancestor = node.parent_node_ref();
        while let Some(current) = ancestor {
            let Some(element) = current.downcast::<Element>() else {
                ancestor = current.parent_node_ref();
                continue;
            };
            if element.local_name() == &local_name!("tr") {
                row = Some(current);
            } else if element.local_name() == &local_name!("thead") {
                section_is_thead = true;
                break;
            } else if matches!(
                element.local_name(),
                &local_name!("tbody") | &local_name!("tfoot") | &local_name!("table")
            ) {
                break;
            }
            ancestor = current.parent_node_ref();
        }
        if section_is_thead {
            return false;
        }
        let Some(row) = row else {
            return false;
        };

        let mut first_cell = None;
        let mut row_has_data_cell = false;
        let mut child = row.first_child_ref();
        while let Some(current) = child {
            if let Some(element) = current.downcast::<Element>() {
                if element.local_name() == &local_name!("td") {
                    row_has_data_cell = true;
                    if first_cell.is_none() {
                        first_cell = Some(current);
                    }
                } else if element.local_name() == &local_name!("th") && first_cell.is_none() {
                    first_cell = Some(current);
                }
            }
            child = current.next_sibling_ref();
        }

        row_has_data_cell && first_cell.is_some_and(|cell| cell.opaque() == node.opaque())
    }

    /// The ARIA-only accessible name for this element, without host-language label fallback.
    pub fn accessibility_aria_name(&self) -> Option<String> {
        aria_name_for_layout(self.element)
    }

    /// The displayed label of an `<option>`, computed from its `label` attribute or
    /// descendant text using the same normalization as native select serialization.
    pub fn accessibility_option_displayed_label(&self) -> Option<String> {
        if self.element.local_name() != &local_name!("option") {
            return None;
        }
        let label = option_displayed_label_for_layout(self.element);
        (!label.is_empty()).then_some(label)
    }

    /// The accessible description for this element. Referenced `aria-describedby`
    /// text wins over direct `aria-description` text, matching accessible-description
    /// precedence, and missing references fall through to the direct attribute.
    pub fn accessibility_description(&self) -> Option<String> {
        aria_referenced_text_for_layout(self.element, &local_name!("aria-describedby")).or_else(|| {
            normalized_nonempty_attribute_for_layout(self.element, &local_name!("aria-description"))
        })
    }

    /// The document base URL for the root web area.
    pub fn accessibility_document_url(&self) -> String {
        self.element
            .upcast::<Node>()
            .owner_doc_for_layout()
            .base_url_for_layout()
            .as_str()
            .to_owned()
    }

    /// The resolved target URL for a hyperlink element, if it has a valid `href`.
    pub fn accessibility_url(&self) -> Option<String> {
        if self.element.local_name() != &local_name!("a") &&
            self.element.local_name() != &local_name!("area")
        {
            return None;
        }
        let href = self
            .element
            .get_attr_val_for_layout(&ns!(), &local_name!("href"))?;
        self.element
            .upcast::<Node>()
            .owner_doc_for_layout()
            .base_url_for_layout()
            .join(href)
            .ok()
            .map(|url| url.as_str().to_owned())
    }


    /// The current control value, using layout-safe live control state rather
    /// than only the static `value` attribute. `None` means this is not a value-bearing control.
    pub fn accessibility_value(&self) -> Option<String> {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.value_for_layout();
        }
        if let Some(textarea) = self.element.downcast::<HTMLTextAreaElement>() {
            return Some(textarea.value_for_layout());
        }
        None
    }

    /// Whether this element is the user-agent placeholder container of a text control.
    /// Placeholder presentation is exposed through the host control's placeholder
    /// property, not as editable text content.
    pub fn is_user_agent_placeholder_container(&self) -> bool {
        self.element.upcast::<Node>().implemented_pseudo_element() ==
            Some(PseudoElement::Placeholder)
    }

    /// Whether this element's user-agent shadow contents currently carry
    /// accessibility semantics that cannot yet be serialized directly from the host.
    pub fn accessibility_preserves_ua_widget_contents(&self) -> bool {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.is_textual_or_password_for_layout();
        }
        self.element.downcast::<HTMLTextAreaElement>().is_some()
    }

    /// The current document selection inside this contenteditable editing host,
    /// resolved to text nodes and UTF-32 offsets where possible.
    pub fn accessibility_contenteditable_selection(
        &self,
    ) -> Option<AccessibilityDocumentSelection> {
        let host = self.element.upcast::<Node>();
        let document = host.owner_doc_for_layout();
        let selection = document.visible_selection_for_layout()?;
        let range = selection.range_for_layout()?;

        let start_container = unsafe { range.start.container.to_layout() };
        let end_container = unsafe { range.end.container.to_layout() };
        if !selection_intersects_host(
            host,
            start_container,
            range.start.offset,
            end_container,
            range.end.offset,
        ) {
            return None;
        }
        let host_child_count = layout_child_count(host);
        let start = if layout_node_is_within(start_container, host) {
            resolve_document_selection_endpoint(host, start_container, range.start.offset)?
        } else {
            resolve_document_selection_endpoint(host, host, 0)?
        };
        let end = if layout_node_is_within(end_container, host) {
            resolve_document_selection_endpoint(host, end_container, range.end.offset)?
        } else {
            resolve_document_selection_endpoint(host, host, host_child_count)?
        };
        Some(AccessibilityDocumentSelection {
            start,
            end,
            backward: selection.is_backward_for_layout(),
        })
    }

    /// The current text-control selection, if this element is a focused textual control.
    pub fn accessibility_text_selection(&self) -> Option<RangeAny<Utf32CodeUnits>> {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.selection_for_layout();
        }
        if let Some(textarea) = self.element.downcast::<HTMLTextAreaElement>() {
            return textarea.selection_for_layout();
        }
        None
    }


    /// Whether this element is a native `<details>` or direct-child `<summary>`
    /// disclosure control, and if so whether its content is expanded.
    pub fn accessibility_native_disclosure_state(&self) -> Option<bool> {
        let is_open = |element: LayoutDom<'_, Element>| {
            element
                .get_attr_val_for_layout(&ns!(), &local_name!("open"))
                .is_some()
        };
        if self.element.local_name() == &local_name!("details") {
            return Some(is_open(self.element));
        }
        if self.element.local_name() != &local_name!("summary") {
            return None;
        }
        let parent = self.element.upcast::<Node>().parent_node_ref()?;
        let parent_element = parent.downcast::<Element>()?;
        (parent_element.local_name() == &local_name!("details")).then(|| is_open(parent_element))
    }

    /// Whether this `<select>` element's embedder-owned picker is open.
    pub fn accessibility_select_open_state(&self) -> Option<bool> {
        (self.element.local_name() == &local_name!("select"))
            .then(|| self.element.get_state_for_layout().contains(ElementState::OPEN))
    }

    /// Whether this is a `<dialog>` element whose live state is modal.
    pub fn accessibility_is_modal_dialog(&self) -> bool {
        self.element.local_name() == &local_name!("dialog") &&
            self.element.get_state_for_layout().contains(ElementState::MODAL)
    }

    /// Whether this element is actually disabled, including form-control
    /// disablement inherited from a disabled `<fieldset>`.
    pub fn accessibility_is_disabled(&self) -> bool {
        self.element
            .get_state_for_layout()
            .contains(ElementState::DISABLED)
    }

    /// The current checkedness of an input control, if this element is one.
    pub fn accessibility_checkedness(&self) -> Option<bool> {
        self.element
            .downcast::<HTMLInputElement>()
            .map(|input| input.checkedness_for_layout())
    }

    /// The current indeterminateness of an input control, if this element is one.
    pub fn accessibility_indeterminateness(&self) -> Option<bool> {
        self.element
            .downcast::<HTMLInputElement>()
            .map(|input| input.indeterminateness_for_layout())
    }

    /// The current numeric value of an input control, if this element is one.
    pub fn accessibility_numeric_value(&self) -> Option<f64> {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.numeric_value_for_layout();
        }
        match self.element.local_name() {
            &local_name!("progress") => {
                let value = numeric_attribute_for_layout(self.element, &local_name!("value"))?;
                let max = self.accessibility_numeric_maximum().unwrap_or(1.0);
                Some(value.max(0.0).min(max))
            },
            &local_name!("meter") => {
                let min = self.accessibility_numeric_minimum().unwrap_or(0.0);
                let max = self.accessibility_numeric_maximum().unwrap_or(1.0).max(min);
                let value = numeric_attribute_for_layout(self.element, &local_name!("value"))
                    .unwrap_or(0.0);
                Some(value.clamp(min, max))
            },
            _ => None,
        }
    }

    /// The numeric minimum of an input, meter, or progress control, if this element is one.
    pub fn accessibility_numeric_minimum(&self) -> Option<f64> {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.numeric_minimum_for_layout();
        }
        match self.element.local_name() {
            &local_name!("progress") => Some(0.0),
            &local_name!("meter") => Some(
                numeric_attribute_for_layout(self.element, &local_name!("min")).unwrap_or(0.0),
            ),
            _ => None,
        }
    }

    /// The numeric maximum of an input, meter, or progress control, if this element is one.
    pub fn accessibility_numeric_maximum(&self) -> Option<f64> {
        if let Some(input) = self.element.downcast::<HTMLInputElement>() {
            return input.numeric_maximum_for_layout();
        }
        match self.element.local_name() {
            &local_name!("progress") => Some(
                numeric_attribute_for_layout(self.element, &local_name!("max"))
                    .filter(|max| *max > 0.0)
                    .unwrap_or(1.0),
            ),
            &local_name!("meter") => {
                let min = self.accessibility_numeric_minimum().unwrap_or(0.0);
                Some(
                    numeric_attribute_for_layout(self.element, &local_name!("max"))
                        .unwrap_or(1.0)
                        .max(min),
                )
            },
            _ => None,
        }
    }

    /// The numeric step of an input control, if this element is one.
    pub fn accessibility_numeric_step(&self) -> Option<f64> {
        self.element
            .downcast::<HTMLInputElement>()
            .and_then(|input| input.numeric_step_for_layout())
    }
}

impl<'dom> From<LayoutDom<'dom, Element>> for ServoLayoutElement<'dom> {
    fn from(element: LayoutDom<'dom, Element>) -> Self {
        Self {
            element,
            pseudo_element_chain: Default::default(),
        }
    }
}

impl<'dom> LayoutElement<'dom> for ServoLayoutElement<'dom> {
    type ConcreteTypeBundle = ServoLayoutDomTypeBundle<'dom>;

    fn with_pseudo(&self, pseudo_element: PseudoElement) -> Option<Self> {
        if pseudo_element.is_eager() &&
            self.element_data()
                .styles
                .pseudos
                .get(&pseudo_element)
                .is_none()
        {
            return None;
        }

        if pseudo_element == PseudoElement::DetailsContent &&
            (self.element.local_name() != &local_name!("details") ||
                self.element.namespace() != &ns!(html) ||
                self.attribute(&ns!(), &local_name!("open")).is_none())
        {
            return None;
        }

        // These pseudo-element type cannot be nested.
        if !self.pseudo_element_chain.is_empty() {
            assert!(!pseudo_element.is_eager());
            assert!(pseudo_element != PseudoElement::DetailsContent);
        }

        Some(Self {
            element: self.element,
            pseudo_element_chain: self.pseudo_element_chain.with_pseudo(pseudo_element),
        })
    }

    fn pseudo_element_chain(&self) -> PseudoElementChain {
        self.pseudo_element_chain
    }

    fn as_node(&self) -> ServoLayoutNode<'dom> {
        ServoLayoutNode {
            node: self.element.upcast(),
            pseudo_element_chain: self.pseudo_element_chain,
        }
    }

    fn initialize_style_and_layout_data<RequestedLayoutDataType: LayoutDataTrait>(&self) {
        if self.element.style_data().is_none() {
            unsafe { self.element.initialize_style_data() };
        }

        let node = self.element.upcast::<Node>();
        if node.layout_data().is_none() {
            unsafe { node.initialize_layout_data(Box::<RequestedLayoutDataType>::default()) };
        }
    }

    fn unset_snapshot_flags(&self) {
        unsafe {
            self.as_node()
                .node
                .set_flag(NodeFlags::HAS_SNAPSHOT | NodeFlags::HANDLED_SNAPSHOT, false);
        }
    }

    fn set_has_snapshot(&self) {
        unsafe {
            self.as_node().node.set_flag(NodeFlags::HAS_SNAPSHOT, true);
        }
    }

    fn style_data(self) -> Option<&'dom StyleData> {
        self.element.style_data()
    }

    fn element_data(&self) -> ElementDataRef<'dom> {
        self.style_data()
            .expect("Unstyled layout node?")
            .element_data
            .borrow()
    }

    fn element_data_mut(&self) -> ElementDataMut<'dom> {
        self.style_data()
            .expect("Unstyled layout node?")
            .element_data
            .borrow_mut()
    }

    fn style(&self, context: &SharedStyleContext) -> Arc<ComputedValues> {
        let get_style_for_pseudo_element =
            |data: &ElementDataRef<'_>,
             base_style: &Arc<ComputedValues>,
             pseudo_element: PseudoElement| {
                // Precompute non-eagerly-cascaded pseudo-element styles if not
                // cached before.
                match pseudo_element.cascade_type() {
                    // Already computed during the cascade.
                    PseudoElementCascadeType::Eager => {
                        data.styles.pseudos.get(&pseudo_element).unwrap().clone()
                    },
                    PseudoElementCascadeType::Precomputed => context
                        .stylist
                        .precomputed_values_for_pseudo::<ServoDangerousStyleElement<'dom>>(
                        &context.guards,
                        &pseudo_element,
                        Some(base_style),
                    ),
                    PseudoElementCascadeType::Lazy => {
                        context
                            .stylist
                            .lazily_compute_pseudo_element_style(
                                &context.guards,
                                unsafe { self.dangerous_style_element() },
                                &pseudo_element,
                                RuleInclusion::All,
                                base_style,
                                /* is_probe = */ false,
                                /* matching_func = */ None,
                            )
                            .unwrap()
                    },
                }
            };

        let data = self.element_data();
        let element_style = data.styles.primary();
        let pseudo_element_chain = self.pseudo_element_chain();

        let primary_pseudo_style = match pseudo_element_chain.primary {
            Some(pseudo_element) => {
                get_style_for_pseudo_element(&data, element_style, pseudo_element)
            },
            None => return element_style.clone(),
        };
        match pseudo_element_chain.secondary {
            Some(pseudo_element) => {
                get_style_for_pseudo_element(&data, &primary_pseudo_style, pseudo_element)
            },
            None => primary_pseudo_style,
        }
    }

    fn type_id(&self) -> Option<LayoutNodeType> {
        self.as_node().type_id()
    }

    unsafe fn dangerous_style_element(self) -> ServoDangerousStyleElement<'dom> {
        self.element.into()
    }

    fn local_name(&self) -> &LocalName {
        self.element.local_name()
    }

    fn attribute(&self, namespace: &Namespace, name: &LocalName) -> Option<&AttrValue> {
        self.element.get_attr_for_layout(namespace, name)
    }

    fn attribute_as_str<'a>(&'a self, namespace: &Namespace, name: &LocalName) -> Option<&'a str> {
        self.element.get_attr_val_for_layout(namespace, name)
    }

    fn is_shadow_host(&self) -> bool {
        self.element.get_shadow_root_for_layout().is_some()
    }

    fn is_body_element_of_html_element_root(&self) -> bool {
        self.element.is_body_element_of_html_element_root()
    }

    fn is_html_element_in_html_document(&self) -> bool {
        self.element.is_html_element() &&
            self.element
                .upcast::<Node>()
                .owner_doc_for_layout()
                .is_html_document_for_layout()
    }

    fn is_root(&self) -> bool {
        self.element.is_root()
    }

    fn ensure_presentational_hints(&self) {
        self.element.ensure_presentational_hints()
    }
}
