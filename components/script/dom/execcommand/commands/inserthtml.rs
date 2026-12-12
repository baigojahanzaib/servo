/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use js::context::JSContext;
use script_bindings::codegen::GenericBindings::NodeBinding::NodeMethods;
use script_bindings::codegen::GenericBindings::SelectionBinding::SelectionMethods;

use crate::dom::bindings::codegen::Bindings::RangeBinding::RangeMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::document::Document;
use crate::dom::execcommand::contenteditable::selection::SelectionDeletionStripWrappers;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::Node;
use crate::dom::selection::Selection;
use crate::dom::bindings::codegen::UnionTypes::TrustedHTMLOrString;

/// <https://w3c.github.io/editing/docs/execCommand/#the-inserthtml-command>
pub(crate) fn execute_insert_html_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    value: DOMString,
) -> bool {
    // Step 1. Delete the selection.
    selection.delete_the_selection(cx, document, Default::default(), SelectionDeletionStripWrappers::Strip, Default::default());

    // Step 2. If the active range's start node is neither editable nor an
    // editing host, return true.
    let Some(range) = selection.active_range(cx) else {
        return true;
    };
    if !range.start_container().is_editable_or_editing_host() {
        return true;
    }

    // Step 3. Let frag be the result of calling createContextualFragment(value)
    // on the active range.
    let Ok(frag) = range.CreateContextualFragment(cx, TrustedHTMLOrString::String(value)) else {
        return true;
    };
    let frag_node = DomRoot::upcast::<Node>(frag);

    // Step 4. Let last child be the lastChild of frag.
    // Step 5. If last child is null, return true.
    let Some(last_child) = frag_node.GetLastChild() else {
        return true;
    };

    // Step 6. Let descendants be all descendants of frag.
    let descendants: Vec<DomRoot<Node>> = frag_node
        .traverse_preorder(ShadowIncluding::No)
        .skip(1)
        .collect();

    // Step 7. If the active range's start node is a block node, remove every
    // editable collapsed block prop child of the start node whose index is
    // greater than or equal to the start offset.
    let start_node = range.start_container();
    if start_node.is_block_node(cx) {
        let start_offset = range.start_offset();
        let to_remove: Vec<DomRoot<Node>> = start_node
            .children()
            .filter(|child| {
                child.is_editable(cx) &&
                    child.is_collapsed_block_prop(cx) &&
                    child.index() >= start_offset
            })
            .collect();
        for child in to_remove {
            child.remove_self(cx);
        }
    }

    // Step 8. Call insertNode(frag) on the active range.
    let _ = range.InsertNode(cx, &frag_node);

    // Step 9. If the active range's start node is a block node with no visible
    // children, call createElement("br") and append the result as the last
    // child of the start node.
    let start_node = range.start_container();
    if start_node.is_block_node(cx) &&
        !start_node.children().any(|child| child.is_visible(cx))
    {
        let br = document.create_element(cx, "br");
        let br_node = DomRoot::upcast::<Node>(br);
        let _ = start_node.AppendChild(cx, &br_node);
    }

    // Step 10. Collapse the selection to (last child's parent, one plus last
    // child's index).
    if let Some(parent) = last_child.GetParentNode() {
        let offset = last_child.index() + 1;
        let _ = selection.Collapse(cx, Some(&parent), offset);
    }

    // Step 11. Fix disallowed ancestors of each member of descendants.
    for node in descendants {
        node.fix_disallowed_ancestors(cx, document);
    }

    // Step 12. Return true.
    true
}
