/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::RefCell;
use std::fmt::Debug;
use std::iter::repeat;
use std::sync::atomic;
use std::sync::atomic::AtomicU64;

use accesskit::{ActionRequest, HasPopup, NodeId, Role, TextPosition};
use icu_segmenter::GraphemeClusterSegmenter;
use layout_api::{
    AccessibilityActionRequest, AccessibilityDamage, AccessibilityDocumentSelectionEndpoint,
    AccessibilityTextSelectionEndpoints, LayoutNode, NodeRenderingType, node_id_from_scroll_id,
};
use paint_api::display_list::SpatialTreeNodeInfo;
use rustc_hash::{FxHashMap, FxHashSet};
use script::layout_dom::ServoLayoutNode;
use servo_base::Epoch;
use servo_base::print_tree::PrintTree;
use servo_base::text::{AssumeUnder4GB, Utf32CodeUnits};
use servo_config::opts::{self, DiagnosticsLogging, DiagnosticsLoggingOption};
use servo_config::pref;
use style::dom::OpaqueNode;
use webrender_api::ExternalScrollId;
use webrender_api::units::LayoutVector2D;

use super::accessibility_node::{AccessibilityNode, DirtyState, RadioGroupKey};
use crate::ArcRefCell;
use crate::accessibility::{AccessibilityContext, AccessibilityDamageMap};
use crate::dom::NodeExt;

#[derive(Debug, Default)]
pub struct UpdateCounters {
    pub nodes_updated_from_dom: u32,
    pub nodes_updated_from_tree: u32,
    pub nodes_updated_bounds: u32,
    pub nodes_in_tree_update: u32,
}


fn grapheme_index_to_utf32_offset(text: &str, grapheme_index: usize) -> Utf32CodeUnits {
    let mut byte_offset = text.len();
    for (index, boundary) in GraphemeClusterSegmenter::new().segment_str(text).enumerate() {
        if index == grapheme_index {
            byte_offset = boundary;
            break;
        }
    }
    Utf32CodeUnits::length_of(AssumeUnder4GB, &text[..byte_offset])
}

fn translate_text_position(
    tree: &AccessibilityTree,
    target_node: NodeId,
    target_opaque: OpaqueNode,
    position: TextPosition,
) -> Option<AccessibilityDocumentSelectionEndpoint> {
    let node = tree.node_for_id(position.node)?.borrow().clone_accesskit_node();
    let text = if node.is_embedded_object_text_unit() == Some(true) {
        "\u{fffc}"
    } else {
        node.value()?
    };
    let Some(opaque) = tree.id_to_opaque_node.get(&position.node) else {
        let is_empty_virtual_child = node.role() == Role::TextRun &&
            text.is_empty() &&
            tree
                .node_for_id(position.node)
                .and_then(|node| node.borrow().parent())
                .is_some_and(|parent| parent.borrow().id() == target_node);
        return is_empty_virtual_child.then(|| AccessibilityDocumentSelectionEndpoint {
            node: target_opaque,
            offset: Utf32CodeUnits(0),
        });
    };
    Some(AccessibilityDocumentSelectionEndpoint {
        node: *opaque,
        offset: grapheme_index_to_utf32_offset(text, position.character_index),
    })
}


fn accessibility_node_is_within(
    tree: &AccessibilityTree,
    node_id: NodeId,
    ancestor_id: NodeId,
) -> bool {
    let mut current = tree.node_for_id(node_id);
    while let Some(node) = current {
        if node.borrow().id() == ancestor_id {
            return true;
        }
        current = node.borrow().parent();
    }
    false
}

fn translate_document_text_selection(
    tree: &AccessibilityTree,
    target_node: NodeId,
    target_opaque: OpaqueNode,
    selection: accesskit::TextSelection,
) -> Option<AccessibilityTextSelectionEndpoints> {
    let target = tree.node_for_id(target_node)?.borrow().clone_accesskit_node();
    if target.is_content_editable() != Some(true) {
        return None;
    }
    let anchor = translate_text_position(tree, target_node, target_opaque, selection.anchor)?;
    let focus = translate_text_position(tree, target_node, target_opaque, selection.focus)?;
    if !accessibility_node_is_within(tree, selection.anchor.node, target_node) ||
        !accessibility_node_is_within(tree, selection.focus.node, target_node)
    {
        return None;
    }
    Some(AccessibilityTextSelectionEndpoints { anchor, focus })
}

fn set_container_roles_for_item(role: Role) -> &'static [Role] {
    const ARTICLE_CONTAINERS: &[Role] = &[Role::Feed];
    const LIST_ITEM_CONTAINERS: &[Role] = &[Role::List, Role::Group];
    const TREE_ITEM_CONTAINERS: &[Role] = &[Role::Tree, Role::Group];
    const OPTION_CONTAINERS: &[Role] = &[Role::ListBox, Role::Group];
    const MENU_ITEM_CONTAINERS: &[Role] = &[
        Role::Menu,
        Role::MenuBar,
        Role::MenuListPopup,
        Role::Group,
    ];
    const RADIO_CONTAINERS: &[Role] = &[Role::RadioGroup, Role::Group];
    const ROW_CONTAINERS: &[Role] = &[Role::Table, Role::Grid, Role::TreeGrid];
    const TAB_CONTAINERS: &[Role] = &[Role::TabList];

    match role {
        Role::Article => ARTICLE_CONTAINERS,
        Role::ListItem => LIST_ITEM_CONTAINERS,
        Role::TreeItem => TREE_ITEM_CONTAINERS,
        Role::ListBoxOption => OPTION_CONTAINERS,
        Role::MenuItem | Role::MenuItemCheckBox | Role::MenuItemRadio | Role::MenuListOption => {
            MENU_ITEM_CONTAINERS
        },
        Role::RadioButton => RADIO_CONTAINERS,
        Role::Row => ROW_CONTAINERS,
        Role::Tab => TAB_CONTAINERS,
        _ => &[],
    }
}

static LAST_ACCESSIBILITY_NODE_ID: AtomicU64 = AtomicU64::new(0);

/// A retained, internal representation of the accessibility tree for a document.
///
/// [`accesskit`] only provides interchange types for tree updates and action requests, so we need
/// to define our own representation for incremental tree building.
#[derive(Debug)]
pub struct AccessibilityTree {
    /// All nodes currently in the tree as of the most recent update. New nodes are added and stale
    /// nodes are pruned during [`AccessibilityTree::update_tree()`].
    nodes: FxHashMap<NodeId, ArcRefCell<AccessibilityNode>>,
    /// The node which has focus.
    focused_node_id: Option<NodeId>,
    /// A map to allow retrieving the [`AccessibilityNode`] which corresponds to a particular DOM
    /// node, if any.
    ///
    /// This must be kept in sync with [`Self::id_to_opaque_node`].
    opaque_node_to_id: FxHashMap<OpaqueNode, NodeId>,
    /// A map to retrieve the `OpaqueNode` corresponding to a particular [`AccessibilityNode`], if
    /// any.
    ///
    /// This must be kept in sync with [`Self::opaque_node_to_id`].
    id_to_opaque_node: FxHashMap<NodeId, OpaqueNode>,
    /// Sent with each [`accesskit::TreeUpdate`]. This allows this tree to be
    /// [grafted](https://docs.rs/accesskit/latest/accesskit/struct.Node.html#method.tree_id) into
    /// an application's tree.
    tree_id: accesskit::TreeId,
    /// This node's ID is sent with each [`accesskit::TreeUpdate`] to identify the root node.
    /// Also used for any complete tree walk, such as in [`Self::assert_integrity()`] and
    /// [`Self::print()`].
    root_node: Option<ArcRefCell<AccessibilityNode>>,
    /// If any nodes were scrolled since the last update, they are tracked here so that the next
    /// update can update the tree accordingly.
    pending_scroll_updates:
        FxHashMap<ExternalScrollId, (LayoutVector2D, Option<(LayoutVector2D, LayoutVector2D)>)>,
    scroll_ranges: FxHashMap<ExternalScrollId, (LayoutVector2D, LayoutVector2D)>,
    /// Accessibility nodes which own sticky spatial nodes and therefore need their
    /// transforms refreshed when scroll offsets change.
    sticky_nodes: FxHashSet<NodeId>,
    /// Sent to the embedder alongside each [`accesskit::TreeUpdate`], so that the embedder can
    /// drop updates from documents which have been navigated away from.
    embedder_epoch: Epoch,
    /// Pending actions which have been processed from [`accesskit::ActionRequest`]s to retrieve the
    /// [`OpaqueNode`] for the corresponding DOM node.
    /// Any [`OpaqueNode`] in this list corresponds to an [`AccessibilityNode`] which is still in
    /// the tree immediately after the tree has been updated, and therefore should correspond to a
    /// live DOM node.
    pending_actions: Vec<AccessibilityActionRequest>,
    /// Debug options, copied from configuration to this `AccessibilityTree` in order
    /// to avoid having to constantly access the thread-safe global options.
    debug: DiagnosticsLogging,
}

/// Changes which have occurred during the current update, and data required to process the update.
pub(super) struct AccessibilityUpdate<'update> {
    /// Nodes whose internal data has changed within the current update.
    changed_nodes: FxHashSet<NodeId>,
    /// Sent with the initial [`accesskit::TreeUpdate`], and whenever the root node changes.
    /// This is a property of the update, rather than the tree, because it only needs to exist for
    /// updates where one of those two conditions is true.
    accesskit_tree: Option<accesskit::TreeInfo>,
    /// Nodes that changed their relation to the tree within the current update.
    tree_changes: FxHashMap<NodeId, TreeChange>,
    /// Whether the tree's focused node has changed in this update.
    focused_node_changed: bool,
    /// Counters to track how many nodes we've checked for changes or updated in this tree update.
    pub(super) counters: UpdateCounters,

    /// Map of [`NodeId`] to the [`AccessibilityDamage`] which was passed in for that node.
    damage_map: FxHashMap<NodeId, AccessibilityDamage>,
    /// Map of [`NodeId`] to the corresponding [`ServoLayoutNode`]. This is populated for nodes
    /// which have damage, including nodes which are newly added to the accessibility tree.
    dom_node_map: RefCell<FxHashMap<NodeId, ServoLayoutNode<'update>>>,
}

/// Tracks changes to a node's relation to the tree within an update.
///
/// This is used to remove nodes from the accessibility tree's cache when they are no longer in the
/// tree.
#[derive(Debug, PartialEq, Copy, Clone)]
pub(super) enum TreeChange {
    /// The node was newly created in this update.
    New,

    /// The node has been re-parented in this update.
    Moved,

    /// The node has been added to its new parent, but not yet removed from its old
    /// parent.
    ///
    /// When a node is moved within the tree, it must be both removed from its old parent
    /// and added to its new parent within the same update. This may happen in either
    /// order, depending on the relative positions of the node before and after it moves.
    ///
    /// - If a node's new parent is updated before its old parent, the node will be in a
    ///   `TreeChange::PendingMove` state until its old parent is updated. We expect that it
    ///   must later be removed from its old parent, at which point its state will be updated to
    ///   `TreeChange::Moved`.
    /// - If a node's old parent is updated before its new parent, the node will be first
    ///   `TreeChange::Removed` and then `TreeChange::Moved`.
    ///
    /// At the end of the update, we assert that there are no pending moves remaining.
    PendingMove,

    /// The node is no longer a child of its previous parent.
    Removed,
}

impl AccessibilityTree {
    /// See [`Self::tree_id`] and [`Self::embedder_epoch`] for explanations of the parameters.
    pub(crate) fn new(tree_id: accesskit::TreeId, embedder_epoch: Epoch) -> Self {
        Self {
            nodes: FxHashMap::default(),
            focused_node_id: None,
            opaque_node_to_id: FxHashMap::default(),
            id_to_opaque_node: FxHashMap::default(),
            tree_id,
            root_node: None,
            pending_scroll_updates: FxHashMap::default(),
            scroll_ranges: FxHashMap::default(),
            sticky_nodes: FxHashSet::default(),
            embedder_epoch,
            pending_actions: vec![],
            debug: opts::get().debug.clone(),
        }
    }

    /// Update this tree based on the current state of the given DOM tree, and if anything changed,
    /// return an [`accesskit::TreeUpdate`] representing what changed.
    pub(crate) fn update_tree<'update>(
        &mut self,
        root_dom_node: &ServoLayoutNode<'update>,
        damage_from_dom: AccessibilityDamageMap<'update>,
        action_requests: Vec<ActionRequest>,
        context: AccessibilityContext<'update>,
    ) -> (Option<accesskit::TreeUpdate>, UpdateCounters) {
        let mut update = AccessibilityUpdate::new(damage_from_dom, self);

        self.ensure_root_node(root_dom_node, &context, &mut update);

        self.apply_changes_from_dom_tree(&context, &mut update);

        self.update_focused_node(context.focused_element, &mut update);

        self.handle_pending_scroll_updates(&context, &mut update);

        self.update_tree_wide_properties(&mut update);

        update.finalize(
            self,
            context.rooted_nodes_for_integrity_check,
            action_requests,
        )
    }

    /// Add all given scroll updates to [`Self::pending_scroll_updates`].
    /// See [`Self::handle_pending_scroll_updates()`].
    pub(crate) fn add_pending_scroll_updates(
        &mut self,
        scroll_states: FxHashMap<ExternalScrollId, LayoutVector2D>,
    ) {
        self.pending_scroll_updates.extend(
            scroll_states
                .into_iter()
                .map(|(id, offset)| (id, (offset, self.scroll_ranges.get(&id).copied()))),
        );
    }

    /// Add the given scroll update to [`Self::pending_scroll_updates`].
    /// See [`Self::handle_pending_scroll_updates()`].
    pub(crate) fn add_pending_scroll_update(
        &mut self,
        external_scroll_id: ExternalScrollId,
        offset: LayoutVector2D,
    ) {
        let range = self.scroll_ranges.get(&external_scroll_id).copied();
        self.pending_scroll_updates
            .insert(external_scroll_id, (offset, range));
    }

    /// Get the node corresponding to the root DOM node, and set it as this tree's root. If the root
    /// node is newly created, which probably means this accessibility tree is newly created, append
    /// an `AccessibilityDamage::Rebuild` value for it to `damage_from_dom`.
    fn ensure_root_node<'update>(
        &mut self,
        root_dom_node: &ServoLayoutNode<'update>,
        context: &AccessibilityContext<'update>,
        update: &mut AccessibilityUpdate<'update>,
    ) {
        let (root_id, root_node) = self.get_or_create_node(root_dom_node, update);
        if update.is_new(&root_id) {
            // We're going to rebuild the whole tree, so ignore any incoming damage.
            update.clear_damage();
            update.insert_damage(root_id, AccessibilityDamage::all());
            update.insert_dom_node(root_id, *root_dom_node);
        }
        // Scroll ranges can change whenever layout runs, even when the root node is not new.
        // Serialization is comparison-based, so unchanged scrollers do not produce extra updates.
        self.populate_pending_scroll_updates_from_scroll_tree(context);

        update.accesskit_tree = Some(accesskit::TreeInfo::new(root_id));

        self.root_node = Some(root_node);
    }

    /// Update all nodes with damage tracked in `update` based on their `AccessibilityDamage`. If
    /// any [`LocalAccessibilityDamage`] results from the update, propagate
    /// [`LocalAccessibilityDamage::SubtreeChanged`] to its ancestors.
    fn apply_changes_from_dom_tree(
        &mut self,
        context: &AccessibilityContext,
        update: &mut AccessibilityUpdate,
    ) {
        let Some(damage_root_id) = self.mark_nodes_and_ancestors_dirty(update) else {
            return;
        };
        let damage_root = self.assert_node_for_id(&damage_root_id);
        let hidden = false;
        let local_damage = damage_root.borrow_mut().update_subtree(
            damage_root.clone(),
            AccessibilityDamage::empty(),
            hidden,
            context,
            self,
            update,
        );

        damage_root.borrow().update_ancestors(local_damage, update);
    }

    /// Collect live nodes and relationship targets in tree order. This makes
    /// resolution deterministic even when a document contains duplicate ids.
    fn collect_live_tree_nodes(
        &self,
        node: &ArcRefCell<AccessibilityNode>,
        update: &AccessibilityUpdate,
        ids_to_node_ids: &mut FxHashMap<String, NodeId>,
        live_node_ids: &mut FxHashSet<NodeId>,
        ordered_live_node_ids: &mut Vec<NodeId>,
    ) {
        let (node_id, dom_id, child_ids) = {
            let node = node.borrow();
            (node.id(), node.dom_id().map(str::to_owned), node.child_ids().to_vec())
        };
        if matches!(update.tree_changes.get(&node_id), Some(TreeChange::Removed)) {
            return;
        }
        live_node_ids.insert(node_id);
        ordered_live_node_ids.push(node_id);
        if let Some(dom_id) = dom_id {
            ids_to_node_ids.entry(dom_id).or_insert(node_id);
        }
        for child_id in child_ids {
            if let Some(child) = self.nodes.get(&child_id) {
                self.collect_live_tree_nodes(
                    child,
                    update,
                    ids_to_node_ids,
                    live_node_ids,
                    ordered_live_node_ids,
                );
            }
        }
    }

    fn find_internal_select_focused_descendant(
        &self,
        root: &AccessibilityNode,
    ) -> Option<NodeId> {
        let mut pending = root.child_ids().to_vec();
        while let Some(node_id) = pending.pop() {
            let Some(node) = self.nodes.get(&node_id) else {
                continue;
            };
            let (focused, children) = {
                let node = node.borrow();
                (
                    node.is_internal_select_listbox_focused_option(),
                    node.child_ids().to_vec(),
                )
            };
            if focused {
                return Some(node_id);
            }
            pending.extend(children);
        }
        None
    }

    /// Resolve tree-wide properties after all damaged nodes have been updated.
    /// Relationship targets and set containers can be created or removed independently
    /// of the source, so these are not resolved during per-node serialization.
    fn update_tree_wide_properties(&mut self, update: &mut AccessibilityUpdate) {
        let mut ids_to_node_ids = FxHashMap::default();
        let mut live_node_ids = FxHashSet::default();
        let mut ordered_live_node_ids = Vec::new();
        if let Some(root) = self.root_node.clone() {
            self.collect_live_tree_nodes(
                &root,
                update,
                &mut ids_to_node_ids,
                &mut live_node_ids,
                &mut ordered_live_node_ids,
            );
        }

        for (node_id, node) in &self.nodes {
            if !live_node_ids.contains(node_id) {
                continue;
            }
            let mut node = node.borrow_mut();
            if node.resolve_dom_relationships(|id| ids_to_node_ids.get(id).copied()) {
                update.add(&mut node);
            }
        }

        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (is_native_select, focused_descendant) = {
                let node = node.borrow();
                let is_native_select =
                    node.role() == Role::ListBox && node.is_native_select_element();
                let focused_descendant = if is_native_select {
                    self.find_internal_select_focused_descendant(&node)
                } else {
                    None
                };
                (is_native_select, focused_descendant)
            };
            if !is_native_select {
                continue;
            }
            let mut node = node.borrow_mut();
            if node.set_internal_active_descendant(focused_descendant) {
                update.add(&mut node);
            }
        }

        let mut popup_sources: FxHashMap<NodeId, NodeId> = FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (has_popup, controls) = {
                let node = node.borrow();
                (
                    node.accessibility_has_popup(),
                    node.accessibility_controls().to_vec(),
                )
            };
            let Some(has_popup) = has_popup else {
                continue;
            };
            for target_id in controls {
                if popup_sources.contains_key(&target_id) {
                    continue;
                }
                let Some(target) = self.nodes.get(&target_id) else {
                    continue;
                };
                let target_role = target.borrow().role();
                let target_matches_popup_type = match has_popup {
                    HasPopup::Menu => target_role == Role::Menu,
                    HasPopup::Listbox => target_role == Role::ListBox,
                    HasPopup::Tree => target_role == Role::Tree,
                    HasPopup::Grid => target_role == Role::Grid,
                    HasPopup::Dialog => target_role == Role::Dialog,
                };
                if target_matches_popup_type {
                    popup_sources.insert(target_id, *node_id);
                }
            }
        }

        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let mut node = node.borrow_mut();
            if node.update_popup_for(popup_sources.get(node_id).copied()) {
                update.add(&mut node);
            }
        }

        let mut set_sizes = FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (size, item_role, mut ancestor) = {
                let node = node.borrow();
                (node.aria_set_size(), node.role(), node.parent())
            };
            let Some(size) = size else {
                continue;
            };
            let container_roles = set_container_roles_for_item(item_role);
            if container_roles.is_empty() {
                continue;
            }
            while let Some(current) = ancestor {
                let (current_id, role, parent) = {
                    let current = current.borrow();
                    (current.id(), current.role(), current.parent())
                };
                if container_roles.contains(&role) {
                    set_sizes.entry(current_id).or_insert(size);
                    break;
                }
                ancestor = parent;
            }
        }

        #[derive(Clone, Eq, Hash, PartialEq)]
        enum RadioGrouping {
            Native(RadioGroupKey, Option<NodeId>),
            Container(NodeId),
            Singleton(NodeId),
        }

        let mut owned_radio_containers = FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let node = node.borrow();
            if node.role() != Role::RadioGroup {
                continue;
            }
            for owned in node.accessibility_owns() {
                owned_radio_containers.entry(*owned).or_insert(*node_id);
            }
        }

        let mut radio_groupings = FxHashMap::default();
        let mut radio_groups: FxHashMap<RadioGrouping, Vec<NodeId>> = FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (key, mut ancestor) = {
                let node = node.borrow();
                if node.role() != Role::RadioButton {
                    continue;
                }
                (node.radio_group_key().cloned(), node.parent())
            };
            let grouping = if let Some(key) = key {
                // A missing or empty name puts a native radio button in a singleton group.
                RadioGrouping::Native(key.clone(), key.0.is_none().then_some(*node_id))
            } else {
                let mut container = None;
                while let Some(current) = ancestor {
                    let (current_id, role, parent) = {
                        let current = current.borrow();
                        (current.id(), current.role(), current.parent())
                    };
                    if role == Role::RadioGroup {
                        container = Some(current_id);
                        break;
                    }
                    ancestor = parent;
                }
                if let Some(owner) = owned_radio_containers.get(node_id) {
                    RadioGrouping::Container(*owner)
                } else {
                    container.map_or(RadioGrouping::Singleton(*node_id), RadioGrouping::Container)
                }
            };
            radio_groupings.insert(*node_id, grouping.clone());
            radio_groups.entry(grouping).or_default().push(*node_id);
        }

        let mut list_items_by_container: FxHashMap<NodeId, Vec<(NodeId, usize)>> =
            FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (role, mut ancestor) = {
                let node = node.borrow();
                (node.role(), node.parent())
            };
            if role != Role::ListItem {
                continue;
            }
            let mut item_container = None;
            let mut nesting_depth = 0usize;
            while let Some(current) = ancestor {
                let (current_id, role, parent) = {
                    let current = current.borrow();
                    (current.id(), current.role(), current.parent())
                };
                if set_container_roles_for_item(Role::ListItem).contains(&role) {
                    nesting_depth += 1;
                    if item_container.is_none() {
                        item_container = Some(current_id);
                    }
                }
                ancestor = parent;
            }
            if let Some(container) = item_container {
                list_items_by_container
                    .entry(container)
                    .or_default()
                    .push((*node_id, nesting_depth));
            }
        }

        let mut listbox_options_by_container: FxHashMap<NodeId, Vec<NodeId>> =
            FxHashMap::default();
        for node_id in &ordered_live_node_ids {
            let Some(node) = self.nodes.get(node_id) else {
                continue;
            };
            let (role, mut ancestor) = {
                let node = node.borrow();
                (node.role(), node.parent())
            };
            if role != Role::ListBoxOption {
                continue;
            }
            let mut option_container = None;
            while let Some(current) = ancestor {
                let (current_id, role, parent) = {
                    let current = current.borrow();
                    (current.id(), current.role(), current.parent())
                };
                if role == Role::ListBox {
                    option_container = Some(current_id);
                    break;
                }
                ancestor = parent;
            }
            if let Some(container) = option_container {
                listbox_options_by_container
                    .entry(container)
                    .or_default()
                    .push(*node_id);
            }
        }

        let mut inferred_positions = FxHashMap::default();
        let mut inferred_levels = FxHashMap::default();
        for (container, items) in list_items_by_container {
            set_sizes.entry(container).or_insert(items.len());
            for (index, (item, nesting_depth)) in items.into_iter().enumerate() {
                inferred_positions.insert(item, index);
                inferred_levels.insert(item, nesting_depth.saturating_sub(1));
            }
        }
        for (container, options) in listbox_options_by_container {
            set_sizes.entry(container).or_insert(options.len());
            for (index, option) in options.into_iter().enumerate() {
                inferred_positions.insert(option, index);
            }
        }

        for node_id in ordered_live_node_ids {
            let Some(node) = self.nodes.get(&node_id) else {
                continue;
            };
            let mut node = node.borrow_mut();
            if node.update_size_of_set(set_sizes.get(&node_id).copied()) {
                update.add(&mut node);
            }
            if matches!(node.role(), Role::ListItem | Role::ListBoxOption) &&
                node.aria_pos_in_set().is_none() &&
                node.update_position_in_set(inferred_positions.get(&node_id).copied())
            {
                update.add(&mut node);
            }
            if node.role() == Role::ListItem {
                let level = node
                    .aria_level()
                    .map(|level| level - 1)
                    .or_else(|| inferred_levels.get(&node_id).copied());
                if node.update_level(level) {
                    update.add(&mut node);
                }
            }
            let radio_group_members = if node.role() == Role::RadioButton {
                radio_groupings
                    .get(&node_id)
                    .and_then(|grouping| radio_groups.get(grouping))
                    .cloned()
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
            if node.update_radio_group(radio_group_members) {
                update.add(&mut node);
            }
            let member_of = if node.role() == Role::RadioButton {
                match radio_groupings.get(&node_id) {
                    Some(RadioGrouping::Container(container)) => Some(*container),
                    _ => None,
                }
            } else {
                None
            };
            if node.update_member_of(member_of) {
                update.add(&mut node);
            }
        }
    }

    pub(super) fn update_sticky_node_membership(
        &mut self,
        node_id: NodeId,
        sticky_owner_fragment_id: Option<u64>,
    ) {
        if sticky_owner_fragment_id.is_some() {
            self.sticky_nodes.insert(node_id);
        } else {
            self.sticky_nodes.remove(&node_id);
        }
    }

    /// Read all scroll offsets directly from the scroll tree, and use them to populate
    /// [`Self::pending_scroll_updates`].
    /// This will clear any previous pending scroll updates, as the scroll tree contains all scroll
    /// information.
    fn populate_pending_scroll_updates_from_scroll_tree(&mut self, context: &AccessibilityContext) {
        let scroll_tree = &context.stacking_context_tree.paint_info.scroll_tree;
        let scroll_updates: FxHashMap<_, _> = scroll_tree
            .nodes
            .iter()
            .filter_map(|node| match node.info {
                SpatialTreeNodeInfo::Scroll(ref info) => {
                    let offset = info.offset;
                    let range = info.scroll_range();
                    Some((info.external_id, (offset, range)))
                },
                _ => None,
            })
            .collect();
        self.scroll_ranges = scroll_updates
            .iter()
            .map(|(id, (_, range))| (*id, *range))
            .collect();
        self.pending_scroll_updates = scroll_updates
            .into_iter()
            .map(|(id, (offset, range))| (id, (offset, Some(range))))
            .collect();
    }

    /// For each entry in [`Self::pending_scroll_updates`], set the scroll offset on the
    /// [`AccessibilityNode`] corresponding to its [`ExternalScrollId`], if any.
    /// This sets a transformation on every direct child of the scrolled node.
    ///
    /// This should be called after the tree has been updated, so that we can be sure not to miss
    /// any newly-added nodes.
    fn handle_pending_scroll_updates(
        &mut self,
        context: &AccessibilityContext,
        update: &mut AccessibilityUpdate,
    ) {
        let pending_scroll_updates = std::mem::take(&mut self.pending_scroll_updates);
        for (opaque, offset, range) in
            pending_scroll_updates
                .into_iter()
                .filter_map(|(scroll_id, (translate, range))| {
                    if scroll_id.is_root() {
                        let root_node_opaque =
                            self.root_node.as_ref()?.clone().borrow().opaque_node()?;
                        return Some((root_node_opaque, translate, range));
                    }
                    let node_id = node_id_from_scroll_id(scroll_id.0 as usize);
                    let opaque = OpaqueNode(node_id);
                    Some((opaque, translate, range))
                })
        {
            let Some(node) = self.node_for_opaque(opaque) else {
                continue;
            };
            let listbox_metadata_target = {
                let node = node.borrow();
                node.parent().and_then(|parent| {
                    let parent_ref = parent.borrow();
                    (parent_ref.is_native_select_element() && parent_ref.role() == Role::ListBox)
                        .then(|| parent.clone())
                })
            };
            node.borrow_mut().set_scroll_offset(offset, range, update);
            if let Some(listbox) = listbox_metadata_target {
                listbox
                    .borrow_mut()
                    .set_scroll_metadata(offset, range, update);
            }
        }

        let sticky_nodes: Vec<_> = self.sticky_nodes.iter().copied().collect();
        for node_id in sticky_nodes {
            let Some(node) = self.nodes.get(&node_id).cloned() else {
                self.sticky_nodes.remove(&node_id);
                continue;
            };
            let mut node = node.borrow_mut();
            node.refresh_sticky_transform(context);
            if node.dirty_state().updated() {
                update.add(&mut node);
            }
        }
    }

    /// Given an iterator of `NodeId`s corresponding to nodes which have received some damage from
    /// the DOM:
    /// - mark each node as [`DirtyState::Dirty`];
    /// - mark all of each node's ancestors as [`DirtyState::HasDirtyDescendants`];
    /// - find the lowest common ancestor node of all the damaged nodes;
    /// - remove the [`DirtyState::HasDirtyDescendants`] flag on nodes between the common ancestor
    ///   and the root;
    /// - return the common ancestor.
    fn mark_nodes_and_ancestors_dirty(
        &mut self,
        update: &mut AccessibilityUpdate,
    ) -> Option<NodeId> {
        let mut dirty_node_ids = update.damage_map.keys();

        // An ordered list of common ancestors for the nodes seen so far, from shallowest to
        // deepest. At the end of the loop, the lowest common ancestor is the last node in this vec.
        let mut common_ancestors: Vec<NodeId> = Vec::new();

        {
            // Initialize the list of potential common ancestors.
            let node_id = dirty_node_ids.next()?;
            update.collect_dom_node_ancestors(node_id, self);
            let first_node = self.assert_node_for_id(node_id);
            let mut first_node = first_node.borrow_mut();
            first_node.add_dirty_state(DirtyState::HasDamage);
            common_ancestors.push(first_node.id());
            common_ancestors.extend(first_node.ancestors().map(|ancestor| {
                let mut ancestor = ancestor.borrow_mut();
                ancestor.add_dirty_state(DirtyState::DescendantHasDamage);
                ancestor.id()
            }));
            common_ancestors.reverse();
        }

        let mut truncate_ancestors = |node: &AccessibilityNode| -> bool {
            if node.dirty_state().descendant_has_damage() {
                if let Some(pos) = common_ancestors.iter().position(|&id| id == node.id()) {
                    common_ancestors.truncate(pos + 1);
                }
                return true;
            }
            false
        };

        for node_id in dirty_node_ids {
            let node = self.assert_node_for_id(node_id);
            let mut node = node.borrow_mut();
            node.add_dirty_state(DirtyState::HasDamage);

            if truncate_ancestors(&node) {
                continue;
            }

            for ancestor in node.ancestors() {
                let mut ancestor = ancestor.borrow_mut();

                // If we find an ancestor we've already seen, discard any potential ancestors deeper
                // than this one, and go on to the next dirty node.
                if truncate_ancestors(&ancestor) {
                    break;
                }

                ancestor.add_dirty_state(DirtyState::DescendantHasDamage);
            }
        }

        let lowest_common_ancestor = common_ancestors.pop();

        for ancestor_id in common_ancestors {
            let ancestor = self.assert_node_for_id(&ancestor_id);
            ancestor
                .borrow_mut()
                .remove_dirty_state(DirtyState::DescendantHasDamage);
        }

        lowest_common_ancestor
    }

    fn update_focused_node(
        &mut self,
        focused_element: Option<OpaqueNode>,
        update: &mut AccessibilityUpdate,
    ) {
        let mut focused_node_id = None;
        if let Some(focused_element) = focused_element &&
            let Some(node_id) = self.existing_id_for_opaque(focused_element) &&
            let Some(focused_node) = self.node_for_id(node_id)
        {
            let focused_node = focused_node.borrow();
            if focused_node.role() == Role::GenericContainer {
                // Avoid moving focus to a node which is effectively hidden from accessibility, but
                // don't reset focus to the root node either.
                focused_node_id = self.focused_node_id;
            } else {
                focused_node_id = Some(focused_node.id());
            }
        }

        if focused_node_id == self.focused_node_id {
            return;
        }

        update.focused_node_changed = true;
        self.focused_node_id = focused_node_id;
    }

    pub(super) fn focused_node_id(&self) -> Option<NodeId> {
        self.focused_node_id
    }

    fn default_focused_node_id(&self) -> NodeId {
        let root = self
            .root_node
            .as_ref()
            .expect("Root node must be set")
            .clone();
        let root_id = root.borrow().id();
        if root.borrow().role() != Role::GenericContainer {
            return root_id;
        }
        let mut pending: Vec<_> = root.borrow().children().cloned().collect();
        while let Some(node) = pending.pop() {
            let node_ref = node.borrow();
            if node_ref.role() == Role::RootWebArea {
                return node_ref.id();
            }
            pending.extend(node_ref.children().cloned());
        }
        root_id
    }

    pub(super) fn get_or_create_node(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
        update: &mut AccessibilityUpdate,
    ) -> (NodeId, ArcRefCell<AccessibilityNode>) {
        let id = self.get_or_create_id_for_opaque(dom_node.opaque());
        let node_ref = self.get_or_create_node_with_id(id, update);

        if update.is_new(&id) {
            let mut node = node_ref.borrow_mut();
            node.initialize_from_dom_node(dom_node);
            update.insert_damage(id, AccessibilityDamage::all());
            node.add_dirty_state(DirtyState::HasDamage);
        }

        (id, node_ref)
    }

    pub(super) fn create_virtual_node(
        &mut self,
        update: &mut AccessibilityUpdate,
    ) -> (NodeId, ArcRefCell<AccessibilityNode>) {
        let id = LAST_ACCESSIBILITY_NODE_ID
            .fetch_add(1, atomic::Ordering::SeqCst)
            .into();
        let node = self.get_or_create_node_with_id(id, update);
        (id, node)
    }

    pub(crate) fn accesskit_node_for_dom_node(
        &self,
        dom_node: &ServoLayoutNode,
    ) -> Option<accesskit::Node> {
        let node = self.node_for_opaque(dom_node.opaque())?;
        Some(node.borrow().clone_accesskit_node())
    }

    fn get_or_create_node_with_id(
        &mut self,
        id: NodeId,
        update: &mut AccessibilityUpdate,
    ) -> ArcRefCell<AccessibilityNode> {
        if let Some(node) = self.nodes.get(&id) {
            return node.clone();
        }

        let node = ArcRefCell::new(AccessibilityNode::new(id));
        update.set_tree_state_change(id, TreeChange::New);
        self.nodes.insert(id, node.clone());

        node
    }

    fn node_for_id(&self, id: NodeId) -> Option<ArcRefCell<AccessibilityNode>> {
        self.nodes.get(&id).cloned()
    }

    fn assert_node_for_id(&self, id: &NodeId) -> ArcRefCell<AccessibilityNode> {
        let Some(node) = self.nodes.get(id) else {
            panic!("{id:?} does not exist in tree");
        };
        node.clone()
    }

    fn node_for_opaque(&self, opaque: OpaqueNode) -> Option<ArcRefCell<AccessibilityNode>> {
        self.nodes
            .get(&self.existing_id_for_opaque(opaque)?)
            .cloned()
    }

    /// Consume the [`AccessibilityUpdate`] by deleting all nodes it detected as being removed from
    /// the tree.
    fn drop_removed_nodes(
        &mut self,
        mut update: AccessibilityUpdate,
        mut rooted_nodes_for_integrity_check: Option<FxHashSet<OpaqueNode>>,
    ) {
        if let Some(rooted_nodes) = rooted_nodes_for_integrity_check.as_mut() {
            self.assert_removed_nodes_were_rooted(&update, rooted_nodes);
        }

        let mut ids_to_remove: Vec<_> = update
            .tree_changes
            .iter()
            .filter_map(|(id, change)| match change {
                TreeChange::Removed => Some(id),
                TreeChange::PendingMove => None,
                TreeChange::New => None,
                TreeChange::Moved => None,
            })
            .cloned()
            .collect();

        while let Some(id) = ids_to_remove.pop() {
            if update.tree_changes.get(&id) == Some(&TreeChange::PendingMove) {
                // Mark the move as completed by marking the node as removed from its old position.
                update.set_tree_state_change(id, TreeChange::Removed);

                // Since this node is actually moved, don't continue removing its subtree.
                continue;
            }

            if let Some(opaque_node) = self.id_to_opaque_node.remove(&id) {
                self.opaque_node_to_id.remove(&opaque_node);
            }
            let node = self.nodes.remove(&id).expect("Node {id:?} already removed");
            self.sticky_nodes.remove(&id);
            ids_to_remove.extend(node.borrow().child_ids());
        }

        update
            .tree_changes
            .drain()
            .for_each(|(id, change)| match change {
                TreeChange::PendingMove => unreachable!(
                    "Pending move found for node id {id:?} when draining tree state changes"
                ),
                TreeChange::Removed => (),
                TreeChange::New => (),
                TreeChange::Moved => (),
            });

        if let Some(rooted_nodes) = rooted_nodes_for_integrity_check {
            self.assert_remaining_rooted_nodes_not_in_tree(rooted_nodes);
        }

        if self
            .debug
            .is_enabled(DiagnosticsLoggingOption::AccessibilityTree)
        {
            self.print();
        }

        if pref!(expensive_accessibility_test_assertions_enabled) {
            self.assert_integrity();
        }
    }

    /// If we got `rooted_nodes` from the document's `AccessibilityData`, assert that every node we
    /// marked as `TreeChange::Removed` during this update was rooted.
    fn assert_removed_nodes_were_rooted(
        &mut self,
        update: &AccessibilityUpdate,
        rooted_nodes: &mut FxHashSet<OpaqueNode>,
    ) {
        debug_assert!(pref!(expensive_accessibility_test_assertions_enabled));
        for (id, change) in update.tree_changes.iter() {
            if change == &TreeChange::Removed {
                let Some(&opaque_node) = self.id_to_opaque_node.get(id) else {
                    // Synthetic accessibility nodes are not rooted DOM nodes.
                    continue;
                };
                assert!(
                    rooted_nodes.remove(&opaque_node),
                    "Node removed from accessibility tree wasn't rooted: id {id:?}"
                );
            };
        }
    }

    /// If we got `rooted_nodes` from the document's `AccessibilityData`, assert that any nodes
    /// which were rooted but not marked as `TreeChange::Removed` are no longer in the tree after
    /// dropping all nodes which were removed from the tree. They may have been part of a subtree
    /// which was marked `TreeChange::Removed` on an ancestor node, or may have never made it into
    /// the accessibility tree to begin with.
    fn assert_remaining_rooted_nodes_not_in_tree(&self, rooted_nodes: FxHashSet<OpaqueNode>) {
        for leftover_node in rooted_nodes {
            assert!(
                !self.opaque_node_to_id.contains_key(&leftover_node),
                "Found node removed from DOM tree but not accessibility tree: {:#x}",
                leftover_node.0
            );
        }
    }

    fn get_or_create_id_for_opaque(&mut self, opaque: OpaqueNode) -> NodeId {
        let id = self.opaque_node_to_id.entry(opaque).or_insert_with(|| {
            let id = LAST_ACCESSIBILITY_NODE_ID
                .fetch_add(1, atomic::Ordering::SeqCst)
                .into();
            self.id_to_opaque_node.insert(id, opaque);
            id
        });
        *id
    }

    pub(super) fn existing_id_for_opaque(&self, opaque: OpaqueNode) -> Option<NodeId> {
        self.opaque_node_to_id.get(&opaque).cloned()
    }

    pub(crate) fn embedder_epoch(&self) -> Epoch {
        self.embedder_epoch
    }

    pub(crate) fn take_pending_actions(&mut self) -> Vec<AccessibilityActionRequest> {
        std::mem::take(&mut self.pending_actions)
    }

    /// Assert that the tree is a tree without any dangling references or orphaned nodes.
    ///
    /// For accessibility tests only, because it’s expensive.
    fn assert_integrity(&self) {
        debug_assert!(pref!(expensive_accessibility_test_assertions_enabled));
        let Some(root_node) = self.root_node.clone() else {
            return;
        };

        // Traverse the tree from the given root.
        // `nodes` is a Vec of pairs of nodes and their expected parents.
        let mut nodes = vec![(root_node, None)];
        let mut seen_node_ids = FxHashSet::default();
        while let Some((node, expected_parent)) = nodes.pop() {
            let node = node.borrow();

            // If this fails, then the tree is not a tree at all.
            assert!(
                seen_node_ids.insert(node.id()),
                "Tree contains {:?} in multiple places",
                node.id()
            );

            node.assert_integrity(expected_parent);

            // assert_node_for_id() here double-checks that the node hasn't been incorrectly evicted
            // from the map while it's still retained as a child node.
            let weak_node = Some(self.assert_node_for_id(&node.id()).downgrade());
            nodes.extend(node.children().cloned().zip(repeat(weak_node)));
        }

        // If this fails, then the tree has orphaned nodes (a leak).
        // If a node has been incorrectly removed from the map, that will be caught above.
        assert_eq!(seen_node_ids, self.nodes.keys().copied().collect());
    }

    fn print(&self) {
        let Some(root_node) = self.root_node.clone() else {
            return;
        };

        let mut print_tree = PrintTree::new("Accessibility Tree");
        root_node.borrow().print(&mut print_tree, self);
        print_tree.end_level();
    }
}

#[expect(unsafe_code)]
fn add_display_contents_layout_damage(dom_damage: &mut AccessibilityDamageMap<'_>) {
    let layout_damaged_nodes: Vec<_> = dom_damage
        .values()
        .filter(|(_dom_node, damage)| damage.intersects(AccessibilityDamage::Layout))
        .map(|(dom_node, _damage)| *dom_node)
        .collect();

    for dom_node in layout_damaged_nodes {
        let mut parent = unsafe { dom_node.dangerous_flat_tree_parent() };
        while let Some(node) = parent {
            if matches!(node.rendering_type(), NodeRenderingType::DelegatesRendering) {
                dom_damage
                    .entry(node.opaque())
                    .or_insert((node, AccessibilityDamage::empty()))
                    .1
                    .insert(AccessibilityDamage::Layout);
            }
            parent = unsafe { node.dangerous_flat_tree_parent() };
        }
    }
}

impl<'update> AccessibilityUpdate<'update> {
    fn new(mut dom_damage: AccessibilityDamageMap<'update>, tree: &AccessibilityTree) -> Self {
        add_display_contents_layout_damage(&mut dom_damage);
        let damage_map = dom_damage
            .iter()
            .filter_map(|(&opaque, &(_dom_node, damage))| {
                let id = tree.existing_id_for_opaque(opaque)?;
                Some((id, damage))
            })
            .collect();
        let dom_node_map = dom_damage
            .into_iter()
            .filter_map(|(opaque, (dom_node, _damage))| {
                let id = tree.existing_id_for_opaque(opaque)?;
                Some((id, dom_node))
            })
            .collect();
        Self {
            changed_nodes: FxHashSet::default(),
            accesskit_tree: None,
            tree_changes: FxHashMap::default(),
            focused_node_changed: false,
            counters: UpdateCounters::default(),
            damage_map,
            dom_node_map: RefCell::new(dom_node_map),
        }
    }

    pub(super) fn add(&mut self, node: &mut AccessibilityNode) {
        self.changed_nodes.insert(node.id());
        node.remove_dirty_state(DirtyState::Updated);
    }

    pub(super) fn set_tree_state_change(&mut self, node_id: NodeId, change: TreeChange) {
        let old_change = self.tree_changes.get(&node_id);

        assert!(
            change != TreeChange::Moved,
            "Incoming change must never be Moved"
        );

        let resolved_change = old_change
            .map(|old_change| match (old_change, change) {
                (TreeChange::PendingMove, TreeChange::Removed) => TreeChange::Moved,
                (TreeChange::Removed, TreeChange::PendingMove) => TreeChange::Moved,
                _ => {
                    unreachable!("Logically impossible state change: {old_change:?} → {change:?}")
                },
            })
            .unwrap_or(change);

        self.tree_changes.insert(node_id, resolved_change);
    }

    pub(super) fn is_new(&mut self, node_id: &NodeId) -> bool {
        self.tree_changes.get(node_id) == Some(&TreeChange::New)
    }

    /// Consume this `AccessibilityUpdate`, producing an [`accesskit::TreeUpdate`] if there have
    /// been any changes to `tree`.
    /// This will pass `self` into [`AccessibilityTree::remove_stale_nodes()`] to consume
    /// [`Self::tree_changes`].
    fn finalize(
        mut self,
        tree: &mut AccessibilityTree,
        rooted_nodes_for_integrity_check: Option<FxHashSet<OpaqueNode>>,
        action_requests: Vec<ActionRequest>,
    ) -> (Option<accesskit::TreeUpdate>, UpdateCounters) {
        let mut tree_update = None;
        let mut counters = std::mem::take(&mut self.counters);
        if !self.changed_nodes.is_empty() ||
            self.accesskit_tree.is_some() ||
            self.focused_node_changed
        {
            let changed_nodes = std::mem::take(&mut self.changed_nodes);
            let accesskit_tree = std::mem::take(&mut self.accesskit_tree);

            tree.drop_removed_nodes(self, rooted_nodes_for_integrity_check);

            let changed_nodes: Vec<_> = changed_nodes
                .into_iter()
                .filter_map(|id| Some((id, tree.node_for_id(id)?.borrow().clone_accesskit_node())))
                .collect();

            counters.nodes_in_tree_update = changed_nodes.len().try_into().unwrap_or_default();

            let focus = tree
                .focused_node_id
                .unwrap_or_else(|| tree.default_focused_node_id());
            tree_update = Some(accesskit::TreeUpdate {
                // Filter out any nodes which were both changed and removed.
                nodes: changed_nodes,
                tree: accesskit_tree,
                focus,
                tree_id: tree.tree_id,
            });
        } else {
            assert!(self.tree_changes.is_empty());
        }

        for action in action_requests {
            assert_eq!(
                action.target_tree, tree.tree_id,
                "Got action with wrong tree ID: {action:?}"
            );
            let Some(&opaque) = tree.id_to_opaque_node.get(&action.target_node) else {
                // If the action is on a node which has been dropped, silently drop the action.
                continue;
            };
            let document_text_selection = match &action.data {
                Some(accesskit::ActionData::SetTextSelection(selection)) => {
                    translate_document_text_selection(tree, action.target_node, opaque, *selection)
                },
                _ => None,
            };
            let dom_action_request = AccessibilityActionRequest {
                action: action.action,
                target: opaque,
                data: action.data,
                document_text_selection,
            };
            tree.pending_actions.push(dom_action_request);
        }

        (tree_update, counters)
    }

    fn clear_damage(&mut self) {
        self.damage_map.clear();
    }

    fn insert_damage(&mut self, node_id: NodeId, damage: AccessibilityDamage) {
        self.damage_map.insert(node_id, damage);
    }

    pub(super) fn take_damage(&mut self, node_id: &NodeId) -> AccessibilityDamage {
        self.damage_map
            .remove(node_id)
            .unwrap_or(AccessibilityDamage::empty())
    }

    pub(super) fn insert_dom_node(&self, node_id: NodeId, dom_node: ServoLayoutNode<'update>) {
        self.dom_node_map.borrow_mut().insert(node_id, dom_node);
    }

    pub(super) fn take_dom_node(&mut self, node_id: &NodeId) -> Option<ServoLayoutNode<'update>> {
        self.dom_node_map.borrow_mut().remove(node_id)
    }

    #[expect(unsafe_code)]
    fn collect_dom_node_ancestors(&self, node_id: &NodeId, tree: &AccessibilityTree) {
        let mut dom_node_map = self.dom_node_map.borrow_mut();
        let dom_node = dom_node_map
            .get(node_id)
            .expect("collect_dom_node_ancestors should be called for a known DOM node");
        let mut parent = unsafe { dom_node.dangerous_flat_tree_parent() };
        while let Some(node) = parent {
            if let Some(node_id) = tree.existing_id_for_opaque(node.opaque()) {
                dom_node_map.insert(node_id, node);
            }
            parent = unsafe { node.dangerous_flat_tree_parent() };
        }
    }
}

#[cfg(test)]
#[test]
fn test_accessibility_update_add_some_nodes_twice() {
    let mut tree = AccessibilityTree::new(accesskit::TreeId::ROOT, Epoch::default());
    let mut root_update = AccessibilityUpdate::new(AccessibilityDamageMap::default(), &tree);

    let root_node = tree.get_or_create_node_with_id(NodeId(2), &mut root_update);
    tree.root_node = Some(root_node.clone());

    let nodes: Vec<_> = [
        (3, Role::GenericContainer),
        (4, Role::Heading),
        (5, Role::Paragraph),
    ]
    .into_iter()
    .map(|(id, role)| {
        let id = NodeId(id);
        let node = tree.get_or_create_node_with_id(id, &mut root_update);
        let _ = node.borrow_mut().set_role(None, role);
        (id, node)
    })
    .collect();

    {
        let (child_node_ids, child_nodes): (Vec<_>, Vec<_>) = nodes.iter().cloned().unzip();
        let mut root_node = root_node.borrow_mut();
        root_node.set_children_for_testing(child_node_ids, child_nodes);
    }

    let mut update = AccessibilityUpdate::new(AccessibilityDamageMap::default(), &tree);

    {
        let node_3 = tree.assert_node_for_id(&NodeId(3));
        let mut node_3 = node_3.borrow_mut();
        let node_4 = tree.assert_node_for_id(&NodeId(4));
        let mut node_4 = node_4.borrow_mut();
        let node_5 = tree.assert_node_for_id(&NodeId(5));
        let mut node_5 = node_5.borrow_mut();

        update.add(&mut node_5);
        update.add(&mut node_3);
        update.add(&mut node_4);
        update.add(&mut node_4);

        let _ = node_3.set_role(None, Role::ScrollView);
        update.add(&mut node_3);
    }

    let (tree_update, _) = update.finalize(&mut tree, None, vec![]);
    let mut tree_update = tree_update.expect("finalize should produce a tree update");
    tree_update.nodes.sort_by_key(|(node_id, _node)| *node_id);
    assert_eq!(
        tree_update,
        accesskit::TreeUpdate {
            nodes: vec![
                (NodeId(3), accesskit::Node::new(Role::ScrollView)),
                (NodeId(4), accesskit::Node::new(Role::Heading)),
                (NodeId(5), accesskit::Node::new(Role::Paragraph)),
            ],
            tree: None,
            tree_id: accesskit::TreeId::ROOT,
            focus: NodeId(2),
        }
    );
}
