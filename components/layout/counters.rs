/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use layout_api::{LayoutElement, LayoutNode, PseudoElementChain};
use rustc_hash::FxHashMap;
use script::layout_dom::ServoLayoutNode;
use style::dom::{NodeInfo, OpaqueNode};
use style::selector_parser::PseudoElement;
use style::values::CustomIdent;

use crate::context::LayoutContext;
use crate::style_ext::Display;

#[derive(Clone, Debug)]
pub(crate) struct CounterInstance {
    pub name: String,
    pub value: i32,
    reversed: bool,
    origin: (OpaqueNode, PseudoElementChain),
    depth: usize,
}

#[derive(Default)]
pub(crate) struct CounterStates {
    snapshots: FxHashMap<(OpaqueNode, PseudoElementChain), Vec<CounterInstance>>,
}

pub(crate) fn counter_name(name: &CustomIdent) -> String {
    (name.0.as_ref() as &str).to_owned()
}

fn is_list_item_counter(name: &str) -> bool {
    name == "list-item"
}

fn instantiate_counter(
    counters: &mut Vec<CounterInstance>,
    name: String,
    value: i32,
    reversed: bool,
    origin: (OpaqueNode, PseudoElementChain),
    depth: usize,
    previous_sibling: Option<OpaqueNode>,
) {
    if let Some(position) = counters.iter().rposition(|counter| counter.name == name) {
        // Instantiating a counter replaces same-named counters originating on this
        // element or its immediately preceding sibling, but nests inside counters
        // inherited from ancestors or from elements further up the sibling chain.
        if counters[position].origin == origin
            || previous_sibling.is_some_and(|previous| {
                counters[position].origin == (previous, PseudoElementChain::default())
            })
        {
            counters.remove(position);
        }
    }
    counters.push(CounterInstance {
        name,
        value,
        reversed,
        origin,
        depth,
    });
}

fn counter_or_instantiate<'a>(
    counters: &'a mut Vec<CounterInstance>,
    name: &str,
    origin: (OpaqueNode, PseudoElementChain),
    depth: usize,
) -> &'a mut CounterInstance {
    let position = counters
        .iter()
        .rposition(|counter| counter.name == name)
        .unwrap_or_else(|| {
            counters.push(CounterInstance {
                name: name.to_owned(),
                value: 0,
                reversed: false,
                origin,
                depth,
            });
            counters.len() - 1
        });
    &mut counters[position]
}

fn counter_key(node: ServoLayoutNode<'_>) -> (OpaqueNode, PseudoElementChain) {
    (node.opaque(), node.pseudo_element_chain())
}

fn pseudo_element_generates_box<'dom>(
    node: ServoLayoutNode<'dom>,
    context: &LayoutContext<'_>,
    pseudo_element: PseudoElement,
) -> Option<ServoLayoutNode<'dom>> {
    let pseudo_node = node.as_element()?.with_pseudo(pseudo_element)?.as_node();
    let style = pseudo_node.style(&context.style_context);
    if !matches!(
        Display::from(style.get_box().display),
        Display::GeneratingBox(_)
    ) || style.ineffective_content_property()
    {
        return None;
    }
    Some(pseudo_node)
}

fn snapshot_counter_state(
    node: ServoLayoutNode<'_>,
    counters: &[CounterInstance],
    states: &mut CounterStates,
) {
    states
        .snapshots
        .insert(counter_key(node), counters.to_vec());
}

fn apply_counter_properties(
    counters: &mut Vec<CounterInstance>,
    node: ServoLayoutNode<'_>,
    context: &LayoutContext<'_>,
    depth: usize,
    previous_sibling: Option<OpaqueNode>,
) {
    let style = node.style(&context.style_context);
    let counter_style = style.get_counters();
    let origin = counter_key(node);

    for reset in counter_style.counter_reset.iter() {
        instantiate_counter(
            counters,
            counter_name(&reset.name),
            // TODO: reversed() without an explicit value requires a layout-time
            // lookahead calculation. Use zero until that two-pass mechanism exists.
            if reset.value == i32::MIN {
                0
            } else {
                reset.value
            },
            reset.is_reversed,
            origin,
            depth,
            previous_sibling,
        );
    }

    for increment in counter_style.counter_increment.iter() {
        let name = counter_name(&increment.name);
        counter_or_instantiate(counters, &name, origin, depth).value += increment.value;
    }

    // CSS Lists gives every list item an implicit increment of the special
    // `list-item` counter unless counter-increment explicitly mentions it.
    if style.get_box().display.is_list_item()
        && counter_style
            .counter_increment
            .iter()
            .all(|increment| !is_list_item_counter(&counter_name(&increment.name)))
    {
        let counter = counter_or_instantiate(counters, "list-item", origin, depth);
        counter.value += if counter.reversed { -1 } else { 1 };
    }

    for set in counter_style.counter_set.iter() {
        counter_or_instantiate(counters, &counter_name(&set.name), origin, depth).value = set.value;
    }

}

fn simulate_counters_for_node<'dom>(
    node: ServoLayoutNode<'dom>,
    context: &LayoutContext<'_>,
    counters: &mut Vec<CounterInstance>,
    states: &mut CounterStates,
    previous_sibling: Option<OpaqueNode>,
    depth: usize,
) {
    let mut is_element_with_box = false;

    if node.is_element() {
        if let Some(layout_element) = node.as_element() {
            if layout_element.style_data().is_none() {
                return;
            }
        }
        let style = node.style(&context.style_context);
        match Display::from(style.get_box().display) {
            Display::None => {
                // Elements with display:none cannot manipulate counters, and their
                // descendants generate no boxes either.
                return;
            },
            Display::Contents => {
                // The element itself generates no box, but descendants do.
            },
            Display::GeneratingBox(_) => {
                is_element_with_box = true;
            },
        }
    }

    if is_element_with_box {
        apply_counter_properties(counters, node, context, depth, previous_sibling);
        snapshot_counter_state(node, counters, states);
    }

    {
        if is_element_with_box {
            if let Some(before) = pseudo_element_generates_box(node, context, PseudoElement::Before)
            {
                apply_counter_properties(counters, before, context, depth + 1, None);
                snapshot_counter_state(before, counters, states);
            }
        }
        let mut child_previous_sibling = None;
        for child in node.flat_tree_children() {
            simulate_counters_for_node(
                child,
                context,
                counters,
                states,
                child_previous_sibling,
                if child.is_element() { depth + 1 } else { depth },
            );
            if child.is_element() {
                child_previous_sibling = Some(child.opaque());
            }
        }
        if is_element_with_box {
            if let Some(after) = pseudo_element_generates_box(node, context, PseudoElement::After) {
                apply_counter_properties(
                    counters,
                    after,
                    context,
                    depth + 1,
                    child_previous_sibling,
                );
                snapshot_counter_state(after, counters, states);
            }
        }
    }
    // A counter instantiated inside this element's child list is scoped to that
    // child list. Counters originating on this element or outside it survive so
    // following siblings can inherit them.
    counters.retain(|counter| counter.depth <= depth);
}

fn compute_counter_states(context: &LayoutContext<'_>, node: ServoLayoutNode<'_>) -> CounterStates {
    let mut root = node;
    // Walking flat-tree parents reaches the root of this document or flattened
    // shadow tree. Counter scope is document-order state, so simulation must
    // start there rather than at the node whose marker is being built.
    #[expect(unsafe_code)]
    unsafe {
        while let Some(parent) = root.dangerous_flat_tree_parent() {
            root = parent;
        }
    }

    let mut states = CounterStates::default();
    let mut counters = Vec::new();
    simulate_counters_for_node(root, context, &mut counters, &mut states, None, 0);
    states
}

fn with_counter_states<T>(
    context: &LayoutContext<'_>,
    node: ServoLayoutNode<'_>,
    callback: impl FnOnce(&CounterStates) -> T,
) -> T {
    let mut cache = context.counter_states.lock();
    if cache.is_none() {
        *cache = Some(compute_counter_states(context, node));
    }
    callback(cache.as_ref().expect("cache initialized above"))
}

/// Resolve the innermost value of a counter at an element after that element's
/// own counter properties and implicit list-item increment have been applied.
pub(crate) fn counter_value_for_node(
    context: &LayoutContext<'_>,
    node: ServoLayoutNode<'_>,
    name: &str,
) -> Option<i32> {
    let name = name.to_owned();
    with_counter_states(context, node, |states| {
        states
            .snapshots
            .get(&counter_key(node))?
            .iter()
            .rev()
            .find(|counter| counter.name == name)
            .map(|counter| counter.value)
    })
}

/// Resolve all same-named counters containing an element, ordered outermost to
/// innermost, for the `counters()` function.
pub(crate) fn nested_counter_values_for_node(
    context: &LayoutContext<'_>,
    node: ServoLayoutNode<'_>,
    name: &str,
) -> Vec<i32> {
    let name = name.to_owned();
    with_counter_states(context, node, |states| {
        states
            .snapshots
            .get(&counter_key(node))
            .map(|counters| {
                counters
                    .iter()
                    .filter(|counter| counter.name == name)
                    .map(|counter| counter.value)
                    .collect()
            })
            .unwrap_or_default()
    })
}
