/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use layout_api::{LayoutElement, LayoutNode, PseudoElementChain};
use rustc_hash::FxHashMap;
use script::layout_dom::ServoLayoutNode;
use style::dom::{NodeInfo, OpaqueNode};
use style::selector_parser::PseudoElement;
use style::values::generics::counters::{Content, ContentItem};
use style::values::CustomIdent;

use crate::context::LayoutContext;
use crate::style_ext::Display;

#[derive(Clone, Debug)]
pub(crate) struct CounterInstance {
    pub name: String,
    pub value: i32,
    id: usize,
    reversed: bool,
    origin: (OpaqueNode, PseudoElementChain),
    depth: usize,
}

#[derive(Default)]
pub(crate) struct CounterStates {
    snapshots: FxHashMap<(OpaqueNode, PseudoElementChain), Vec<CounterInstance>>,
}

#[derive(Clone, Copy)]
enum CounterOperation {
    Increment(i32),
    Set(i32),
}

#[derive(Default)]
struct CounterResolutionState {
    next_instance: usize,
    dynamic_initial_values: FxHashMap<usize, i32>,
    events: Vec<(usize, CounterOperation)>,
    dynamic_instances: Vec<usize>,
}

impl CounterResolutionState {
    fn claim_instance(&mut self) -> usize {
        let id = self.next_instance;
        self.next_instance += 1;
        id
    }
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
    resolution: &mut CounterResolutionState,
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
    let id = resolution.claim_instance();
    let dynamically_initialized = reversed && value == i32::MIN;
    let value = if dynamically_initialized {
        resolution.dynamic_instances.push(id);
        resolution
            .dynamic_initial_values
            .get(&id)
            .copied()
            .unwrap_or(0)
    } else {
        value
    };
    counters.push(CounterInstance {
        name,
        value,
        id,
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
    resolution: &mut CounterResolutionState,
) -> &'a mut CounterInstance {
    let position = counters
        .iter()
        .rposition(|counter| counter.name == name)
        .unwrap_or_else(|| {
            let id = resolution.claim_instance();
            counters.push(CounterInstance {
                name: name.to_owned(),
                value: 0,
                id,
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

fn marker_pseudo_element_generates_box<'dom>(
    node: ServoLayoutNode<'dom>,
    context: &LayoutContext<'_>,
) -> Option<ServoLayoutNode<'dom>> {
    let element_style = node.style(&context.style_context);
    if !element_style.get_box().display.is_list_item() {
        return None;
    }
    let pseudo_node = node
        .as_element()?
        .with_pseudo(PseudoElement::Marker)?
        .as_node();
    let style = pseudo_node.style(&context.style_context);
    if matches!(Display::from(style.get_box().display), Display::None) ||
        matches!(style.get_counters().content, Content::None)
    {
        return None;
    }
    Some(pseudo_node)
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

fn instantiate_counter_uses(
    counters: &mut Vec<CounterInstance>,
    node: ServoLayoutNode<'_>,
    context: &LayoutContext<'_>,
    depth: usize,
    resolution: &mut CounterResolutionState,
) {
    let style = node.style(&context.style_context);
    let counter_style = style.get_counters();
    let origin = counter_key(node);

    // Counter uses instantiate a missing zero-valued counter after reset/increment/set.
    // Besides making `counters()` emit one zero instead of empty text, that instance
    // participates in subsequent counter scoping during this document-order pass. Uses
    // in generated-content alternative text are counter uses too: CSS Content gives
    // `<alt-text>` the same counter productions as visual content.
    if !style.ineffective_content_property() {
        if let Content::Items(items) = &counter_style.content {
            for item in items.items.iter() {
                let name = match item {
                    ContentItem::Counter(name, _) | ContentItem::Counters(name, _, _) => {
                        counter_name(name)
                    },
                    _ => continue,
                };
                counter_or_instantiate(counters, &name, origin, depth, resolution);
            }
        }
    }
}

fn apply_counter_properties(
    counters: &mut Vec<CounterInstance>,
    node: ServoLayoutNode<'_>,
    context: &LayoutContext<'_>,
    depth: usize,
    previous_sibling: Option<OpaqueNode>,
    resolution: &mut CounterResolutionState,
) {
    let style = node.style(&context.style_context);
    let counter_style = style.get_counters();
    let origin = counter_key(node);

    for reset in counter_style.counter_reset.iter() {
        instantiate_counter(
            counters,
            counter_name(&reset.name),
            reset.value,
            reset.is_reversed,
            origin,
            depth,
            previous_sibling,
            resolution,
        );
    }

    for increment in counter_style.counter_increment.iter() {
        let name = counter_name(&increment.name);
        let id = {
            let counter = counter_or_instantiate(counters, &name, origin, depth, resolution);
            counter.value = counter.value.saturating_add(increment.value);
            counter.id
        };
        resolution
            .events
            .push((id, CounterOperation::Increment(increment.value)));
    }

    // CSS Lists gives every list item an implicit increment of the special
    // `list-item` counter unless counter-increment explicitly mentions it.
    if style.get_box().display.is_list_item()
        && counter_style
            .counter_increment
            .iter()
            .all(|increment| !is_list_item_counter(&counter_name(&increment.name)))
    {
        let (id, increment) = {
            let counter = counter_or_instantiate(counters, "list-item", origin, depth, resolution);
            let increment = if counter.reversed { -1 } else { 1 };
            counter.value = counter.value.saturating_add(increment);
            (counter.id, increment)
        };
        resolution
            .events
            .push((id, CounterOperation::Increment(increment)));
    }

    for set in counter_style.counter_set.iter() {
        let id = {
            let counter =
                counter_or_instantiate(counters, &counter_name(&set.name), origin, depth, resolution);
            counter.value = set.value;
            counter.id
        };
        resolution.events.push((id, CounterOperation::Set(set.value)));
    }
    instantiate_counter_uses(counters, node, context, depth, resolution);
}

fn simulate_counters_for_node<'dom>(
    node: ServoLayoutNode<'dom>,
    context: &LayoutContext<'_>,
    counters: &mut Vec<CounterInstance>,
    states: &mut CounterStates,
    resolution: &mut CounterResolutionState,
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
        apply_counter_properties(counters, node, context, depth, previous_sibling, resolution);
        snapshot_counter_state(node, counters, states);
    }

    {
        if is_element_with_box {
            // Marker boxes are the first child of a list item, before `::before`, and
            // participate in document-order counter state like other generated boxes.
            if let Some(marker) = marker_pseudo_element_generates_box(node, context) {
                // Counter-reset/increment/set do not apply to `::marker`, but counter uses in
                // its `content` property still participate in counter instantiation and the
                // marker needs a state snapshot for `counter()`/`counters()` resolution.
                instantiate_counter_uses(counters, marker, context, depth + 1, resolution);
                snapshot_counter_state(marker, counters, states);
            }
            if let Some(before) = pseudo_element_generates_box(node, context, PseudoElement::Before)
            {
                apply_counter_properties(counters, before, context, depth + 1, None, resolution);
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
                resolution,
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
                    resolution,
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

    let mut first_pass = CounterResolutionState::default();
    let mut first_states = CounterStates::default();
    let mut counters = Vec::new();
    simulate_counters_for_node(
        root,
        context,
        &mut counters,
        &mut first_states,
        &mut first_pass,
        None,
        0,
    );

    let mut dynamic_initial_values = FxHashMap::default();
    for id in first_pass.dynamic_instances.iter().copied() {
        let mut num = 0i64;
        let mut last_nonzero_increment_negated = 0i64;
        for (event_id, operation) in first_pass.events.iter().copied() {
            if event_id != id {
                continue;
            }
            match operation {
                CounterOperation::Increment(increment) => {
                    let increment_negated = -(increment as i64);
                    if increment_negated != 0 {
                        last_nonzero_increment_negated = increment_negated;
                    }
                    num += increment_negated;
                },
                CounterOperation::Set(value) => {
                    num += value as i64;
                    break;
                },
            }
        }
        num += last_nonzero_increment_negated;
        dynamic_initial_values.insert(id, num.clamp(i32::MIN as i64 + 1, i32::MAX as i64) as i32);
    }

    if dynamic_initial_values.is_empty() {
        return first_states;
    }

    let mut states = CounterStates::default();
    let mut second_pass = CounterResolutionState {
        dynamic_initial_values,
        ..Default::default()
    };
    let mut counters = Vec::new();
    simulate_counters_for_node(
        root,
        context,
        &mut counters,
        &mut states,
        &mut second_pass,
        None,
        0,
    );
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
                let values = counters
                    .iter()
                    .filter(|counter| counter.name == name)
                    .map(|counter| counter.value)
                    .collect::<Vec<_>>();
                if values.is_empty() { vec![0] } else { values }
            })
            .unwrap_or_else(|| vec![0])
    })
}
