/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

#![expect(unsafe_code)]

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::HashMap;
use std::fmt::Debug;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};

use accesskit::{ActionRequest, Node};
use app_units::Au;
use bitflags::bitflags;
use embedder_traits::{
    EmbedderMsg, ScriptToEmbedderChan, Theme, UntrustedNodeAddress, ViewportDetails,
};
use encoding_rs::ISO_8859_8;
use euclid::{Point2D, Rect, Scale, Size2D};
use fonts::{FontContext, FontContextWebFontMethods, TypographicMode};
use fonts_traits::{StylesheetWebFontLoadFinishedCallback, WebFontSetDifference};
use icu_locale_core::subtags::Language;
use layout_api::{
    AccessibilityActionRequest, AccessibilityDamage, AxesOverflow, BoxAreaType, CSSPixelRectVec,
    ContainerTimingRecord, DangerousStyleNode, HitTestFlags, HitTestResult, IFrameSizes, Layout,
    LayoutConfig, LayoutDamage, LayoutElement, LayoutFactory, LayoutNode, NodeRenderingType,
    OffsetParentResponse, PhysicalSides, QueryMsg, ReflowGoal, ReflowPhasesRun, ReflowRequest,
    ReflowRequestAccessibility, ReflowRequestRestyle, ReflowResult, ReflowStatistics,
    RestyleReason,
    ScrollContainerQueryFlags, ScrollContainerResponse, SegmentGranularity, TrustedNodeAddress,
    with_layout_state,
};
use log::{debug, warn};
use malloc_size_of::{MallocConditionalSizeOf, MallocSizeOf, MallocSizeOfOps};
use net_traits::image_cache::ImageCache;
use paint_api::CrossProcessPaintApi;
use paint_api::display_list::{AxesScrollSensitivity, PaintDisplayListInfo, ScrollType};
use parking_lot::{Mutex, RwLock};
use profile_traits::mem::{Report, ReportKind};
use profile_traits::time::{
    self as profile_time, TimerMetadata, TimerMetadataFrameType, TimerMetadataReflowType,
};
use profile_traits::{path, time_profile};
use rustc_hash::{FxHashMap, FxHashSet};
use script::HTML_INPUT_TYPE_SUBMIT_DEFAULT_VALUE;
use script::layout_dom::{
    ServoDangerousStyleDocument, ServoDangerousStyleElement, ServoLayoutElement, ServoLayoutNode,
};
use script_traits::{DrawAPaintImageResult, PaintWorkletError, Painter, ScriptThreadMessage};
use servo_arc::Arc as ServoArc;
use servo_base::Epoch;
use servo_base::id::{PipelineId, WebViewId};
use servo_base::text::{Utf32CodeUnits, Utf32CodeUnitsOrNodeOffset};
use servo_config::opts::{self, DiagnosticsLogging, DiagnosticsLoggingOption};
use servo_config::pref;
use servo_url::ServoUrl;
use style::animation::DocumentAnimationSet;
use style::context::{
    QuirksMode, RegisteredSpeculativePainter, RegisteredSpeculativePainters, SharedStyleContext,
};
use style::device::Device;
use style::device::servo::{FontMetricsProvider, MediaData};
use style::dom::{OpaqueNode, ShowSubtreeDataAndPrimaryValues, TDocument, TElement, TNode};
use style::font_metrics::FontMetrics;
use style::global_style_data::GLOBAL_STYLE_DATA;
use style::invalidation::element::restyle_hints::RestyleHint;
use style::invalidation::stylesheets::StylesheetInvalidationSet;
use style::media_queries::{MediaList, MediaType};
use style::properties::style_structs::Font;
use style::properties::{ComputedValues, LonghandId, NonCustomPropertyId, PropertyId, ShorthandId};
use style::queries::values::{
    PrefersColorScheme, PrefersContrast, PrefersReducedMotion, PrefersReducedTransparency,
};
use style::selector_parser::{PseudoElement, SnapshotMap};
use style::servo::media_features::PointerCapabilities;
use style::shared_lock::{SharedRwLock, StylesheetGuards};
use style::stylesheets::{DocumentStyleSheet, Origin, Stylesheet};
use style::stylist::Stylist;
use style::traversal::DomTraversal;
use style::traversal_flags::TraversalFlags;
use style::values::computed::font::GenericFontFamily;
use style::values::computed::{CSSPixelLength, FontSize, Length, NonNegativeLength};
use style::values::specified::font::{KeywordInfo, QueryFontMetricsFlags};
use style::{Zero, driver};
use style_traits::{CSSPixel, SpeculativePainter};
use stylo_atoms::Atom;
use url::Url;
use webrender_api::ExternalScrollId;
use webrender_api::units::{DevicePixel, LayoutRect, LayoutVector2D};

use crate::accessibility::{AccessibilityContext, AccessibilityDamageMap, AccessibilityTree};
use crate::context::{CachedImageOrError, ImageResolver, LayoutContext};
use crate::display_list::{
    DisplayListBuilder, HitTest, PaintTimingHandler, StackingContextTree, TopLayerContents,
};
use crate::dom::NodeExt;
use crate::query::{
    BoxAreaInclusion, find_character_offset_in_fragment_descendants, get_the_text_steps,
    process_box_area_request, process_box_areas_request, process_client_rect_request,
    process_containing_block_descendant_query, process_containing_block_query,
    process_current_css_zoom_query, process_effective_overflow_query,
    process_node_scroll_area_request, process_offset_parent_query, process_padding_request,
    process_resolved_font_style_query, process_resolved_style_request,
    process_scroll_container_query,
};
use crate::quotes::subtree_uses_generated_document_order_state;
use crate::selection::PositionInInlineFormattingContext;
use crate::traversal::{RecalcStyle, compute_damage_and_rebuild_box_tree};
use crate::{BoxTree, FragmentTree};

// This mutex is necessary due to syncronisation issues between two different types of thread-local storage
// which manifest themselves when the layout thread tries to layout iframes in parallel with the main page
//
// See: https://github.com/servo/servo/pull/29792
// And: https://gist.github.com/mukilan/ed57eb61b83237a05fbf6360ec5e33b0
static STYLE_THREAD_POOL: Mutex<&LazyLock<style::global_style_data::StyleThreadPool>> =
    Mutex::new(&style::global_style_data::STYLE_THREAD_POOL);

/// A CSS file to style the user agent stylesheet.
static USER_AGENT_CSS: &[u8] = include_bytes!("./stylesheets/user-agent.css");

/// A CSS file to style the user agent stylesheet in HTML documents.
static HTML_MODE_CSS: &[u8] = include_bytes!("./stylesheets/html-mode.css");

/// A CSS file to style the Servo browser.
static SERVO_CSS: &[u8] = include_bytes!("./stylesheets/servo.css");

/// A CSS file to style the presentational hints.
static PRESENTATIONAL_HINTS_CSS: &[u8] = include_bytes!("./stylesheets/presentational-hints.css");

/// A CSS file to style the quirks mode.
static QUIRKS_MODE_CSS: &[u8] = include_bytes!("./stylesheets/quirks-mode.css");

/// A CSS file to style documents that use the ISO-8859-8 encoding.
static ISO_8859_8_CSS: &[u8] = include_bytes!("./stylesheets/iso-8859-8.css");

/// Information needed by layout.
pub struct LayoutThread {
    /// The ID of the pipeline that we belong to.
    id: PipelineId,

    /// The webview that contains the pipeline we belong to.
    webview_id: WebViewId,

    /// The URL of the pipeline that we belong to.
    url: ServoUrl,

    /// Performs CSS selector matching and style resolution.
    stylist: Stylist,

    /// Is the current reflow of an iframe, as opposed to a root window?
    is_iframe: bool,

    /// The channel on which messages can be sent to the time profiler.
    time_profiler_chan: profile_time::ProfilerChan,

    /// The channel to send messages to the Embedder.
    embedder_chan: ScriptToEmbedderChan,

    /// Reference to the script thread image cache.
    image_cache: Arc<dyn ImageCache>,

    /// A FontContext to be used during layout.
    font_context: Arc<FontContext>,

    /// Whether or not user agent stylesheets have been added to the Stylist or not.
    have_added_user_agent_stylesheets: bool,

    // A vector of parsed `DocumentStyleSheet`s representing the corresponding `UserStyleSheet`s
    // associated with the `WebView` to which this `Layout` belongs. The `DocumentStylesheet`s might
    // be shared with `Layout`s in the same `ScriptThread`.
    user_stylesheets: Rc<Vec<DocumentStyleSheet>>,

    /// Whether or not this [`LayoutImpl`]'s [`Device`] has changed since the last restyle.
    /// If it has, a restyle is pending.
    device_has_changed: bool,

    /// Is this the first reflow in this LayoutThread?
    have_ever_generated_display_list: Cell<bool>,

    /// Whether the last display list we sent was effectively empty.
    last_display_list_was_empty: Cell<bool>,

    /// Whether a new display list is necessary due to changes to layout or stacking
    /// contexts. This is set to true every time layout changes, even when a display list
    /// isn't requested for this layout, such as for layout queries. The next time a
    /// layout requests a display list, it is produced unconditionally, even when the
    /// layout trees remain the same.
    need_new_display_list: Cell<bool>,

    /// If the most recently built display list culled off-screen fragments in one or more
    /// scroll frames, stores `(culled_scroll_origins, threshold_x, threshold_y)` so we mark
    /// `need_new_display_list` once any culled scroll node moves past half the cull margin.
    culled_display_list_origins: RefCell<Option<(Vec<(servo_base::id::ScrollTreeNodeId, LayoutVector2D)>, f32, f32)>>,

    /// Whether or not cumulative containing blocks offsets have been set into the
    /// [`FragmentTree`]. This typically happens during [`StackingContextTree`]
    /// construction, but if a layout query needs these value beforehand, they are
    /// eagerly calculated.
    need_containing_block_calculation: Cell<bool>,

    /// Whether or not the existing stacking context tree is dirty and needs to be
    /// rebuilt. This happens after a relayout or overflow update. The reason that we
    /// don't simply clear the stacking context tree when it becomes dirty is that we need
    /// to preserve scroll offsets from the old tree to the new one.
    need_new_stacking_context_tree: Cell<bool>,

    /// Sticky once set: the document has absolutely-positioned elements whose
    /// `position-visibility` evaluation depends on scroll offsets, so
    /// scroll-driven reflows must re-run layout rather than reuse fragments.
    scroll_dependent_anchor_visibility: Cell<bool>,

    /// Whether the previous stylesheet flush observed any custom counter-style rules.
    had_counter_style_rules: Cell<bool>,

    /// The box tree.
    box_tree: RefCell<Option<Arc<BoxTree>>>,

    /// The fragment tree.
    pub(crate) fragment_tree: RefCell<Option<Rc<FragmentTree>>>,

    /// The last successful `position-try` option for each element, persisted
    /// across reflows (spec: the remembered option wins when nothing fits).
    /// `usize::MAX` encodes the base position. Cleared entries are simply absent.
    pub(crate) position_try_memory:
        Arc<parking_lot::Mutex<rustc_hash::FxHashMap<style::dom::OpaqueNode, (usize, usize)>>>,

    /// The [`StackingContextTree`] cached from previous layouts.
    stacking_context_tree: RefCell<Option<StackingContextTree>>,

    /// The animation eligibility input used for the most recent reflow-driven
    /// stacking-context tree. Query-driven tree construction reuses this
    /// conservative snapshot because it has no current animation input.
    transform_animation_nodes: RefCell<FxHashSet<OpaqueNode>>,

    // A cache that maps image resources specified in CSS (e.g as the `url()` value
    // for `background-image` or `content` properties) to either the final resolved
    // image data, or an error if the image cache failed to load/decode the image.
    resolved_images_cache: Arc<RwLock<HashMap<ServoUrl, CachedImageOrError>>>,

    /// The executors for paint worklets.
    registered_painters: RegisteredPaintersImpl,

    /// Cross-process access to the `Paint` API.
    paint_api: CrossProcessPaintApi,

    /// Debug options, copied from configuration to this `LayoutThread` in order
    /// to avoid having to constantly access the thread-safe global options.
    debug: DiagnosticsLogging,

    /// Tracks the node that was highlighted by the devtools during the last reflow.
    ///
    /// If this changed, then we need to create a new display list.
    previously_highlighted_dom_node: Cell<Option<OpaqueNode>>,

    /// The nodes in the top layer, in painting order, as of the latest reflow.
    ///
    /// If this changed, then we need to create a new stacking context tree and display list.
    top_layer: RefCell<Vec<OpaqueNode>>,

    /// Handler for all Paint Timings
    paint_timing_handler: RefCell<Option<PaintTimingHandler>>,

    /// The Container Timing records produced by the display list build of the reflow
    /// currently in progress, waiting to be handed to script on the [`ReflowResult`].
    /// Paint receives only their [`servo_base::id::ContainerTimingID`]s, via the display
    /// list, and hands them back once it knows the frame's real paint time.
    pending_container_timing_records: RefCell<Vec<ContainerTimingRecord>>,

    /// Whether accessibility is active for this Layout.
    accessibility_active: Cell<bool>,

    /// Layout's internal representation of its accessibility tree.
    /// This is `None` if accessibility is not active.
    accessibility_tree: RefCell<Option<AccessibilityTree>>,

    /// See [Layout::force_accessibility_update()].
    force_accessibility_update_if_active: Cell<bool>,

    /// Whether a layout query performed layout without collecting the resulting
    /// accessibility damage. Layout queries intentionally do not push accessibility
    /// updates while script is still running, but the next update must recover the
    /// layout damage that would otherwise have been lost.
    accessibility_layout_damage_lost: Cell<bool>,

    /// Accessibility action requests which have arrived from assistive technology since the last
    /// reflow, in chronological order.
    /// This will be `None` unless [`Self::accessibility_active`] is true.
    /// During reflow, these actions are drained and sent to the accessibility tree.
    /// A reflow will be forced if this vec is non-empty.
    pending_accessibility_actions: RefCell<Vec<ActionRequest>>,

    /// A callback to run whenever a web font from a `@font-face` rule finishes loading.
    web_font_finished_loading_callback: StylesheetWebFontLoadFinishedCallback,

    /// Whether the document may currently contain any element with a size-containment
    /// `container-type`. Set when style traversal sees a size container and cleared
    /// only when `collect_container_sizes` observes none remaining.
    has_size_containers: Cell<bool>,

    /// The converged container sizes from the previous reflow, persisted across
    /// reflows (sec-spec-comp-2). Without persistence the convergence loop below
    /// started empty every time, so iteration 1 always differed and the root
    /// element was unconditionally restyled — an O(page) full-DOM restyle on
    /// every DOM mutation for any page using size containers. Stale entries
    /// for removed containers drop out naturally: the fresh measurement is
    /// persisted wholesale at each convergence point.
    previous_container_sizes:
        RefCell<Vec<(OpaqueNode, euclid::default::Size2D<Option<Au>>)>>,
}

pub struct LayoutFactoryImpl();

impl LayoutFactory for LayoutFactoryImpl {
    fn create(&self, config: LayoutConfig) -> Box<dyn Layout> {
        Box::new(LayoutThread::new(config))
    }
}

impl Drop for LayoutThread {
    fn drop(&mut self) {
        // Scroll-time eviction scans the process-wide geometry registry.
        // Retire this pipeline's records now that it cannot publish again.
        pixels::remove_pipeline_image_geometry(self.id.into());
        let (keys, instance_keys) = self
            .font_context
            .collect_unused_webrender_resources(true /* all */);
        self.paint_api
            .remove_unused_font_resources(self.webview_id.into(), keys, instance_keys)
    }
}

impl Layout for LayoutThread {
    fn device(&self) -> &Device {
        self.stylist.device()
    }

    fn set_theme(&mut self, theme: Theme) -> bool {
        let theme: PrefersColorScheme = theme.into();
        let device = self.stylist.device_mut();
        if theme == device.color_scheme() {
            return false;
        }

        device.set_color_scheme(theme);
        self.device_has_changed = true;
        true
    }

    fn set_viewport_details(&mut self, viewport_details: ViewportDetails) -> bool {
        let device = self.stylist.device_mut();
        let device_pixel_ratio = Scale::new(viewport_details.hidpi_scale_factor.get());
        let device_size = viewport_details.device_size.cast_unit();
        if device.viewport_size() == viewport_details.size &&
            device.device_pixel_ratio() == device_pixel_ratio &&
            device.device_size() == device_size
        {
            return false;
        }

        device.set_viewport_size(viewport_details.size);
        device.set_device_pixel_ratio(device_pixel_ratio);
        device.set_device_size(device_size);
        self.device_has_changed = true;
        true
    }

    #[servo_tracing::instrument(skip_all)]
    fn add_stylesheet(
        &mut self,
        stylesheet: ServoArc<Stylesheet>,
        before_stylesheet: Option<ServoArc<Stylesheet>>,
    ) {
        let guard = stylesheet.shared_lock.read();
        let stylesheet = DocumentStyleSheet(stylesheet.clone());

        match before_stylesheet {
            Some(insertion_point) => self.stylist.insert_stylesheet_before(
                stylesheet,
                DocumentStyleSheet(insertion_point),
                &guard,
            ),
            None => self.stylist.append_stylesheet(stylesheet, &guard),
        }
    }

    #[servo_tracing::instrument(skip_all)]
    fn remove_stylesheet(&mut self, stylesheet: ServoArc<Stylesheet>) {
        let guard = stylesheet.shared_lock.read();
        let stylesheet = DocumentStyleSheet(stylesheet.clone());
        self.stylist.remove_stylesheet(stylesheet, &guard);
    }

    #[servo_tracing::instrument(skip_all)]
    fn remove_cached_image(&mut self, url: &ServoUrl) {
        let mut resolved_images_cache = self.resolved_images_cache.write();
        resolved_images_cache.remove(url);
    }

    fn drop_cached_layout_trees(&mut self) {
        self.box_tree.borrow_mut().take();
        self.fragment_tree.borrow_mut().take();
        self.stacking_context_tree.borrow_mut().take();
        // Discard the map allocation as well as its entries. Keep the
        // shared lock/Arc so existing resolver owners see the same reset.
        *self.resolved_images_cache.write() = HashMap::new();
        // These measurements refer to the layout data being discarded.
        // Starting the next reflow with the previous sizes could make the
        // convergence check stop even though style was resolved without
        // usable boxes. Keep has_size_containers so the first real layout
        // can measure sizes and re-evaluate size-dependent styles.
        *self.previous_container_sizes.borrow_mut() = Vec::new();
    }

    fn node_rendering_type(
        &self,
        node: TrustedNodeAddress,
        pseudo: Option<PseudoElement>,
    ) -> NodeRenderingType {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };

            // Nodes that are not currently styled are never being rendered.
            if node
                .as_element()
                .is_none_or(|element| element.style_data().is_none())
            {
                return NodeRenderingType::NotRendered;
            }

            let node = match pseudo {
                Some(pseudo) => node.with_pseudo(pseudo),
                None => Some(node),
            };
            let Some(node) = node else {
                return NodeRenderingType::NotRendered;
            };
            node.rendering_type()
        })
    }

    /// Return the node corresponding to the containing block of the provided node.
    #[servo_tracing::instrument(skip_all)]
    fn query_containing_block(&self, node: TrustedNodeAddress) -> Option<UntrustedNodeAddress> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            process_containing_block_query(node)
        })
    }

    /// Return the node corresponding to the containing block of the provided node.
    #[servo_tracing::instrument(skip_all)]
    fn query_containing_block_is_descendant(
        &self,
        root: TrustedNodeAddress,
        possible_descendant: TrustedNodeAddress,
    ) -> bool {
        with_layout_state(|| {
            let (root, possible_descendant) = unsafe {
                (
                    ServoLayoutNode::new(&root),
                    ServoLayoutNode::new(&possible_descendant),
                )
            };
            process_containing_block_descendant_query(root, possible_descendant)
        })
    }

    /// Return the resolved values of this node's padding rect.
    #[servo_tracing::instrument(skip_all)]
    fn query_padding(&self, node: TrustedNodeAddress) -> Option<PhysicalSides<Au>> {
        with_layout_state(|| {
            // If we have not built a fragment tree yet, there is no way we have layout information for
            // this query, which can be run without forcing a layout (for IntersectionObserver).
            if self.fragment_tree.borrow().is_none() {
                return None;
            }

            let node = unsafe { ServoLayoutNode::new(&node) };
            process_padding_request(node)
        })
    }

    /// Return the union of this node's areas in the coordinate space of the Document. This is used
    /// to implement `getBoundingClientRect()` and support many other API where the such query is
    /// required.
    ///
    /// Part of <https://drafts.csswg.org/cssom-view-1/#element-get-the-bounding-box>.
    #[servo_tracing::instrument(skip_all)]
    fn query_box_area(
        &self,
        node: TrustedNodeAddress,
        area: BoxAreaType,
        exclude_transform_and_inline: bool,
    ) -> Option<Rect<Au, CSSPixel>> {
        with_layout_state(|| {
            // If we have not built a fragment tree yet, there is no way we have layout information for
            // this query, which can be run without forcing a layout (for IntersectionObserver).
            if self.fragment_tree.borrow().is_none() {
                return None;
            }

            let node = unsafe { ServoLayoutNode::new(&node) };
            let stacking_context_tree = self.stacking_context_tree.borrow();
            let stacking_context_tree = stacking_context_tree.as_ref()?;
            let inclusion = if exclude_transform_and_inline {
                BoxAreaInclusion::empty()
            } else {
                BoxAreaInclusion::Transforms | BoxAreaInclusion::Inlines
            };

            process_box_area_request(self, stacking_context_tree, node, area, inclusion)
        })
    }

    /// Get a `Vec` of bounding boxes of this node's `Fragment`s specific area in the coordinate space of
    /// the Document. This is used to implement `getClientRects()`.
    ///
    /// See <https://drafts.csswg.org/cssom-view/#dom-element-getclientrects>.
    #[servo_tracing::instrument(skip_all)]
    fn query_box_areas(&self, node: TrustedNodeAddress, area: BoxAreaType) -> CSSPixelRectVec {
        with_layout_state(|| {
            // If we have not built a fragment tree yet, there is no way we have layout information for
            // this query, which can be run without forcing a layout (for IntersectionObserver).
            if self.fragment_tree.borrow().is_none() {
                return None;
            }

            let node = unsafe { ServoLayoutNode::new(&node) };
            let stacking_context_tree = self.stacking_context_tree.borrow();
            let stacking_context_tree = stacking_context_tree.as_ref()?;
            Some(process_box_areas_request(
                self,
                stacking_context_tree,
                node,
                area,
            ))
        })
        .unwrap_or_default()
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_client_rect(&self, node: TrustedNodeAddress) -> Rect<i32, CSSPixel> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            process_client_rect_request(node)
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_current_css_zoom(&self, node: TrustedNodeAddress) -> f32 {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            process_current_css_zoom_query(node)
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_element_inner_outer_text(&self, node: layout_api::TrustedNodeAddress) -> String {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            get_the_text_steps(node)
        })
    }
    #[servo_tracing::instrument(skip_all)]
    fn query_offset_parent(&self, node: TrustedNodeAddress) -> OffsetParentResponse {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            let stacking_context_tree = self.stacking_context_tree.borrow();
            let stacking_context_tree = stacking_context_tree.as_ref()?;
            process_offset_parent_query(self, &stacking_context_tree.paint_info.scroll_tree, node)
        })
        .unwrap_or_default()
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_scroll_container(
        &self,
        node: Option<TrustedNodeAddress>,
        flags: ScrollContainerQueryFlags,
    ) -> Option<ScrollContainerResponse> {
        with_layout_state(|| {
            let node = unsafe { node.as_ref().map(|node| ServoLayoutNode::new(node)) };
            let box_tree = self.box_tree.borrow();
            let box_tree = box_tree.as_ref()?;
            process_scroll_container_query(
                node,
                flags,
                box_tree.viewport_overflow,
                box_tree.writing_mode(),
            )
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_resolved_style(
        &self,
        node: TrustedNodeAddress,
        pseudo: Option<PseudoElement>,
        property_id: PropertyId,
        animations: DocumentAnimationSet,
        animation_timeline_value: f64,
    ) -> String {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            let document = unsafe { node.dangerous_style_node() }.owner_doc();
            let shared_locks = document.shared_style_locks();
            let guards = StylesheetGuards {
                author: &shared_locks.author.read(),
                ua_or_user: &shared_locks.ua_or_user.read(),
            };
            let snapshot_map = SnapshotMap::new();

            let shared_style_context = self.build_shared_style_context(
                guards,
                &snapshot_map,
                animation_timeline_value,
                &animations,
                TraversalFlags::empty(),
            );

            let fragment_tree = self.fragment_tree.borrow();
            let initial_containing_block = fragment_tree
                .as_ref()
                .map(|fragment_tree| &fragment_tree.initial_containing_block);

            process_resolved_style_request(
                &shared_style_context,
                initial_containing_block,
                node,
                &pseudo,
                &property_id,
            )
        })
    }

    fn query_accesskit_node(&self, node: TrustedNodeAddress) -> Option<Node> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            let accessibility_tree = self.accessibility_tree.borrow();
            let accessibility_tree = accessibility_tree.as_ref()?;
            accessibility_tree.accesskit_node_for_dom_node(&node)
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_resolved_font_style(
        &self,
        node: TrustedNodeAddress,
        value: &str,
        animations: DocumentAnimationSet,
        animation_timeline_value: f64,
    ) -> Option<ServoArc<Font>> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            let document = unsafe { node.dangerous_style_node() }.owner_doc();
            let shared_locks = document.shared_style_locks();
            let shared_author_lock = &shared_locks.author;
            let guards = StylesheetGuards {
                author: &shared_author_lock.read(),
                ua_or_user: &shared_locks.ua_or_user.read(),
            };
            let snapshot_map = SnapshotMap::new();
            let shared_style_context = self.build_shared_style_context(
                guards,
                &snapshot_map,
                animation_timeline_value,
                &animations,
                TraversalFlags::empty(),
            );

            process_resolved_font_style_query(
                &shared_style_context,
                node,
                value,
                self.url.clone(),
                shared_author_lock,
            )
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_scrolling_area(&self, node: Option<TrustedNodeAddress>) -> Rect<i32, CSSPixel> {
        with_layout_state(|| {
            let node = node.map(|node| unsafe { ServoLayoutNode::new(&node) });
            process_node_scroll_area_request(self, node, self.fragment_tree.borrow().clone())
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_text_index(
        &self,
        node: TrustedNodeAddress,
        point_in_viewport: Point2D<Au, CSSPixel>,
    ) -> Option<(OpaqueNode, Utf32CodeUnits)> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            let stacking_context_tree = self.stacking_context_tree.borrow();
            let stacking_context_tree = stacking_context_tree.as_ref()?;
            find_character_offset_in_fragment_descendants(
                &node,
                stacking_context_tree,
                point_in_viewport,
            )
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_text_segment(
        &self,
        node: TrustedNodeAddress,
        offset: Utf32CodeUnitsOrNodeOffset,
        granularity: SegmentGranularity,
    ) -> Option<(
        (OpaqueNode, Utf32CodeUnitsOrNodeOffset),
        (OpaqueNode, Utf32CodeUnitsOrNodeOffset),
    )> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            PositionInInlineFormattingContext::from_dom_position_in_text_node(&node, offset)?
                .segment(granularity)
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn hit_test(
        &self,
        flags: HitTestFlags,
        point: webrender_api::units::LayoutPoint,
    ) -> HitTestResult {
        with_layout_state(|| {
            self.stacking_context_tree
                .borrow_mut()
                .as_mut()
                .map(|tree| HitTest::run(flags, tree, point))
                .unwrap_or_default()
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn query_effective_overflow(&self, node: TrustedNodeAddress) -> Option<AxesOverflow> {
        with_layout_state(|| {
            let node = unsafe { ServoLayoutNode::new(&node) };
            process_effective_overflow_query(node)
        })
    }

    fn exit_now(&mut self) {}

    fn collect_reports(&self, reports: &mut Vec<Report>, ops: &mut MallocSizeOfOps) {
        // TODO: Measure more than just display list, stylist, and font context.
        let formatted_url = &format!("url({})", self.url);
        reports.push(Report {
            path: path![formatted_url, "layout-thread", "display-list"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: 0,
        });

        reports.push(Report {
            path: path![formatted_url, "layout-thread", "stylist"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: self.stylist.size_of(ops),
        });

        reports.push(Report {
            path: path![formatted_url, "layout-thread", "font-context"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: self.font_context.conditional_size_of(ops),
        });

        reports.push(Report {
            path: path![formatted_url, "layout-thread", "box-tree"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: self
                .box_tree
                .borrow()
                .as_ref()
                .map_or(0, |tree| tree.conditional_size_of(ops)),
        });

        reports.push(Report {
            path: path![formatted_url, "layout-thread", "fragment-tree"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: self
                .fragment_tree
                .borrow()
                .as_ref()
                .map(|tree| tree.conditional_size_of(ops))
                .unwrap_or_default(),
        });

        reports.push(Report {
            path: path![formatted_url, "layout-thread", "stacking-context-tree"],
            kind: ReportKind::ExplicitJemallocHeapSize,
            size: self.stacking_context_tree.size_of(ops),
        });

        reports.extend(self.image_cache.memory_reports(formatted_url, ops));
    }

    fn set_quirks_mode(&mut self, quirks_mode: QuirksMode) {
        self.stylist.set_quirks_mode(quirks_mode);
    }

    fn reflow(&mut self, reflow_request: ReflowRequest) -> Option<ReflowResult> {
        {
            static REFLOW_N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
            let n = REFLOW_N.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
            static IMGPROF_ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if *IMGPROF_ENABLED.get_or_init(|| std::env::var("FEATHER_IMGPROF").is_ok()) && n % 20 == 0 {
                eprintln!("IMGPROF reflow#{}", n);
            }
        }
        time_profile!(
            profile_time::ProfilerCategory::Layout,
            self.profiler_metadata(),
            self.time_profiler_chan.clone(),
            || with_layout_state(|| self.handle_reflow(reflow_request)),
        )
    }

    fn ensure_stacking_context_tree(&self, viewport_details: ViewportDetails) {
        with_layout_state(|| {
            if self.stacking_context_tree.borrow().is_some() &&
                !self.need_new_stacking_context_tree.get()
            {
                return;
            }
            self.build_stacking_context_tree(
                viewport_details,
                self.transform_animation_nodes.borrow().clone(),
            );
        })
    }

    fn register_paint_worklet_modules(
        &mut self,
        _name: Atom,
        _properties: Vec<Atom>,
        _painter: Box<dyn Painter>,
    ) {
    }

    fn set_scroll_offsets_from_renderer(
        &mut self,
        scroll_states: &FxHashMap<ExternalScrollId, LayoutVector2D>,
    ) {
        let mut stacking_context_tree = self.stacking_context_tree.borrow_mut();
        let Some(stacking_context_tree) = stacking_context_tree.as_mut() else {
            warn!("Received scroll offsets before finishing layout.");
            return;
        };

        let offsets = stacking_context_tree
            .paint_info
            .scroll_tree
            .set_all_scroll_offsets(scroll_states);
        self.maybe_invalidate_culled_display_list_for_scroll(&stacking_context_tree.paint_info);

        if *pixels::IMGMEM_ENABLED {
            // Dominant-scroller approximation: the maximum vertical scroll offset
            // across scroll nodes positions the viewport in content space.
            let scroll_y = scroll_states
                .values()
                .map(|offset| offset.y)
                .fold(0.0f32, f32::max);
            let viewport_h = stacking_context_tree
                .paint_info
                .viewport_details
                .size
                .height;
            // Hysteresis: re-upload margin (1x viewport) is tighter than the
            // eviction margin (2x) so edge images don't oscillate.
            let tight = viewport_h;
            let wide = viewport_h * 2.0;
            let image_cache = self.image_cache.clone();
            let mut reupload_keys = Vec::new();
            {
                let mut registry = pixels::IMAGE_GEOMETRY.write().unwrap();
                for (key, record) in registry.iter_mut() {
                    // Records are per-pipeline: a scrolling iframe must not
                    // rewrite verdicts for the parent document's images
                    // (different content space, different scroll offset),
                    // which exposed on-screen parent images to eviction.
                    if record.pipeline_id != stacking_context_tree.paint_info.pipeline_id {
                        continue;
                    }
                    let near = record.content_rect[3] > scroll_y - tight &&
                        record.content_rect[1] < scroll_y + viewport_h + tight;
                    // Level-triggered, not edge-triggered (see the other
                    // scroll-update site): mid-scroll reflows mark records
                    // near without changing eviction state.
                    if near {
                        reupload_keys.push(*key);
                    }
                    record.near_viewport = near;
                    record.eviction_protected = record.content_rect[3] > scroll_y - wide &&
                        record.content_rect[1] < scroll_y + viewport_h + wide;
                }
            }
            if !reupload_keys.is_empty() {
                image_cache.reupload_evicted_images(reupload_keys);
            }
            // Eviction protection is scroll-dependent; enforce the resident
            // byte budget here as well as on decode completion, otherwise
            // images that scroll far offscreen after loading are never evicted.
            image_cache.enforce_memory_budgets();
        }

        // Accessibility node bounds are relative to the viewport origin, so a renderer scroll
        // makes every one of them stale without any reflow occurring. Requesting an accessibility
        // update schedules a rendering update and prevents that update's reflow from being skipped,
        // allowing the bounds to be recomputed against the new scroll offsets. See #47161 for a
        // transform-based alternative to recomputing every node.
        if self.accessibility_active() {
            let mut accessibility_tree = self.accessibility_tree.borrow_mut();
            if let Some(accessibility_tree) = accessibility_tree.as_mut() {
                accessibility_tree.add_pending_scroll_updates(offsets);
            };

            self.set_force_accessibility_update_if_active();
        }
    }

    fn scroll_offset(&self, id: ExternalScrollId) -> Option<LayoutVector2D> {
        self.stacking_context_tree
            .borrow_mut()
            .as_mut()
            .and_then(|tree| tree.paint_info.scroll_tree.scroll_offset(id))
    }

    fn needs_new_display_list(&self) -> bool {
        self.need_new_display_list.get()
    }

    fn set_needs_new_display_list(&self) {
        self.need_new_display_list.set(true);
    }

    /// <https://drafts.css-houdini.org/css-properties-values-api-1/#the-registerproperty-function>
    fn stylist_mut(&mut self) -> &mut Stylist {
        &mut self.stylist
    }

    fn set_accessibility_active(&self, active: bool, epoch: Epoch) {
        self.accessibility_active.set(active);
        if !active {
            self.accessibility_tree.replace(None);
            self.pending_accessibility_actions.borrow_mut().clear();
            return;
        }

        self.set_force_accessibility_update_if_active();
        let mut accessibility_tree = self.accessibility_tree.borrow_mut();
        if accessibility_tree.is_none() {
            *accessibility_tree = Some(AccessibilityTree::new(self.id.into(), epoch));
        }
    }

    fn accessibility_active(&self) -> bool {
        self.accessibility_active.get()
    }

    fn needs_accessibility_update(&self) -> bool {
        if !self.accessibility_active() {
            return false;
        }
        if self.force_accessibility_update_if_active.get() ||
            self.accessibility_layout_damage_lost.get()
        {
            return true;
        }
        if !self.pending_accessibility_actions.borrow().is_empty() {
            return true;
        }

        false
    }

    fn set_force_accessibility_update_if_active(&self) {
        self.force_accessibility_update_if_active.set(true);
    }

    fn handle_accessibility_action(&self, action_request: ActionRequest) {
        self.pending_accessibility_actions
            .borrow_mut()
            .push(action_request);
    }

    fn font_context(&self) -> &Arc<FontContext> {
        &self.font_context
    }
}

impl LayoutThread {
    fn new(config: LayoutConfig) -> LayoutThread {
        // Let webrender know about this pipeline by sending an empty display list.
        config
            .paint_api
            .send_initial_transaction(config.webview_id, config.id.into());

        let mut font = Font::initial_values();
        let default_font_size = pref!(fonts_default_size);
        font.font_size = FontSize {
            computed_size: NonNegativeLength::new(default_font_size as f32),
            used_size: NonNegativeLength::new(default_font_size as f32),
            keyword_info: KeywordInfo::medium(),
        };

        // The device pixel ratio is incorrect (it does not have the hidpi value),
        // but it will be set correctly when the initial reflow takes place.
        let device = Device::new(
            ComputedValues::initial_values_with_font_override(font),
            Box::new(LayoutFontMetricsProvider(config.font_context.clone())),
            Box::from(HTML_INPUT_TYPE_SUBMIT_DEFAULT_VALUE),
            config.document_random_hasher_key,
            MediaData {
                media_type: MediaType::screen(),
                quirks_mode: QuirksMode::NoQuirks,
                viewport_size: config.viewport_details.size,
                device_size: config.viewport_details.device_size.cast_unit(),
                device_pixel_ratio: Scale::new(config.viewport_details.hidpi_scale_factor.get()),
                prefers_color_scheme: config.theme.into(),
                primary_pointer_capabilities: PointerCapabilities::default(),
                all_pointer_capabilities: PointerCapabilities::default(),
                // TODO: Obtain these from the embedder via a delegate or preferences.
                prefers_contrast: PrefersContrast::NoPreference,
                prefers_reduced_motion: PrefersReducedMotion::NoPreference,
                prefers_reduced_transparency: PrefersReducedTransparency::NoPreference,
            },
        );

        let locked_script_channel = Mutex::new(config.script_chan.clone());
        let pipeline_id = config.id;
        let web_font_finished_loading_callback = move |event| {
            let _ = locked_script_channel
                .lock()
                .send(ScriptThreadMessage::WebFontLoadFinished(pipeline_id, event));
        };

        LayoutThread {
            id: config.id,
            webview_id: config.webview_id,
            url: config.url,
            is_iframe: config.is_iframe,
            time_profiler_chan: config.time_profiler_chan,
            embedder_chan: config.embedder_chan.clone(),
            registered_painters: RegisteredPaintersImpl(Default::default()),
            image_cache: config.image_cache,
            font_context: config.font_context,
            have_added_user_agent_stylesheets: false,
            has_size_containers: Cell::new(false),
            previous_container_sizes: RefCell::new(Vec::new()),
            have_ever_generated_display_list: Cell::new(false),
            last_display_list_was_empty: Cell::new(true),
            device_has_changed: false,
            need_containing_block_calculation: Cell::new(false),
            need_new_display_list: Cell::new(false),
            culled_display_list_origins: RefCell::new(None),
            need_new_stacking_context_tree: Cell::new(false),
            scroll_dependent_anchor_visibility: Cell::new(false),
            had_counter_style_rules: Cell::new(false),
            box_tree: Default::default(),
            fragment_tree: Default::default(),
            position_try_memory: Arc::default(),
            stacking_context_tree: Default::default(),
            transform_animation_nodes: Default::default(),
            paint_api: config.paint_api,
            stylist: Stylist::new(device, QuirksMode::NoQuirks),
            resolved_images_cache: Default::default(),
            debug: opts::get().debug.clone(),
            previously_highlighted_dom_node: Cell::new(None),
            top_layer: Default::default(),
            paint_timing_handler: Default::default(),
            pending_container_timing_records: Default::default(),
            user_stylesheets: config.user_stylesheets,
            accessibility_active: Cell::new(false),
            accessibility_tree: Default::default(),
            force_accessibility_update_if_active: Cell::new(false),
            accessibility_layout_damage_lost: Cell::new(false),
            pending_accessibility_actions: RefCell::new(vec![]),
            web_font_finished_loading_callback: Arc::new(web_font_finished_loading_callback)
                as StylesheetWebFontLoadFinishedCallback,
        }
    }

    fn build_shared_style_context<'a>(
        &'a self,
        guards: StylesheetGuards<'a>,
        snapshot_map: &'a SnapshotMap,
        animation_timeline_value: f64,
        animations: &DocumentAnimationSet,
        traversal_flags: TraversalFlags,
    ) -> SharedStyleContext<'a> {
        SharedStyleContext {
            stylist: &self.stylist,
            options: GLOBAL_STYLE_DATA.options.clone(),
            guards,
            visited_styles_enabled: false,
            animations: animations.clone(),
            registered_speculative_painters: &self.registered_painters,
            current_time_for_animations: animation_timeline_value,
            traversal_flags,
            snapshot_map,
        }
    }

    /// In some cases, if a restyle isn't necessary we can skip doing any work for layout
    /// entirely. This check allows us to return early from layout without doing any work
    /// at all.
    fn can_skip_reflow_request_entirely(&self, reflow_request: &ReflowRequest) -> bool {
        // If a restyle is necessary, restyle and reflow is a necessity.
        if reflow_request.restyle.is_some() {
            return false;
        }
        // Scroll-driven reflows must re-run layout when anchor visibility
        // depends on scroll offsets: evaluation happens during layout, so a
        // fragment-reuse pass can never re-evaluate it.
        if self.scroll_dependent_anchor_visibility.get() &&
            matches!(reflow_request.reflow_goal, ReflowGoal::UpdateScrollNode(..))
        {
            return false;
        }
        // We always need to at least build a fragment tree.
        if self.fragment_tree.borrow().is_none() {
            return false;
        }
        // If the accessibility tree needs an update, we need reflow to build the accessibility tree.
        if self.needs_accessibility_update() || reflow_request.accessibility.is_some() {
            return false;
        }

        // If we have a fragment tree and it's up-to-date and this reflow
        // doesn't need more reflow results, we can skip the rest of layout.
        let necessary_phases = ReflowPhases::necessary(&reflow_request.reflow_goal);
        if necessary_phases.is_empty() {
            return true;
        }

        // If only the stacking context tree is required, and it's up-to-date,
        // layout is unnecessary, otherwise a layout is necessary.
        if necessary_phases == ReflowPhases::StackingContextTreeConstruction {
            return self.stacking_context_tree.borrow().is_some() &&
                !self.need_new_stacking_context_tree.get();
        }

        // Otherwise, the only interesting thing is whether the current display
        // list is up-to-date.
        assert_eq!(
            necessary_phases,
            ReflowPhases::StackingContextTreeConstruction | ReflowPhases::DisplayListConstruction
        );
        !self.need_new_display_list.get()
    }

    fn maybe_print_reflow_event(&self, reflow_request: &ReflowRequest) {
        if !self
            .debug
            .is_enabled(DiagnosticsLoggingOption::RelayoutEvent)
        {
            return;
        }

        println!(
            "**** Reflow({}) => {:?}, {:?}",
            self.id,
            reflow_request.reflow_goal,
            reflow_request
                .restyle
                .as_ref()
                .map(|restyle| restyle.reason)
                .unwrap_or_default()
        );
    }

    /// Checks whether we need to update the scroll node, and report whether the
    /// node is scrolled. We need to update the scroll node whenever it is requested.
    fn handle_update_scroll_node_request(&self, reflow_request: &ReflowRequest) -> bool {
        if let ReflowGoal::UpdateScrollNode(external_scroll_id, offset) = reflow_request.reflow_goal
        {
            self.set_scroll_offset_from_script(external_scroll_id, offset)
        } else {
            false
        }
    }

    fn handle_accessibility_tree_update(
        &self,
        root_element: &ServoLayoutNode,
        accessibility_damage: Option<AccessibilityDamageMap>,
        reflow_accessibility: Option<ReflowRequestAccessibility>,
        pending_accessibility_actions: &mut Vec<AccessibilityActionRequest>,
        reflow_statistics: &mut ReflowStatistics,
    ) -> bool {
        let Some(reflow_accessibility) = reflow_accessibility else {
            return false;
        };
        let Some(mut damage) = accessibility_damage else {
            return false;
        };
        if self.accessibility_layout_damage_lost.get() {
            damage
                .entry(root_element.opaque())
                .or_insert((*root_element, AccessibilityDamage::empty()))
                .1
                .insert(AccessibilityDamage::Layout);
        }
        if !self.needs_accessibility_update() && damage.is_empty() {
            return false;
        }

        let mut accessibility_tree = self.accessibility_tree.borrow_mut();
        let Some(accessibility_tree) = accessibility_tree.as_mut() else {
            return false;
        };

        let accessibility_tree = &mut *accessibility_tree;

        let stacking_context_tree = self.stacking_context_tree.borrow();
        let Some(stacking_context_tree) = stacking_context_tree.as_ref() else {
            return false;
        };
        debug_assert!(!self.need_new_stacking_context_tree.get());

        let accessibility_context = AccessibilityContext {
            layout_thread: self,
            stacking_context_tree,
            focused_element: reflow_accessibility.focused_element,
            rooted_nodes_for_integrity_check: reflow_accessibility.rooted_nodes_for_integrity_check,
        };

        let action_requests = self.pending_accessibility_actions.take();

        let (tree_update, counters) = accessibility_tree.update_tree(
            root_element,
            damage,
            action_requests,
            accessibility_context,
        );
        if let Some(tree_update) = tree_update {
            // FIXME: Handle send error. Could have a method on accessibility tree to
            // finalise after sending, removing accessibility damage? On fail, retain damage
            // for next reflow, as well as retaining document.needs_accessibility_update.
            let _ = self
                .embedder_chan
                .send(EmbedderMsg::AccessibilityTreeUpdate(
                    self.webview_id,
                    tree_update,
                    accessibility_tree.embedder_epoch(),
                ));
        }

        reflow_statistics.nodes_updated_from_dom = counters.nodes_updated_from_dom;
        reflow_statistics.nodes_updated_from_tree = counters.nodes_updated_from_tree;
        reflow_statistics.nodes_updated_bounds = counters.nodes_updated_bounds;
        reflow_statistics.nodes_in_tree_update = counters.nodes_in_tree_update;

        self.force_accessibility_update_if_active.set(false);
        self.accessibility_layout_damage_lost.set(false);

        *pending_accessibility_actions = accessibility_tree.take_pending_actions();

        true
    }

    /// Collect the sizes of all size-containment containers in the tree, as of
    /// the most recently completed layout pass. Container size queries are
    /// evaluated during style resolution using these persisted sizes, so the
    /// result of one layout pass feeds the query evaluation of the next; the
    /// container-query restyle loop in `handle_reflow` iterates this to a
    /// fixed point.
    fn collect_container_sizes(
        node: ServoLayoutNode,
        out: &mut Vec<(OpaqueNode, euclid::default::Size2D<Option<Au>>)>,
    ) {
        use style::dom::TElement as _;
        if let Some(element) = node.as_element() {
            // Safety: this runs inside the layout thread's exclusive access
            // window, same as the style traversal itself.
            let dangerous = unsafe { element.dangerous_style_element() };
            let is_size_container = dangerous
                .borrow_data()
                .map(|data| {
                    data.styles
                        .primary()
                        .get_box()
                        .get_container_type()
                        .is_size_container_type()
                })
                .unwrap_or(false);
            if is_size_container {
                let size = node
                    .layout_data()
                    .map(|data| data.primary_box_content_size())
                    .unwrap_or(euclid::default::Size2D::new(None, None));
                out.push((node.opaque(), size));
            }
        }
        for child in node.flat_tree_children() {
            Self::collect_container_sizes(child, out);
        }
    }

    /// Mark the given container elements (by OpaqueNode) with restyle_subtree,
    /// so container-query convergence restyles only the affected subtrees
    /// instead of the whole document.
    fn mark_containers_for_restyle(node: ServoLayoutNode, targets: &[OpaqueNode]) {
        if targets.is_empty() {
            return;
        }
        if let Some(element) = node.as_element() {
            if targets.contains(&node.opaque()) {
                // Safety: same exclusive-access window as collect_container_sizes.
                let dangerous = unsafe { element.dangerous_style_element() };
                if let Some(mut data) = dangerous.mutate_data() {
                    data.hint.insert(RestyleHint::restyle_subtree());
                }
                // ElementData hints are not enough to make the traversal reach this
                // container: the dirty-descendants bit must be set on its ancestors.
                // Otherwise a convergence restyle can be skipped as a no-op when the
                // root itself has no hint or damage.
                let mut current = dangerous.traversal_parent();
                while let Some(parent) = current.take() {
                    unsafe { parent.set_dirty_descendants() };
                    current = parent.traversal_parent();
                }
            }
        }
        for child in node.flat_tree_children() {
            Self::mark_containers_for_restyle(child, targets);
        }
    }

    /// The high-level routine that performs layout.
    #[servo_tracing::instrument(
        skip_all,
        fields(
            goal = tracing::field::debug(&reflow_request.reflow_goal),
            webview_id = tracing::field::display(self.webview_id),
        )
    )]
    fn handle_reflow(&mut self, mut reflow_request: ReflowRequest) -> Option<ReflowResult> {
        self.maybe_print_reflow_event(&reflow_request);

        // Post-skip accounting for the layout-thrash feasibility dig:
        // how many layout queries hit the clean fast path vs trigger real
        // recomputation — now per-VARIANT (the youtube 9,100/sec query-storm
        // decomposition: which measurement APIs dominate and whether each
        // hits the cache). Gated on SERVO_SCRIPTPROF like the script-side
        // counters. The ratio decides whether a fast-path improvement has
        // any value at all.
        thread_local! {
            static SKIP_PROF: std::cell::RefCell<(u32, u32, Option<std::time::Instant>)> =
                std::cell::RefCell::new((0, 0, None));
            static VARIANT_PROF: std::cell::RefCell<(
                std::collections::HashMap<&'static str, (u32, u32)>,
                u32,
                Option<std::time::Instant>,
            )> = std::cell::RefCell::new((std::collections::HashMap::new(), 0, None));
        }
        static SCRIPTPROF_ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let prof_enabled = *SCRIPTPROF_ENABLED.get_or_init(|| std::env::var("SERVO_SCRIPTPROF").is_ok());
        let query_variant = match &reflow_request.reflow_goal {
            ReflowGoal::LayoutQuery(query) => Some(match query {
                QueryMsg::BoxArea => "BoxArea",
                QueryMsg::BoxAreas => "BoxAreas",
                QueryMsg::ClientRectQuery => "ClientRect",
                QueryMsg::CurrentCSSZoomQuery => "CSSZoom",
                QueryMsg::EffectiveOverflow => "EffectiveOverflow",
                QueryMsg::ElementInnerOuterTextQuery => "InnerOuterText",
                QueryMsg::ElementsFromPoint => "ElementsFromPoint",
                QueryMsg::InnerWindowDimensionsQuery => "InnerWindowDim",
                QueryMsg::NodesFromPointQuery => "NodesFromPoint",
                QueryMsg::OffsetParentQuery => "OffsetParent",
                QueryMsg::ScrollParentQuery => "ScrollParent",
                QueryMsg::ResolvedFontStyleQuery => "ResolvedFontStyle",
                QueryMsg::ResolvedStyleQuery(_) => "ResolvedStyle",
                QueryMsg::ScrollingAreaOrOffsetQuery => "ScrollAreaOrOffset",
                QueryMsg::StyleQuery => "Style",
                QueryMsg::TextIndexOrSegmentQuery => "TextIndex",
                QueryMsg::PaddingQuery => "Padding",
                QueryMsg::FlushForUpdateTheRenderingQuery => "FlushForRendering",
                QueryMsg::AccessKitNodeQuery => "AccessKit",
            }),
            _ => None,
        };
        let goal_is_query = query_variant.is_some();

        if self.can_skip_reflow_request_entirely(&reflow_request) {
            if prof_enabled {
                SKIP_PROF.with(|c| {
                    let mut t = c.borrow_mut();
                    if goal_is_query {
                        t.0 += 1;
                    }
                    let now = std::time::Instant::now();
                    let start = t.2.unwrap_or(now);
                    if t.2.is_none() {
                        t.2 = Some(now);
                    } else if (now - start).as_secs() >= 10 {
                        eprintln!("[layoutskip] 10s: queries-skipped-clean={} real-layout-work={}", t.0, t.1);
                        *t = (0, 0, Some(now));
                    }
                });
                if let Some(variant) = query_variant {
                    VARIANT_PROF.with(|c| {
                        let mut t = c.borrow_mut();
                        let entry = t.0.entry(variant).or_insert((0, 0));
                        entry.0 += 1; // skipped-clean
                        let now = std::time::Instant::now();
                        let start = t.2.unwrap_or(now);
                        if t.2.is_none() {
                            t.2 = Some(now);
                        } else if (now - start).as_secs() >= 10 {
                            let mut rows: Vec<_> = t.0.iter().collect();
                            rows.sort_by_key(|(_, counts)| std::cmp::Reverse(counts.0 + counts.1));
                            let summary: Vec<String> = rows
                                .iter()
                                .take(8)
                                .map(|(name, (skip, work))| format!("{name}: skip={skip} work={work}"))
                                .collect();
                            eprintln!("[queryhist] 10s: rendering-work={} | {}", t.1, summary.join(" | "));
                            *t = (std::collections::HashMap::new(), 0, Some(now));
                        }
                    });
                }
            }
            // We can skip layout, but we might need to update a scroll node.
            return self
                .handle_update_scroll_node_request(&reflow_request)
                .then(|| ReflowResult {
                    reflow_phases_run: ReflowPhasesRun::UpdatedScrollNodeOffset,
                    ..Default::default()
                });
        }
        if prof_enabled {
            SKIP_PROF.with(|c| {
                let mut t = c.borrow_mut();
                t.1 += 1;
            });
            if let Some(variant) = query_variant {
                VARIANT_PROF.with(|c| {
                    let mut t = c.borrow_mut();
                    let entry = t.0.entry(variant).or_insert((0, 0));
                    entry.1 += 1; // forced real layout work
                    if query_variant.is_none() {
                        t.1 += 1;
                    }
                });
            } else {
                VARIANT_PROF.with(|c| {
                    let mut t = c.borrow_mut();
                    t.1 += 1; // rendering-driven work count for the header column
                });
            }
        }

        let document = unsafe { ServoLayoutNode::new(&reflow_request.document) };
        let document = unsafe { document.dangerous_style_node() }
            .as_document()
            .unwrap();
        let Some(root_element) = document.root_element() else {
            debug!("layout: No root node: bailing");
            return self.maybe_clear_layout_trees_and_send_empty_display_list(&reflow_request);
        };

        let image_resolver = Arc::new(ImageResolver {
            origin: reflow_request.origin.clone(),
            image_cache: self.image_cache.clone(),
            resolved_images_cache: self.resolved_images_cache.clone(),
            pending_images: Mutex::default(),
            pending_rasterization_images: Mutex::default(),
            pending_svg_elements_for_serialization: Mutex::default(),
            animating_images: reflow_request.animating_images.clone(),
            animation_timeline_value: reflow_request.animation_timeline_value,
        });
        let mut reflow_statistics = Default::default();

        let mut reflow_accessibility = std::mem::take(&mut reflow_request.accessibility);
        let mut accessibility_damage = to_accessibility_damage_map(
            reflow_accessibility
                .as_mut()
                .map(|accessibility| std::mem::take(&mut accessibility.damage)),
        );

        // Container query convergence loop: size queries are evaluated during
        // style resolution against box sizes persisted by the *previous* layout
        // pass. Whenever those sizes changed (or boxes did not exist yet), mark
        // the subtree dirty and run one more restyle+layout pass so that queries
        // re-evaluate against fresh sizes. Bounded to a few iterations; static
        // content converges in two passes (first pass has no sizes at all).
        let (mut reflow_phases_run, iframe_sizes, changed_web_fonts) = {
            let mut result = self.restyle_and_build_trees(
                &mut reflow_request,
                document,
                root_element,
                &image_resolver,
                accessibility_damage.as_mut(),
            );
            // Seed from the persisted previous-reflow sizes: when nothing
            // changed, iteration 0 compares equal and the loop breaks with
            // zero restyles.
            let mut previous_container_sizes = self.previous_container_sizes.borrow().clone();
            let mut iteration = 0;
            if self.has_size_containers.get() {
                loop {
                    let mut container_sizes = Vec::new();
                    Self::collect_container_sizes(root_element.as_node(), &mut container_sizes);
                    if container_sizes.is_empty() {
                        self.has_size_containers.set(false);
                        self.previous_container_sizes.borrow_mut().clear();
                        break;
                    }
                    if container_sizes == previous_container_sizes || iteration >= 4 {
                        // Converged (or hit the oscillation cap): persist the
                        // final sizes so the next reflow can fast-path.
                        *self.previous_container_sizes.borrow_mut() =
                            container_sizes.clone();
                        break;
                    }
                    // Diff per-container: restyle ONLY the subtrees of the
                    // containers whose size actually changed. The previous
                    // implementation marked the ROOT element with
                    // restyle_subtree — turning every container-query
                    // convergence step into a full-document restyle (up to 4x
                    // per reflow), a major scroll-wave saturation amplifier
                    // on container-using pages.
                    let changed: Vec<OpaqueNode> = container_sizes
                        .iter()
                        .filter(|(opaque, size)| {
                            !previous_container_sizes
                                .iter()
                                .any(|(prev_opaque, prev_size)| {
                                    prev_opaque == opaque && prev_size == size
                                })
                        })
                        .map(|(opaque, _)| *opaque)
                        .collect();
                    previous_container_sizes = container_sizes;
                    iteration += 1;
                    if iteration > 1 {
                        // Re-running because container sizes keep changing; log so
                        // oscillating layouts are visible in diagnostics.
                        debug!(
                            "layout: container-query restyle iteration {}",
                            iteration
                        );
                    }
                    Self::mark_containers_for_restyle(root_element.as_node(), &changed);
                    self.need_new_display_list.set(true);
                    result = self.restyle_and_build_trees(
                        &mut reflow_request,
                        document,
                        root_element,
                        &image_resolver,
                        accessibility_damage.as_mut(),
                    );
                }
            }
            result
        };

        if self.build_stacking_context_tree_for_reflow(&reflow_request) {
            reflow_phases_run.insert(ReflowPhasesRun::BuiltStackingContextTree);
        }
        {
            let _phase_guard_dl = phase_prof::guard(phase_prof::DISPLAY_LIST);
            if self.build_display_list(&reflow_request, &image_resolver, &mut reflow_statistics) {
                reflow_phases_run.insert(ReflowPhasesRun::BuiltDisplayList);
            }
        }
        if self.handle_update_scroll_node_request(&reflow_request) {
            reflow_phases_run.insert(ReflowPhasesRun::UpdatedScrollNodeOffset);
        }
        if self.accessibility_active() &&
            reflow_accessibility.is_none() &&
            reflow_phases_run.contains(ReflowPhasesRun::RanLayout)
        {
            self.accessibility_layout_damage_lost.set(true);
        }

        let mut pending_accessibility_actions = vec![];
        if self.handle_accessibility_tree_update(
            &root_element.as_node(),
            accessibility_damage,
            reflow_accessibility,
            &mut pending_accessibility_actions,
            &mut reflow_statistics,
        ) {
            reflow_phases_run.insert(ReflowPhasesRun::UpdatedAccessibilityTree);
        }

        if self.debug.is_enabled(DiagnosticsLoggingOption::FlowTree) &&
            reflow_phases_run.contains(ReflowPhasesRun::RanLayout) &&
            let Some(fragment_tree) = &*self.fragment_tree.borrow()
        {
            fragment_tree.print();
        }

        let pending_images = std::mem::take(&mut *image_resolver.pending_images.lock());
        let pending_rasterization_images =
            std::mem::take(&mut *image_resolver.pending_rasterization_images.lock());
        let pending_svg_elements_for_serialization =
            std::mem::take(&mut *image_resolver.pending_svg_elements_for_serialization.lock());

        let lcp_candidate = self
            .paint_timing_handler
            .borrow()
            .as_ref()
            .map(|handler| handler.largest_contentful_paint_candidate())
            .unwrap_or_default();

        let transform_animation_bindings = reflow_phases_run
            .contains(ReflowPhasesRun::BuiltDisplayList)
            .then(|| {
                self.stacking_context_tree
                    .borrow()
                    .as_ref()
                    .map(|tree| tree.paint_info.transform_animation_bindings.clone())
                    .unwrap_or_default()
            });

        Some(ReflowResult {
            reflow_phases_run,
            pending_images,
            pending_rasterization_images,
            pending_svg_elements_for_serialization,
            iframe_sizes: Some(iframe_sizes),
            reflow_statistics,
            changed_web_fonts,
            lcp_candidate,
            pending_accessibility_actions,
            container_timing_records: std::mem::take(
                &mut *self.pending_container_timing_records.borrow_mut(),
            ),
            transform_animation_bindings,
        })
    }

    #[servo_tracing::instrument(skip_all)]
    fn prepare_stylist_for_reflow<'dom>(
        &mut self,
        reflow_request: &ReflowRequest,
        document: ServoDangerousStyleDocument<'dom>,
        guards: &StylesheetGuards,
        ua_stylesheets: &UserAgentStylesheets,
    ) -> StylistStylesheetUpdate {
        let need_user_agent_stylesheet_addition = !self.have_added_user_agent_stylesheets;
        if need_user_agent_stylesheet_addition {
            for stylesheet in &ua_stylesheets.user_agent_stylesheets {
                self.stylist
                    .append_stylesheet(stylesheet.clone(), guards.ua_or_user);
            }

            if document.is_html_document() {
                self.stylist.append_stylesheet(
                    ua_stylesheets.html_mode_stylesheet.clone(),
                    guards.ua_or_user,
                );

                if document.encoding() == ISO_8859_8 {
                    self.stylist.append_stylesheet(
                        ua_stylesheets.iso_8859_8_stylesheet.clone(),
                        guards.ua_or_user,
                    );
                }
            }

            for user_stylesheet in self.user_stylesheets.iter() {
                self.stylist
                    .append_stylesheet(user_stylesheet.clone(), guards.ua_or_user);
            }

            if self.stylist.quirks_mode() == QuirksMode::Quirks {
                self.stylist.append_stylesheet(
                    ua_stylesheets.quirks_mode_stylesheet.clone(),
                    guards.ua_or_user,
                );
            }
            self.have_added_user_agent_stylesheets = true;
        }

        // Only opaque stylesheet edits (CSSOM rule mutations, media attribute
        // changes) require fully invalidating the author origin. Sheet-level
        // additions and removals are already mirrored exactly into the stylist's
        // stylesheet set, so `flush` below computes fine-grained per-selector
        // invalidations for them — avoiding a full-document restyle_subtree on
        // every <style> insertion (YouTube/Polymer insert sheets during scroll;
        // restyle is 70-80% of saturated layout cost).
        if reflow_request.stylesheets_force_invalidated() {
            self.stylist
                .force_stylesheet_origins_dirty(Origin::Author.into());
        }

        document.flush_shadow_root_stylesheets_if_necessary(&mut self.stylist, guards.author);

        let invalidation_set = self.stylist.flush(guards);

        let changed_web_fonts =
            if need_user_agent_stylesheet_addition || reflow_request.stylesheets_changed() {
                self.font_context.invalidate_font_feature_values_map();
                // Load new @font-face rules and remove old ones if necessary.
                // TODO: Can we make the invalidation set tell us whether any @font-face rules changed?
                self.font_context.rebuild_font_face_set(
                    self.webview_id,
                    &self.stylist,
                    guards,
                    self.web_font_finished_loading_callback.clone(),
                    &reflow_request.document_context,
                )
            } else {
                WebFontSetDifference::default()
            };

        StylistStylesheetUpdate {
            invalidation_set,
            changed_web_fonts,
        }
    }

    #[servo_tracing::instrument(skip_all)]
    fn restyle_and_build_trees<'dom>(
        &mut self,
        reflow_request: &mut ReflowRequest,
        document: ServoDangerousStyleDocument<'_>,
        root_element: ServoLayoutElement<'dom>,
        image_resolver: &Arc<ImageResolver>,
        mut accessibility_damage: Option<&mut AccessibilityDamageMap<'dom>>,
    ) -> (ReflowPhasesRun, IFrameSizes, WebFontSetDifference) {
        // Generated counters and quote depth are document-order state. Even a style-only
        // counter/content mutation can invalidate clean following siblings, while structural
        // damage can remove the element that used to establish that state. Pending restyles do
        // not record which property changed, so any restyle in a document using this state is
        // conservatively treated as potentially document-order-significant.
        let document_order_damage_pending = reflow_request
            .restyle
            .as_ref()
            .is_some_and(|restyle| !restyle.pending_restyles.is_empty());
        // Scroll-driven visibility re-evaluation requires the box tree
        // rebuild below, but script scrolls never dirty styles: the reflow
        // carries no restyle, the early return below would skip everything,
        // and an empty traversal token would skip the rest. Synthesize a
        // full-tree restyle with a subtree hint so the machinery reaches the
        // rebuild path; the cascade re-runs but produces unchanged styles.
        // This rare heavy path is gated on documents already known to be
        // scroll-dependent.
        let scroll_visibility_relayout = self.scroll_dependent_anchor_visibility.get() &&
            matches!(reflow_request.reflow_goal, ReflowGoal::UpdateScrollNode(..));
        if scroll_visibility_relayout {
            if let Some(mut data) = unsafe { root_element.dangerous_style_element() }
                .mutate_data()
            {
                data.hint.insert(RestyleHint::restyle_subtree());
            }
            if reflow_request.restyle.is_none() {
                reflow_request.restyle = Some(ReflowRequestRestyle {
                    reason: RestyleReason::DOMChanged,
                    dirty_root: Some(root_element.as_node().trusted_node_address()),
                    stylesheets_changed: false,
                    stylesheets_force_invalidated: false,
                    pending_restyles: Vec::new(),
                });
            }
        }
        let mut snapshot_map = SnapshotMap::new();
        let _snapshot_setter = match reflow_request.restyle.as_mut() {
            Some(restyle) => SnapshotSetter::new(restyle, &mut snapshot_map),
            None => return Default::default(),
        };

        let shared_locks = document.shared_style_locks();
        let user_agent_stylesheets = get_ua_stylesheets(&shared_locks.ua_or_user);
        let guards = StylesheetGuards {
            author: &shared_locks.author.read(),
            ua_or_user: &shared_locks.ua_or_user.read(),
        };

        let rayon_pool = STYLE_THREAD_POOL.lock();
        let rayon_pool = rayon_pool.pool();
        let rayon_pool = rayon_pool.as_ref();

        let device_has_changed = std::mem::replace(&mut self.device_has_changed, false);
        let dangerous_root_element = unsafe { root_element.dangerous_style_element() };
        if device_has_changed {
            let sheet_origins_affected_by_device_change = self
                .stylist
                .media_features_change_changed_style(&guards, self.device());
            self.stylist
                .force_stylesheet_origins_dirty(sheet_origins_affected_by_device_change);

            if let Some(mut data) = dangerous_root_element.mutate_data() {
                data.hint.insert(RestyleHint::recascade_subtree());
            }
        }

        let stylist_update = self.prepare_stylist_for_reflow(
            reflow_request,
            document,
            &guards,
            &user_agent_stylesheets,
        );
        let has_counter_style_rules = self
            .stylist
            .iter_extra_data_origins()
            .any(|(data, _)| !data.counter_styles.is_empty());
        let counter_styles_may_have_changed = (reflow_request.stylesheets_changed() ||
            reflow_request.stylesheets_force_invalidated()) &&
            (self.had_counter_style_rules.get() || has_counter_style_rules);
        self.had_counter_style_rules.set(has_counter_style_rules);
        // `@position-try` rules are cascade-resolved into per-option styles when the box
        // tree is built, so changes to their contents (or to layer ordering, which affects
        // which rule wins) do not alter any element's computed style and normal stylesheet
        // invalidation leaves every element clean. The stylist computes exactly which rule
        // names changed; force a restyle when any did, with box damage added below so cached
        // resolved styles cannot survive reconstruction.
        let position_try_rules_changed = !stylist_update
            .invalidation_set
            .cascade_data_difference
            .changed_position_try_names
            .is_empty() ||
            stylist_update
                .invalidation_set
                .cascade_data_difference
                .layer_order_changed;
        if (counter_styles_may_have_changed || position_try_rules_changed) &&
            let Some(mut data) = dangerous_root_element.mutate_data()
        {
            // Counter-style rules format generated-content and list-marker text during box-tree
            // construction. Their changes do not alter element computed styles, so normal
            // stylesheet invalidation can leave every element clean. Force a restyle; box damage is
            // added below so cached pseudo-element boxes cannot survive reconstruction.
            data.hint.insert(RestyleHint::restyle_subtree());
        }
        stylist_update
            .invalidation_set
            .process_style(dangerous_root_element, Some(&snapshot_map));

        if self.previously_highlighted_dom_node.get() != reflow_request.highlighted_dom_node {
            // Need to manually force layout to build a new display list regardless of whether the box tree
            // changed or not.
            self.need_new_display_list.set(true);
        }

        if *self.top_layer.borrow() != reflow_request.new_top_layer {
            self.need_new_stacking_context_tree.set(true);
            self.need_new_display_list.set(true);
            self.top_layer
                .borrow_mut()
                .clone_from(&reflow_request.new_top_layer);
        }

        let scroll_visibility_flag = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));

        let layout_context = LayoutContext {
            style_context: self.build_shared_style_context(
                guards,
                &snapshot_map,
                reflow_request.animation_timeline_value,
                &reflow_request.animations,
                match reflow_request.stylesheets_changed() {
                    true => TraversalFlags::ForCSSRuleChanges,
                    false => TraversalFlags::empty(),
                },
            ),
            font_context: self.font_context.clone(),
            iframe_sizes: Mutex::default(),
            allow_parallel_layout: rayon_pool.is_some(),
            image_resolver: image_resolver.clone(),
            painter_id: self.webview_id.into(),
            parallelism_job_count_minimum: pref!(layout_parallelism_job_count_minimum) as usize,
            parallelism_job_size_minimum: pref!(layout_parallelism_job_size_minimum) as usize,
            device_size: reflow_request.viewport_details.device_size.cast_unit(),
            saw_size_container: std::sync::atomic::AtomicBool::new(false),
            counter_states: Mutex::default(),
            quote_states: Mutex::default(),
            scroll_offsets: {
                let mut offsets = self
                    .stacking_context_tree
                    .borrow()
                    .as_ref()
                    .map(|tree| tree.paint_info.scroll_tree.non_zero_scroll_offsets())
                    .unwrap_or_default();
                // The scroll tree update for this reflow's own scroll request
                // is only applied after layout, so overlay it here: visibility
                // evaluation must see the post-scroll offset, not lag a frame.
                if let ReflowGoal::UpdateScrollNode(external_scroll_id, offset) =
                    reflow_request.reflow_goal
                {
                    offsets.insert(external_scroll_id, offset);
                }
                offsets
            },
            position_try_memory: self.position_try_memory.clone(),
            scroll_dependent_visibility_observed: scroll_visibility_flag.clone(),
        };

        // Generated quote depth and counter values are document-order state, so restyle or
        // structural damage can invalidate generated text in later siblings that remain otherwise
        // clean. When damage is pending in a document using that state, start damage propagation at
        // the root with full box damage so reused per-DOM boxes cannot preserve stale text.
        let invalidates_generated_document_order_state = document_order_damage_pending &&
            subtree_uses_generated_document_order_state(&layout_context, root_element.as_node());
        if invalidates_generated_document_order_state {
            if let Some(mut data) = dangerous_root_element.mutate_data() {
                data.hint.insert(RestyleHint::restyle_subtree());
            }
            if let Some(restyle) = reflow_request.restyle.as_mut() {
                restyle.dirty_root = Some(root_element.as_node().trusted_node_address());
            }
        }

        let restyle = reflow_request
            .restyle
            .as_ref()
            .expect("Should not get here if there is not restyle.");

        let recalc_style_traversal;
        let dirty_root;
        {
            let _span = profile_traits::trace_span!("Styling").entered();
            let _phase_guard = phase_prof::guard(phase_prof::STYLING);

            let original_dirty_root = unsafe {
                ServoLayoutNode::new(&restyle.dirty_root.unwrap())
                    .as_element()
                    .unwrap()
                    .dangerous_style_element()
            };

            recalc_style_traversal = RecalcStyle::new(&layout_context);
            let token = {
                let shared = DomTraversal::<ServoDangerousStyleElement>::shared_context(
                    &recalc_style_traversal,
                );
                RecalcStyle::pre_traverse(original_dirty_root, shared)
            };

            if !token.should_traverse() {
                layout_context.style_context.stylist.rule_tree().maybe_gc();
                return (
                    ReflowPhasesRun::empty(),
                    IFrameSizes::default(),
                    stylist_update.changed_web_fonts,
                );
            }

            dirty_root = driver::traverse_dom(&recalc_style_traversal, token, rayon_pool).as_node();
            if layout_context
                .saw_size_container
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                self.has_size_containers.set(true);
            }
        }

        let root_node = root_element.as_node();
        let mut damage_from_environment = if device_has_changed {
            LayoutDamage::Relayout
        } else {
            LayoutDamage::empty()
        };
        if counter_styles_may_have_changed || position_try_rules_changed || invalidates_generated_document_order_state {
            // Counter-style and `@position-try` rule changes do not necessarily change any
            // element's computed style, and generated document-order state can depend on
            // structurally dirty earlier siblings. In these cases data is baked into boxes
            // (generated text, resolved try-fallback styles), so force box damage to prevent
            // reuse of stale boxes during box-tree reconstruction.
            damage_from_environment.insert(LayoutDamage::BoxDamage);
        }

        // Scroll-driven re-evaluation of `position-visibility` happens during
        // layout, and fragment reuse cannot re-run it — same staleness shape
        // as `@position-try` rule mutation, so drop and rebuild wholesale.
        // Script scrolls on anchor-dependent pages are the rare case this
        // heavy path is gated on.
        let mut box_tree = self.box_tree.borrow_mut();
        if (position_try_rules_changed || scroll_visibility_relayout) && box_tree.is_some() {
            // `position-try` fallback styles are resolved into the box tree when it is
            // built, so changes to `@position-try` rule contents must rebuild the boxes of
            // elements referencing them. Incremental damage propagation does not reach
            // absolutely-positioned descendants nested inside isolating formatting contexts,
            // and construction reuses boxes that were never explicitly unset — so damage
            // alone cannot evict their stale resolved styles. Rule mutations are rare, so
            // drop the box tree outright and let the traversal reconstruct it wholesale.
            *box_tree = None;
            // Construction reuses boxes still set on their nodes, so explicitly unset
            // every box in the tree — damage propagation does not reach descendants of
            // isolating formatting contexts on its own.
            let mut stack = vec![root_node];
            while let Some(node) = stack.pop() {
                node.unset_all_boxes();
                for child in node.flat_tree_children() {
                    stack.push(child);
                }
            }
        }
        let mut layout_roots = Vec::new();
        let _phase_guard_boxtree = phase_prof::guard(phase_prof::BOX_TREE);
        let damage = {
            let box_tree = &mut *box_tree;
            let mut compute_damage_and_build_box_tree = || {
                compute_damage_and_rebuild_box_tree(
                    box_tree,
                    &layout_context,
                    dirty_root.layout_node(),
                    root_node,
                    damage_from_environment,
                    &mut layout_roots,
                )
            };

            if let Some(pool) = rayon_pool {
                pool.install(compute_damage_and_build_box_tree)
            } else {
                compute_damage_and_build_box_tree()
            }
        };

        drop(_phase_guard_boxtree);
        let _phase_guard_fragment = phase_prof::guard(phase_prof::FRAGMENT_LAYOUT);
        if damage.contains(LayoutDamage::RebuildStackingContextTree) {
            self.need_new_stacking_context_tree.set(true);
        }
        if damage.contains(LayoutDamage::Repaint) {
            self.need_new_display_list.set(true);
        }

        let mut insert_accessibility_damage_if_necessary = |node: ServoLayoutNode<'dom>| {
            if let Some(map) = accessibility_damage.as_mut() {
                map.entry(node.opaque())
                    .or_insert((node, AccessibilityDamage::empty()))
                    .1
                    .insert(AccessibilityDamage::Layout);
            }
        };

        if !damage.contains(LayoutDamage::Relayout) {
            if damage.contains(LayoutDamage::RecalculateOverflow) {
                assert!(self.need_new_display_list.get());
                assert!(self.need_new_stacking_context_tree.get());
                self.fragment_tree
                    .borrow()
                    .as_ref()
                    .expect("Should always have a FragmentTree when layout unnecessary")
                    .clear_scrollable_overflow();
            }

            if !damage.contains(LayoutDamage::DescendantCollectedAsLayoutRoot) {
                layout_context.style_context.stylist.rule_tree().maybe_gc();
                return (
                    ReflowPhasesRun::empty(),
                    IFrameSizes::default(),
                    stylist_update.changed_web_fonts,
                );
            }

            debug_assert!(!layout_roots.is_empty());

            for layout_root in &layout_roots {
                insert_accessibility_damage_if_necessary(layout_root.node());
            }

            if layout_roots
                .iter()
                .all(|layout_root| layout_root.try_layout(&layout_context))
            {
                return (
                    ReflowPhasesRun::RanLayout,
                    std::mem::take(&mut *layout_context.iframe_sizes.lock()),
                    stylist_update.changed_web_fonts,
                );
            }

            // LayoutRoot layout has failed and now the layout root and descendants may have
            // been only partially laid out. As the next step is to do a full `FragmentTree`
            // layout, we need to ensure that none of the partial layout results corrupt
            // the upcoming full layout.
            for layout_root in layout_roots {
                layout_root.handle_failed_layout_root_layout();
            }
        }

        insert_accessibility_damage_if_necessary(root_node);

        let box_tree = &*box_tree;
        let viewport_size = self.stylist.device().au_viewport_size();
        let run_layout = || {
            box_tree
                .as_ref()
                .unwrap()
                .layout(recalc_style_traversal.context(), viewport_size)
        };
        let fragment_tree = Rc::new(if let Some(pool) = rayon_pool {
            pool.install(run_layout)
        } else {
            run_layout()
        });

        *self.fragment_tree.borrow_mut() = Some(fragment_tree);

        if self.debug.is_enabled(DiagnosticsLoggingOption::StyleTree) {
            println!(
                "{:?}",
                ShowSubtreeDataAndPrimaryValues(dangerous_root_element.as_node())
            );
        }
        if self.debug.is_enabled(DiagnosticsLoggingOption::RuleTree) {
            recalc_style_traversal
                .context()
                .style_context
                .stylist
                .rule_tree()
                .dump_stdout(&layout_context.style_context.guards);
        }

        // GC the rule tree if some heuristics are met.
        if scroll_visibility_flag.load(std::sync::atomic::Ordering::Relaxed) {
            self.scroll_dependent_anchor_visibility.set(true);
        }
        layout_context.style_context.stylist.rule_tree().maybe_gc();

        let mut iframe_sizes = layout_context.iframe_sizes.lock();
        (
            ReflowPhasesRun::RanLayout,
            std::mem::take(&mut *iframe_sizes),
            stylist_update.changed_web_fonts,
        )
    }

    fn build_stacking_context_tree_for_reflow(&self, reflow_request: &ReflowRequest) -> bool {
        if !ReflowPhases::necessary(&reflow_request.reflow_goal)
            .contains(ReflowPhases::StackingContextTreeConstruction)
        {
            return false;
        }
        if !self.need_new_stacking_context_tree.get() {
            return false;
        }

        let transform_animation_nodes = if pref!(layout_compositor_transform_animations_enabled) {
            reflow_request
                .animations
                .sets
                .read()
                .iter()
                .filter_map(|(key, animation_set)| {
                    if key.pseudo_element.is_none() &&
                        animation_set.sole_ticking_transform_animation().is_some()
                    {
                        Some(key.node)
                    } else {
                        None
                    }
                })
                .collect()
        } else {
            FxHashSet::default()
        };
        *self.transform_animation_nodes.borrow_mut() = transform_animation_nodes.clone();
        self.build_stacking_context_tree(
            reflow_request.viewport_details,
            transform_animation_nodes,
        )
    }

    #[servo_tracing::instrument(name = "Stacking Context Tree Construction", skip_all)]
    fn build_stacking_context_tree(
        &self,
        viewport_details: ViewportDetails,
        transform_animation_nodes: FxHashSet<OpaqueNode>,
    ) -> bool {
        let sct_build_start = std::time::Instant::now();
        let result =
            self.build_stacking_context_tree_inner(viewport_details, transform_animation_nodes);
        // Rebuild-cost telemetry for the rank-2 saturation measurement: count +
        // cumulative ms per 10s window, gated on SERVO_SCRIPTPROF. This is the
        // before/after instrument deciding whether geometry-query decoupling
        // is worth its multi-day rewrite cost.
        static SCT_ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *SCT_ENABLED.get_or_init(|| std::env::var("SERVO_SCRIPTPROF").is_ok()) {
            use std::sync::atomic::{AtomicU64, Ordering};
            static SCT_COUNT: AtomicU64 = AtomicU64::new(0);
            static SCT_NS: AtomicU64 = AtomicU64::new(0);
            static SCT_WINDOW_START: AtomicU64 = AtomicU64::new(0);
            let elapsed_ns = sct_build_start.elapsed().as_nanos() as u64;
            let count = SCT_COUNT.fetch_add(1, Ordering::Relaxed) + 1;
            let total = SCT_NS.fetch_add(elapsed_ns, Ordering::Relaxed) + elapsed_ns;
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let window_start = SCT_WINDOW_START.load(Ordering::Relaxed);
            if window_start == 0 {
                SCT_WINDOW_START.store(now_secs, Ordering::Relaxed);
            } else if now_secs - window_start >= 10 {
                eprintln!(
                    "[scriptprof] stacking-context-tree rebuilds: count={} total={}ms avg={:.1}ms in last window",
                    count,
                    total / 1_000_000,
                    (total as f64 / 1_000_000.0) / count as f64
                );
                SCT_COUNT.store(0, Ordering::Relaxed);
                SCT_NS.store(0, Ordering::Relaxed);
                SCT_WINDOW_START.store(now_secs, Ordering::Relaxed);
            }
        }
        result
    }

    fn build_stacking_context_tree_inner(
        &self,
        viewport_details: ViewportDetails,
        transform_animation_nodes: FxHashSet<OpaqueNode>,
    ) -> bool {
        let Some(fragment_tree) = &*self.fragment_tree.borrow() else {
            return false;
        };

        let mut stacking_context_tree = self.stacking_context_tree.borrow_mut();
        let old_scroll_offsets = stacking_context_tree
            .as_ref()
            .map(|tree| tree.paint_info.scroll_tree.non_zero_scroll_offsets());

        // This will be done during `StackingContextTree::new` below
        self.need_containing_block_calculation.set(false);

        // Build the StackingContextTree. This turns the `FragmentTree` into a
        // tree of fragments in CSS painting order and also creates all
        // applicable spatial and clip nodes.
        let mut new_stacking_context_tree = StackingContextTree::new(
            fragment_tree,
            viewport_details,
            self.id.into(),
            TopLayerContents::new(&self.top_layer.borrow()),
            !self.have_ever_generated_display_list.get(),
            &self.debug,
            transform_animation_nodes,
        );

        // When a new StackingContextTree is built, it contains a freshly built
        // ScrollTree. We want to preserve any existing scroll offsets in that tree,
        // adjusted by any new scroll constraints.
        if let Some(old_scroll_offsets) = old_scroll_offsets {
            new_stacking_context_tree
                .paint_info
                .scroll_tree
                .set_all_scroll_offsets(&old_scroll_offsets);
        }

        if self.debug.is_enabled(DiagnosticsLoggingOption::ScrollTree) {
            new_stacking_context_tree
                .paint_info
                .scroll_tree
                .debug_print();
        }

        *stacking_context_tree = Some(new_stacking_context_tree);

        // The stacking context tree is up-to-date again.
        self.need_new_stacking_context_tree.set(false);
        assert!(self.need_new_display_list.get());

        true
    }

    /// Build the display list for the current layout and send it to the renderer. If no display
    /// list is built, returns false.
    #[servo_tracing::instrument(name = "Display List Construction", skip_all)]
    fn build_display_list(
        &self,
        reflow_request: &ReflowRequest,
        image_resolver: &Arc<ImageResolver>,
        reflow_statistics: &mut ReflowStatistics,
    ) -> bool {
        if !ReflowPhases::necessary(&reflow_request.reflow_goal)
            .contains(ReflowPhases::DisplayListConstruction)
        {
            return false;
        }
        let Some(fragment_tree) = &*self.fragment_tree.borrow() else {
            return false;
        };
        let mut stacking_context_tree = self.stacking_context_tree.borrow_mut();
        let Some(stacking_context_tree) = stacking_context_tree.as_mut() else {
            return false;
        };

        // If a non-display-list-generating reflow updated layout in a previous refow, we
        // cannot skip display list generation here the next time a display list is
        // requested.
        if !self.need_new_display_list.get() {
            return false;
        }

        // TODO: Eventually this should be set when `paint_info` is created, but that requires
        // ensuring that the Epoch is passed to any method that can creates `StackingContextTree`.
        stacking_context_tree.paint_info.epoch = reflow_request.epoch;

        let mut paint_timing_handler = self.paint_timing_handler.borrow_mut();
        // This ensures that we only create the PaintTimingHandler once per layout thread.
        let paint_timing_handler = match paint_timing_handler.as_mut() {
            Some(paint_timing_handler) => paint_timing_handler,
            None => {
                *paint_timing_handler = Some(PaintTimingHandler::new(
                    stacking_context_tree
                        .paint_info
                        .viewport_details
                        .layout_size(),
                ));
                paint_timing_handler.as_mut().unwrap()
            },
        };

        let (built_display_list, culled_origins, clip_masks) = DisplayListBuilder::build(
            stacking_context_tree,
            fragment_tree,
            image_resolver.clone(),
            self.device().device_pixel_ratio(),
            reflow_request.highlighted_dom_node,
            &self.debug,
            paint_timing_handler,
            reflow_statistics,
            reflow_request.frame_focused,
            &reflow_request.non_passive_wheel_nodes,
            &self.font_context,
        );
        *self.culled_display_list_origins.borrow_mut() = culled_origins;

        stacking_context_tree.paint_info.wheel_listener_generation =
            reflow_request.wheel_listener_generation;
        stacking_context_tree.paint_info.paint_timing_info = reflow_request.paint_timing_info;
        let (paint_timing_report, lcp_candidate) = paint_timing_handler.mark_paint_timing(
            reflow_request.paint_timing_eligible,
            reflow_request.halt_lcp,
        );
        stacking_context_tree.paint_info.paint_timing_report = paint_timing_report;

        if let Some(candidate) = &lcp_candidate {
            stacking_context_tree.paint_info.lcp_candidate = Some((candidate.id, candidate.size));
        } else {
            stacking_context_tree.paint_info.lcp_candidate = None;
        }

        // Paint only needs the IDs in order to attach a paint time to them; the records
        // themselves go to script on the `ReflowResult`.
        let container_timing_records = paint_timing_handler.take_container_timing_records();
        stacking_context_tree.paint_info.container_timing_candidates = container_timing_records
            .iter()
            .map(|record| record.id)
            .collect();
        *self.pending_container_timing_records.borrow_mut() = container_timing_records;

        self.paint_api.send_display_list_with_clip_masks(
            self.webview_id,
            &stacking_context_tree.paint_info,
            built_display_list,
            clip_masks,
        );

        let (keys, instance_keys) = self
            .font_context
            .collect_unused_webrender_resources(false /* all */);
        self.paint_api
            .remove_unused_font_resources(self.webview_id.into(), keys, instance_keys);
        self.last_display_list_was_empty.set(false);
        self.have_ever_generated_display_list.set(true);
        self.need_new_display_list.set(false);
        self.previously_highlighted_dom_node
            .set(reflow_request.highlighted_dom_node);
        true
    }

    fn maybe_invalidate_culled_display_list_for_scroll(
        &self,
        paint_info: &paint_api::display_list::PaintDisplayListInfo,
    ) {
        let mut culled = self.culled_display_list_origins.borrow_mut();
        let Some((origins, thresh_x, thresh_y)) = culled.as_ref() else {
            return;
        };
        let exceeded = origins.iter().any(|(node_id, origin)| {
            if node_id.index >= paint_info.scroll_tree.nodes.len() {
                return true;
            }
            let current = DisplayListBuilder::cumulative_scroll_offset(
                &paint_info.scroll_tree,
                *node_id,
            );
            (current.x - origin.x).abs() >= *thresh_x || (current.y - origin.y).abs() >= *thresh_y
        });
        if exceeded {
            // Do NOT clear the culled-origins record here: it is the only
            // trigger for rebuilding the display list, and the rebuild is not
            // guaranteed to happen (the script thread may be saturated, the
            // reflow render-blocked, or the flag consumed by an intermediate
            // pass). Clearing it before the rebuild completes loses the
            // invalidation permanently — newly-exposed content then never
            // rasterizes (observed as permanent blank below-fold regions on
            // YouTube-class pages). The record is overwritten wholesale at
            // the next build_display_list anyway, so keeping it costs at most
            // one spurious re-invalidation.
            self.need_new_display_list.set(true);
        }
    }

    fn set_scroll_offset_from_script(
        &self,
        external_scroll_id: ExternalScrollId,
        offset: LayoutVector2D,
    ) -> bool {
        let mut stacking_context_tree = self.stacking_context_tree.borrow_mut();
        let Some(stacking_context_tree) = stacking_context_tree.as_mut() else {
            return false;
        };

        if let Some(offset) = stacking_context_tree
            .paint_info
            .scroll_tree
            .set_scroll_offset_for_node_with_external_scroll_id(
                external_scroll_id,
                offset,
                ScrollType::Script,
            )
        {
            self.maybe_invalidate_culled_display_list_for_scroll(&stacking_context_tree.paint_info);
            self.paint_api.scroll_node_by_delta(
                self.webview_id,
                self.id.into(),
                offset,
                external_scroll_id,
            );

            if self.accessibility_active() &&
                let Some(accessibility_tree) = self.accessibility_tree.borrow_mut().as_mut()
            {
                accessibility_tree.add_pending_scroll_update(external_scroll_id, offset);

                // Ensure the scroll updates are applied in the accessibility tree and sent to the
                // embedder, even if there are no other changes which affect the accessibility tree.
                self.set_force_accessibility_update_if_active();
            }

            if *pixels::IMGMEM_ENABLED {
                let scroll_y = stacking_context_tree
                    .paint_info
                    .scroll_tree
                    .scroll_offsets()
                    .values()
                    .map(|offset| offset.y)
                    .fold(0.0f32, f32::max);
                let viewport_h = stacking_context_tree
                    .paint_info
                    .viewport_details
                    .size
                    .height;
                let tight = viewport_h;
                let wide = viewport_h * 2.0;
                let mut reupload_keys = Vec::new();
                {
                    let mut registry = pixels::IMAGE_GEOMETRY.write().unwrap();
                    for (key, record) in registry.iter_mut() {
                        // Per-pipeline records: only this pipeline's entries
                        // are recomputed on its scroll (see site above).
                        if record.pipeline_id != stacking_context_tree.paint_info.pipeline_id {
                            continue;
                        }
                        let near = record.content_rect[3] > scroll_y - tight &&
                            record.content_rect[1] < scroll_y + viewport_h + tight;
                        // Level-triggered, not edge-triggered: reflows that
                        // happen mid-scroll already mark records near
                        // without the eviction state changing, so an
                        // edge-only trigger leaves those images blank.
                        // reupload_evicted_images no-ops for resident keys.
                        if near {
                            reupload_keys.push(*key);
                        }
                        record.near_viewport = near;
                        record.eviction_protected = record.content_rect[3] > scroll_y - wide &&
                            record.content_rect[1] < scroll_y + viewport_h + wide;
                    }
                }
                if !reupload_keys.is_empty() {
                    self.image_cache.reupload_evicted_images(reupload_keys);
                }
                // See above: scroll-driven enforcement of the image-memory
                // resident byte budget.
                self.image_cache.enforce_memory_budgets();
            }
            true
        } else {
            false
        }
    }

    /// Returns profiling information which is passed to the time profiler.
    fn profiler_metadata(&self) -> Option<TimerMetadata> {
        Some(TimerMetadata {
            url: self.url.to_string(),
            iframe: if self.is_iframe {
                TimerMetadataFrameType::IFrame
            } else {
                TimerMetadataFrameType::RootWindow
            },
            incremental: if self.have_ever_generated_display_list.get() {
                TimerMetadataReflowType::Incremental
            } else {
                TimerMetadataReflowType::FirstReflow
            },
        })
    }

    /// Clear all cached layout trees and send an empty display list to paint (if necessary).
    fn maybe_clear_layout_trees_and_send_empty_display_list(
        &self,
        reflow_request: &ReflowRequest,
    ) -> Option<ReflowResult> {
        // Clear layout trees.
        self.box_tree.borrow_mut().take();
        self.fragment_tree.borrow_mut().take();
        self.stacking_context_tree.borrow_mut().take();
        self.need_new_display_list.set(false);

        // If the last display list was also empty a new one is not necessary.
        if self.last_display_list_was_empty.get() {
            return None;
        }

        // Send empty display list.
        let paint_info = PaintDisplayListInfo::new(
            reflow_request.viewport_details,
            LayoutRect::zero(),
            self.id.into(),
            reflow_request.epoch,
            AxesScrollSensitivity {
                x: ScrollType::InputEvents | ScrollType::Script,
                y: ScrollType::InputEvents | ScrollType::Script,
            },
            !self.have_ever_generated_display_list.get(),
        );
        let mut builder = webrender_api::DisplayListBuilder::new(paint_info.pipeline_id);
        builder.begin();
        let (_, empty_display_list) = builder.end();

        self.paint_api
            .send_display_list(self.webview_id, &paint_info, empty_display_list);
        self.last_display_list_was_empty.set(true);
        self.have_ever_generated_display_list.set(true);

        Some(ReflowResult {
            reflow_phases_run: ReflowPhasesRun::BuiltDisplayList,
            ..Default::default()
        })
    }

    pub(crate) fn ensure_containing_block_calculation(&self) {
        if !self.need_containing_block_calculation.get() {
            return;
        }
        let fragment_tree = self.fragment_tree.borrow();
        fragment_tree.as_ref().expect("missing fragment tree").find(
            |fragment, _level, content_rect| {
                fragment.set_cumulative_content_rect(content_rect);
                None::<()>
            },
        );
        self.need_containing_block_calculation.set(false)
    }
}

fn to_accessibility_damage_map<'dom>(
    damage_from_dom: Option<Vec<(TrustedNodeAddress, AccessibilityDamage)>>,
) -> Option<AccessibilityDamageMap<'dom>> {
    damage_from_dom.map(|vec| {
        vec.into_iter()
            .map(|(address, damage)| {
                let node = unsafe { ServoLayoutNode::new(&address) };
                (node.opaque(), (node, damage))
            })
            .collect()
    })
}

fn get_ua_stylesheets(shared_lock: &SharedRwLock) -> Rc<UserAgentStylesheets> {
    // There is an assumption here that there is only a single ScriptThread per thread, which
    // is currently the case in Servo. If this were to change, these user agent stylesheets
    // would need to be managed by the ScriptThread instance.
    thread_local! {
        static USER_AGENT_STYLESHEETS: OnceCell<Rc<UserAgentStylesheets>> = const { OnceCell::new() };
    }

    fn parse_ua_stylesheet(
        shared_lock: &SharedRwLock,
        filename: &str,
        content: &[u8],
    ) -> DocumentStyleSheet {
        let url = Url::parse(&format!("chrome://resources/{filename}")).unwrap_or_else(|_| {
            panic!("Could not parse user stylesheet URL: {filename}");
        });
        DocumentStyleSheet(ServoArc::new(Stylesheet::from_bytes(
            content,
            url.into(),
            None,
            None,
            Origin::UserAgent,
            ServoArc::new(shared_lock.wrap(MediaList::empty())),
            shared_lock.clone(),
            None,
            None,
            QuirksMode::NoQuirks,
        )))
    }

    USER_AGENT_STYLESHEETS.with(|user_stylesheets| {
        user_stylesheets
            .get_or_init(|| {
                // FIXME: presentational-hints.css should be at author origin with zero specificity.
                //        (Does it make a difference?)
                let user_agent_stylesheets = vec![
                    parse_ua_stylesheet(shared_lock, "user-agent.css", USER_AGENT_CSS),
                    parse_ua_stylesheet(shared_lock, "servo.css", SERVO_CSS),
                    parse_ua_stylesheet(
                        shared_lock,
                        "presentational-hints.css",
                        PRESENTATIONAL_HINTS_CSS,
                    ),
                ];

                let html_mode_stylesheet =
                    parse_ua_stylesheet(shared_lock, "html-mode.css", HTML_MODE_CSS);

                let quirks_mode_stylesheet =
                    parse_ua_stylesheet(shared_lock, "quirks-mode.css", QUIRKS_MODE_CSS);

                let iso_8859_8_stylesheet =
                    parse_ua_stylesheet(shared_lock, "iso-8859-8.css", ISO_8859_8_CSS);

                Rc::new(UserAgentStylesheets {
                    user_agent_stylesheets,
                    html_mode_stylesheet,
                    quirks_mode_stylesheet,
                    iso_8859_8_stylesheet,
                })
            })
            .clone()
    })
}

/// This structure holds the user-agent stylesheets.
pub struct UserAgentStylesheets {
    /// The user agent stylesheets.
    pub user_agent_stylesheets: Vec<DocumentStyleSheet>,
    /// The user agent stylesheet for HTML documents.
    pub html_mode_stylesheet: DocumentStyleSheet,
    /// The quirks mode stylesheet.
    pub quirks_mode_stylesheet: DocumentStyleSheet,
    /// The user agent stylesheet for documents that use the ISO-8859-8 encoding.
    pub iso_8859_8_stylesheet: DocumentStyleSheet,
}

struct RegisteredPainterImpl {
    painter: Box<dyn Painter>,
    name: Atom,
    // FIXME: Should be a PrecomputedHashMap.
    properties: style::FxHashMap<Atom, PropertyId>,
}

impl SpeculativePainter for RegisteredPainterImpl {
    fn speculatively_draw_a_paint_image(
        &self,
        properties: Vec<(Atom, String)>,
        arguments: Vec<String>,
    ) {
        self.painter
            .speculatively_draw_a_paint_image(properties, arguments);
    }
}

impl RegisteredSpeculativePainter for RegisteredPainterImpl {
    fn properties(&self) -> &style::FxHashMap<Atom, PropertyId> {
        &self.properties
    }
    fn name(&self) -> Atom {
        self.name.clone()
    }
}

impl Painter for RegisteredPainterImpl {
    fn draw_a_paint_image(
        &self,
        size: Size2D<f32, CSSPixel>,
        device_pixel_ratio: Scale<f32, CSSPixel, DevicePixel>,
        properties: Vec<(Atom, String)>,
        arguments: Vec<String>,
    ) -> Result<DrawAPaintImageResult, PaintWorkletError> {
        self.painter
            .draw_a_paint_image(size, device_pixel_ratio, properties, arguments)
    }
}

struct RegisteredPaintersImpl(HashMap<Atom, RegisteredPainterImpl>);

impl RegisteredSpeculativePainters for RegisteredPaintersImpl {
    fn get(&self, name: &Atom) -> Option<&dyn RegisteredSpeculativePainter> {
        self.0
            .get(name)
            .map(|painter| painter as &dyn RegisteredSpeculativePainter)
    }
}

struct LayoutFontMetricsProvider(Arc<FontContext>);

impl FontMetricsProvider for LayoutFontMetricsProvider {
    fn query_font_metrics(
        &self,
        vertical: bool,
        font: &Font,
        base_size: CSSPixelLength,
        _flags: QueryFontMetricsFlags,
    ) -> FontMetrics {
        let font_context = &self.0;
        let font_group = self
            .0
            .font_group_with_size(ServoArc::new(font.clone()), base_size.into());

        let Some(first_font) = font_group.first(font_context) else {
            return Default::default();
        };

        let metrics_type = if vertical {
            FontMetricsType::Vertical
        } else {
            FontMetricsType::Horizontal
        };
        let first_font_metrics = first_font.metrics(metrics_type);

        let typographic_mode = if vertical {
            TypographicMode::Vertical
            TypographicMode::Horizontal
        let first_font_metrics = first_font.metrics(typographic_mode);

        // Only use the x-height of this font if it is non-zero. Some fonts return
        // inaccurate metrics, which shouldn't be used.
        let x_height = Some(first_font_metrics.x_height)
            .filter(|x_height| !x_height.is_zero())
            .map(CSSPixelLength::from);

        let zero_advance_measure = first_font_metrics
            .zero_advance
            .or_else(|| {
                // If the first font has the glyph then we are just missing vertical metrics
                // and we want to avoid doing a search in that case.
                if first_font.has_glyph_for('0') {
                    return None;
                }
                font_group
                    .find_by_codepoint(font_context, '0', None, Language::UNKNOWN)?
                    .metrics(typographic_mode)
                    .zero_advance
            })
            .map(CSSPixelLength::from);

        let ic_width = first_font_metrics
            .ic_advance
            .or_else(|| {
                // If the first font has the glyph then we are just missing vertical metrics
                // and we want to avoid doing a search in that case.
                if first_font.has_glyph_for('\u{6C34}') {
                    return None;
                }
                font_group
                    .find_by_codepoint(font_context, '\u{6C34}', None, Language::UNKNOWN)?
                    .metrics(typographic_mode)
                    .ic_advance
            })
            .map(CSSPixelLength::from);

        FontMetrics {
            x_height,
            zero_advance_measure,
            cap_height: None,
            ic_width,
            ascent: first_font_metrics.ascent.into(),
            line_height: first_font_metrics.line_height.into(),
            script_percent_scale_down: None,
            script_script_percent_scale_down: None,
        }
    }

    fn base_size_for_generic(&self, generic: GenericFontFamily) -> Length {
        Length::new(match generic {
            GenericFontFamily::Monospace => pref!(fonts_default_monospace_size),
            _ => pref!(fonts_default_size),
        } as f32)
        .max(Length::new(0.0))
    }
}

impl Debug for LayoutFontMetricsProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("LayoutFontMetricsProvider").finish()
    }
}

struct SnapshotSetter<'dom> {
    elements_with_snapshot: Vec<ServoLayoutElement<'dom>>,
}

impl SnapshotSetter<'_> {
    fn new(restyle: &mut ReflowRequestRestyle, snapshot_map: &mut SnapshotMap) -> Self {
        debug!("Draining restyles: {}", restyle.pending_restyles.len());
        let restyles = std::mem::take(&mut restyle.pending_restyles);

        let elements_with_snapshot: Vec<_> = restyles
            .iter()
            .filter(|r| r.1.snapshot.is_some())
            .map(|r| unsafe { ServoLayoutNode::new(&r.0).as_element().unwrap() })
            .collect();

        for (element, restyle) in restyles {
            let element = unsafe { ServoLayoutNode::new(&element).as_element().unwrap() };

            // If we haven't styled this node yet, we don't need to track a
            // restyle.
            let Some(mut style_data) = element
                .style_data()
                .map(|data| data.element_data.borrow_mut())
            else {
                element.unset_snapshot_flags();
                continue;
            };

            debug!("Noting restyle for {:?}: {:?}", element, style_data);
            if let Some(s) = restyle.snapshot {
                element.set_has_snapshot();
                snapshot_map.insert(element.as_node().opaque(), s);
            }

            // Stash the data on the element for processing by the style system.
            style_data.hint.insert(restyle.hint);
            style_data.damage = restyle.damage;
        }
        Self {
            elements_with_snapshot,
        }
    }
}

impl Drop for SnapshotSetter<'_> {
    fn drop(&mut self) {
        for element in &self.elements_with_snapshot {
            element.unset_snapshot_flags();
        }
    }
}

/// Layout phase-composition telemetry: windowed cumulative wall-time per
/// pipeline phase (styling / box-tree / fragment-layout / display-list),
/// gated on SERVO_SCRIPTPROF. Measure-first instrumentation deciding where
/// the intrinsic layout cost (87-97% of saturated script-thread windows)
/// actually lives before any reduction work is attempted.
mod phase_prof {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{Duration, Instant};

    pub const STYLING: usize = 0;
    pub const BOX_TREE: usize = 1;
    pub const FRAGMENT_LAYOUT: usize = 2;
    pub const DISPLAY_LIST: usize = 3;
    const NAMES: [&str; 4] = ["styling", "box-tree", "fragment-layout", "display-list"];
    const N: usize = 4;

    static NS: [AtomicU64; N] = [
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
        AtomicU64::new(0),
    ];
    static WINDOW_START: AtomicU64 = AtomicU64::new(0);

    pub fn enabled() -> bool {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ENABLED.get_or_init(|| std::env::var("SERVO_SCRIPTPROF").is_ok())
    }

    pub struct Guard {
        phase: usize,
        start: Instant,
        enabled: bool,
    }

    pub fn guard(phase: usize) -> Guard {
        Guard {
            phase,
            start: Instant::now(),
            enabled: enabled(),
        }
    }

    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.enabled {
                return;
            }
            let elapsed_ns = self.start.elapsed().as_nanos() as u64;
            NS[self.phase].fetch_add(elapsed_ns, Ordering::Relaxed);
            let now_secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let window_start = WINDOW_START.load(Ordering::Relaxed);
            if window_start == 0 {
                WINDOW_START
                    .compare_exchange(0, now_secs, Ordering::Relaxed, Ordering::Relaxed)
                    .ok();
            } else if now_secs.saturating_sub(window_start) >= 10 {
                if WINDOW_START
                    .compare_exchange(window_start, now_secs, Ordering::Relaxed, Ordering::Relaxed)
                    .is_ok()
                {
                    let mut parts = Vec::new();
                    let mut total_ms = 0u64;
                    for i in 0..N {
                        let ms = NS[i].swap(0, Ordering::Relaxed) / 1_000_000;
                        total_ms += ms;
                        parts.push(format!("{}={}ms", NAMES[i], ms));
                    }
                    eprintln!(
                        "[layoutphase] 10s window: {} | total={}ms",
                        parts.join(" "),
                        total_ms
                    );
                }
            }
        }
    }

    #[allow(dead_code)]
    pub fn record(phase: usize, dur: Duration) {
        let _ = dur;
        let _ = phase;
    }
}

bitflags! {
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub struct ReflowPhases: u8 {
        const StackingContextTreeConstruction = 1 << 0;
        const DisplayListConstruction = 1 << 1;
    }
}

impl ReflowPhases {
    /// Return the necessary phases of layout for the given [`ReflowGoal`]. Note that all
    /// [`ReflowGoals`] need the basic restyle + box tree layout + fragment tree layout,
    /// so [`ReflowPhases::empty()`] implies that.
    fn necessary(reflow_goal: &ReflowGoal) -> Self {
        let is_inset_longhand = |longhand: LonghandId| {
            matches!(
                longhand,
                LonghandId::Top |
                    LonghandId::Right |
                    LonghandId::Bottom |
                    LonghandId::Left |
                    LonghandId::InsetInlineStart |
                    LonghandId::InsetInlineEnd |
                    LonghandId::InsetBlockStart |
                    LonghandId::InsetBlockEnd
            )
        };

        let is_inset_property =
            |property: NonCustomPropertyId| match property.longhand_or_shorthand() {
                Ok(longhand) => is_inset_longhand(longhand),
                // Special case for the `All` shorthand as it has many longhands.
                Err(ShorthandId::All) => true,
                Err(shorthand) => shorthand.longhands().any(is_inset_longhand),
            };

        match reflow_goal {
            ReflowGoal::LayoutQuery(query) => match query {
                // Resolving insets requires the creation of the stacking context, but other style properties
                // do not. This should be kept in sync with `LayoutThread::query_resolved_style()`.
                QueryMsg::ResolvedStyleQuery(PropertyId::NonCustom(non_custom_property_id))
                    if is_inset_property(*non_custom_property_id) =>
                {
                    Self::StackingContextTreeConstruction
                },
                QueryMsg::ResolvedStyleQuery(_) => Self::empty(),
                QueryMsg::NodesFromPointQuery => {
                    Self::StackingContextTreeConstruction | Self::DisplayListConstruction
                },
                QueryMsg::AccessKitNodeQuery |
                QueryMsg::BoxArea |
                QueryMsg::BoxAreas |
                QueryMsg::ElementsFromPoint |
                QueryMsg::FlushForUpdateTheRenderingQuery |
                QueryMsg::OffsetParentQuery |
                QueryMsg::ScrollingAreaOrOffsetQuery |
                QueryMsg::TextIndexOrSegmentQuery => Self::StackingContextTreeConstruction,
                QueryMsg::ClientRectQuery |
                QueryMsg::CurrentCSSZoomQuery |
                QueryMsg::EffectiveOverflow |
                QueryMsg::ElementInnerOuterTextQuery |
                QueryMsg::InnerWindowDimensionsQuery |
                QueryMsg::PaddingQuery |
                QueryMsg::ResolvedFontStyleQuery |
                QueryMsg::ScrollParentQuery |
                QueryMsg::StyleQuery => Self::empty(),
            },
            ReflowGoal::UpdateScrollNode(..) | ReflowGoal::UpdateTheRendering => {
                Self::StackingContextTreeConstruction | Self::DisplayListConstruction
            },
        }
    }
}

/// Summarizes changes after flushing stylesheets on the `Stylist`.
struct StylistStylesheetUpdate {
    /// Information about what kind of selectors changed.
    invalidation_set: StylesheetInvalidationSet,
    /// A list of changes to the set of web fonts.
    changed_web_fonts: WebFontSetDifference,
}
