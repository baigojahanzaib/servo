/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;
use std::rc::Rc;

use atomic_refcell::AtomicRefCell;
use base64::Engine as _;
use cssparser::Parser;
use dom_struct::dom_struct;
use euclid::default::Transform3D;
use html5ever::{LocalName, Prefix, QualName, local_name, ns};
use js::context::{JSContext, NoGC};
use js::rust::HandleObject;
use layout_api::SVGElementData;
use servo_url::ServoUrl;
use style::attr::{AttrValue, parse_double};
use style::parser::ParserContext;
use style::properties::PropertyId;
use style::str::char_is_whitespace;
use style::stylesheets::Origin;
use style::values::specified::LengthPercentage;
use script_bindings::num::Finite;
use style_traits::ParsingMode;
use stylo_atoms::Atom;
use uuid::Uuid;
use xml5ever::serialize::TraversalScope;

use crate::dom::bindings::codegen::Bindings::DocumentBinding::DocumentMethods;
use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
use crate::dom::bindings::codegen::Bindings::SVGSVGElementBinding::SVGSVGElementMethods;
use crate::dom::bindings::codegen::Bindings::SVGTransformBinding::SVGTransformMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot, LayoutDom};
use crate::dom::bindings::str::DOMString;
use crate::dom::console::Console;
use crate::dom::css::cssstyledeclaration::CSSStyleDeclaration;
use crate::dom::document::Document;
use crate::dom::dommatrix::DOMMatrix;
use crate::dom::dompoint::DOMPoint;
use crate::dom::domrect::DOMRect;
use crate::dom::element::attributes::storage::AttrRef;
use crate::dom::element::{AttributeMutation, Element};
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::node::{
    ChildrenMutation, CloneChildrenFlag, Node, NodeDamage, NodeTraits, UnbindContext,
};
use crate::dom::svg::svganimatedlength::SVGAnimatedLength;
use crate::dom::svg::svgangle::SVGAngle;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svggraphicselement::SVGGraphicsElement;
use crate::dom::svg::svglength::SVGLength;
use crate::dom::svg::svgnumber::SVGNumber;
use crate::dom::svg::svgtransform::SVGTransform;
use crate::dom::svg::svguseelement::SVGUseElement;
use crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio;
use crate::dom::svg::svganimatedrect::SVGAnimatedRect;

thread_local! {
    /// Reentrancy guard for the cross-document use re-resolution pass in
    /// `bind_to_tree`: re-resolution inserts use-instance clones
    /// synchronously, and when cloned sprite content itself contains svg
    /// roots that bind outside UA shadow trees, the nested bind re-enters
    /// the same pass — unbounded mutual recursion that blows the script
    /// thread stack (EXC_BAD_ACCESS, the chatgpt.com/netlify.com crash
    /// class). The nested pass is redundant anyway: the outer traversal
    /// already covers the whole document.
    static RE_RESOLUTION_IN_PROGRESS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

#[dom_struct]
pub(crate) struct SVGSVGElement {
    svggraphicselement: SVGGraphicsElement,
    #[no_trace]
    uuid: Uuid,
    viewbox_ratio: Cell<Option<f32>>,
    // The XML source of subtree rooted at this SVG element, serialized into
    // a base64 encoded `data:` url. This is cached to avoid recomputation
    // on each layout and must be invalidated when the subtree changes.
    #[no_trace]
    cached_serialized_data_url: AtomicRefCell<Option<Result<ServoUrl, ()>>>,
    /// Whether the cached serialization is stale and needs to be re-serialized
    /// on the next layout pass. Keeping the previous URL intact while stale lets
    /// layout keep painting the previous rasterization and skip re-rasterization
    /// when the new serialization is identical.
    needs_reserialization: Cell<bool>,
    /// SVG document timeline state, per
    /// <https://svgwg.org/svg2-draft/struct.html#svg-document-timeline>.
    /// The epoch is the element's creation instant — with no SMIL support the
    /// timeline drives nothing yet, so the sub-second skew against document
    /// load is presently unobservable.
    timeline_epoch: std::cell::Cell<std::time::Instant>,
    timeline_base: Cell<f64>,
    timeline_offset: Cell<f64>,
    timeline_paused: Cell<bool>,
    /// Reentrancy guard: serialization reads computed styles, which can flush
    /// layout synchronously and re-enter serialization for the same element.
    serialization_in_progress: Cell<bool>,
    /// Maps the `id` values present in the serialized hit-testing subtree
    /// (natural or injected) back to the original DOM elements, rebuilt on
    /// every serialization. See `svg_hit_test` for the overall design.
    hit_test_id_map: script_bindings::cell::DomRefCell<
        Vec<(script_bindings::str::DOMString, Dom<Element>)>,
    >,
    /// The parsed usvg geometry tree for the cached serialization, keyed by
    /// the data url it was built from so it is reparse-on-change only.
    #[no_trace]
    hit_test_tree: script_bindings::cell::DomRefCell<Option<(ServoUrl, Box<usvg::Tree>)>>,
}


/// Substitute zero width/height on the serialized svg root with an epsilon
/// size so usvg accepts the document. Returns None when no zero-size root
/// dimensions are present.
fn patch_zero_size_svg_root(xml: &str) -> Option<String> {
    let tag_end = xml.find('>')?;
    let tag = &xml[..tag_end];
    if !tag.starts_with("<svg") {
        return None;
    }
    let mut patched = tag.to_string();
    let mut any = false;
    for attr in ["width", "height"] {
        for zero in [format!("{}=\"0\"", attr), format!("{}=\"0px\"", attr)] {
            if patched.contains(&zero) {
                patched = patched.replacen(&zero, &format!("{}=\"0.01\"", attr), 1);
                any = true;
            }
        }
    }
    if !any {
        return None;
    }
    Some(format!("{}{}", patched, &xml[tag_end..]))
}

/// Bounding box of the raw path endpoint/control-point cloud. Used as a
/// fallback for degenerate geometry (zero-length lines, move-only paths),
/// where the tight bounds collapse and usvg reports the empty rectangle
/// instead of the degenerate point/line box the spec requires.
fn path_point_cloud_bbox(data: &tiny_skia_path::Path) -> Option<usvg::Rect> {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut any = false;
    let mut extend = |x: f32, y: f32| {
        any = true;
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    };
    for segment in data.segments() {
        match segment {
            tiny_skia_path::PathSegment::MoveTo(p) | tiny_skia_path::PathSegment::LineTo(p) => {
                extend(p.x, p.y);
            },
            tiny_skia_path::PathSegment::QuadTo(p1, p2) => {
                extend(p1.x, p1.y);
                extend(p2.x, p2.y);
            },
            tiny_skia_path::PathSegment::CubicTo(p1, p2, p3) => {
                extend(p1.x, p1.y);
                extend(p2.x, p2.y);
                extend(p3.x, p3.y);
            },
            tiny_skia_path::PathSegment::Close => {},
        }
    }
    if !any {
        return None;
    }
    usvg::Rect::from_ltrb(min_x, min_y, max_x, max_y)
}


impl SVGSVGElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGSVGElement {
        SVGSVGElement {
            svggraphicselement: SVGGraphicsElement::new_inherited(local_name, prefix, document),
            uuid: Uuid::new_v4(),
            viewbox_ratio: Default::default(),
            cached_serialized_data_url: Default::default(),
            needs_reserialization: Cell::new(true),
            serialization_in_progress: Cell::new(false),
            timeline_epoch: std::cell::Cell::new(std::time::Instant::now()),
            timeline_base: Cell::new(0.0),
            timeline_offset: Cell::new(0.0),
            timeline_paused: Cell::new(false),
            hit_test_id_map: Default::default(),
            hit_test_tree: Default::default(),
        }
    }

    #[cfg_attr(crown, allow(crown::unrooted_must_root))]
    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGSVGElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGSVGElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }

    /// Current SVG document timeline reading in seconds, honoring the pause
    /// state per <https://svgwg.org/svg2-draft/struct.html#svg-document-timeline>.
    fn current_timeline_time(&self) -> f64 {
        if self.timeline_paused.get() {
            self.timeline_offset.get()
        } else {
            self.timeline_offset.get() + self.timeline_epoch.get().elapsed().as_secs_f64()
                - self.timeline_base.get()
        }
    }

    pub(crate) fn serialize_and_cache_subtree(&self, cx: &mut js::context::JSContext) -> bool {
        if self.serialization_in_progress.get() {
            // A nested serialization triggered by a style-induced layout flush:
            // the outer serialization will complete and cache the result.
            return false;
        }
        self.serialization_in_progress.set(true);
        let changed = self.serialize_and_cache_subtree_inner(cx);
        self.serialization_in_progress.set(false);
        changed
    }

    fn serialize_and_cache_subtree_inner(&self, cx: &mut js::context::JSContext) -> bool {
        self.needs_reserialization.set(false);
        let document_fragment = self.owner_document().CreateDocumentFragment(cx);
        let cloned_node = Node::clone(
            cx,
            self.upcast(),
            None,
            CloneChildrenFlag::CloneChildren,
            None,
        );
        if document_fragment
            .upcast::<Node>()
            .AppendChild(cx, &cloned_node)
            .is_err()
        {
            error!("Unable to clone SVG tree");
            return self.replace_cached_serialized_data_url(Err(()));
        }

        // The serialized subtree is rasterized in isolation, without any of the
        // document's stylesheets. Copy the computed values of the SVG presentation
        // properties onto the clone as inline style so that CSS-driven painting
        // (fills, strokes, opacities, text styling) survives rasterization.
        self.inline_computed_styles_into_clone(cx, self.upcast(), &cloned_node);

        self.process_use_elements(cx, &cloned_node);

        let Ok(xml_source) = cloned_node.xml_serialize(TraversalScope::IncludeNode) else {
            return self.replace_cached_serialized_data_url(Err(()));
        };

        let xml_source: String = xml_source.into();
        let base64_encoded_source = base64::engine::general_purpose::STANDARD.encode(xml_source);
        let data_url = format!("data:image/svg+xml;base64,{base64_encoded_source}");
        match ServoUrl::parse(&data_url) {
            Ok(url) => self.replace_cached_serialized_data_url(Ok(url)),
            Err(error) => {
                error!("Unable to parse serialized SVG data url: {error}");
                false
            },
        }
    }

    fn replace_cached_serialized_data_url(&self, new_result: Result<ServoUrl, ()>) -> bool {
        let prev = self.cached_serialized_data_url.borrow().clone();
        if prev.as_ref() == Some(&new_result) {
            return false;
        }
        if let Some(Ok(old_url)) = prev {
            let owner_window = self.owner_window();
            owner_window.layout_mut().remove_cached_image(&old_url);
            owner_window.image_cache().evict_completed_image(
                &old_url,
                owner_window.origin().immutable(),
                &None,
            );
        }
        *self.cached_serialized_data_url.borrow_mut() = Some(new_result);
        true
    }

    fn inline_computed_styles_into_clone(&self, cx: &mut JSContext, original: &Node, clone: &Node) {
        // Presentation properties whose computed values are baked into the
        // serialization so that the isolated rasterization matches the document.
        // NOTE: `display` is deliberately excluded: SVG-internal elements compute
        // to `display: none` in this engine (they do not participate in box
        // layout), so copying it would hide everything in the rasterization.
        const INLINED_PROPERTIES: &[&str] = &[
            "fill",
            "fill-opacity",
            "fill-rule",
            "stroke",
            "stroke-width",
            "stroke-opacity",
            "stroke-linecap",
            "stroke-linejoin",
            "stroke-miterlimit",
            "stroke-dasharray",
            "stroke-dashoffset",
            "opacity",
            "color",
            "visibility",
            "stop-color",
            "stop-opacity",
            "font-family",
            "font-size",
            "font-weight",
            "font-style",
            "font-stretch",
            "text-anchor",
            "letter-spacing",
            "dominant-baseline",
            "alignment-baseline",
            "clip-rule",
        ];
        use crate::dom::bindings::codegen::Bindings::CSSStyleDeclarationBinding::CSSStyleDeclarationMethods;
        use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;

        let window = self.owner_window();
        // The clone is an exact deep copy, so preorder traversals of the two
        // subtrees correspond element-for-element.
        self.hit_test_id_map.borrow_mut().clear();
        let originals: Vec<DomRoot<Node>> = original.traverse_preorder(ShadowIncluding::No).collect();
        let clones: Vec<DomRoot<Node>> = clone.traverse_preorder(ShadowIncluding::No).collect();
        for (original_node, clone_node) in originals.iter().zip(clones.iter()) {
            let (Some(original_element), Some(clone_element)) = (
                original_node.downcast::<Element>(),
                clone_node.downcast::<Element>(),
            ) else {
                continue;
            };
            if !original_element.is_connected() {
                continue;
            }
            // Thread element identity into the serialization for shadow-geometry
            // hit testing: elements already carrying an id keep it (internal
            // references depend on it), others get a synthetic one. The clone is
            // detached, so injection never affects the document.
            let id_value = clone_element.get_string_attribute(&local_name!("id"));
            let id_value = if id_value.str().is_empty() {
                let index = self.hit_test_id_map.borrow().len();
                let synthetic = DOMString::from(format!("servo-hittest-{index}"));
                clone_element.set_attribute_from_parser(
                    cx,
                    QualName::new(None, ns!(), local_name!("id")),
                    synthetic.clone(),
                );
                synthetic
            } else {
                id_value
            };
            self.hit_test_id_map
                .borrow_mut()
                .push((id_value, Dom::from_ref(original_element)));
            let computed = window.GetComputedStyle(cx, original_element, None);
            let mut style = String::new();
            // Parser-style attribute insertion does not overwrite an existing
            // style attribute. Preserve the authored declarations that are not
            // being baked, but replace the baked ones with their resolved
            // values (including values that previously came from !important
            // rules or custom properties). Work on a private copy; never
            // mutate the source element's declaration block.
            let mut remaining_declarations = if clone_element.namespace() == &ns!(svg) {
                let attribute = original_element.style_attribute().borrow();
                attribute.as_ref().map(|block| {
                    let document = original_element.owner_document();
                    let guard = document.style_shared_author_lock().read();
                    block.read_with(&guard).clone()
                })
            } else {
                None
            };
            for property in INLINED_PROPERTIES {
                let value = computed
                    .upcast::<CSSStyleDeclaration>()
                    .GetPropertyValue(cx, DOMString::from(*property));
                let value = value.str();
                if !value.is_empty() {
                    if let Some(declarations) = remaining_declarations.as_mut() &&
                        let Ok(id) = PropertyId::parse_enabled_for_all_content(property) &&
                        let Some(first) = declarations.first_declaration_to_remove(&id)
                    {
                        declarations.remove_property(&id, first);
                    }
                    style.push_str(property);
                    style.push_str(": ");
                    style.push_str(&value);
                    style.push_str("; ");
                }
            }
            if style.is_empty() {
                continue;
            }
            if clone_element.namespace() == &ns!(svg) {
                if let Some(declarations) = remaining_declarations {
                    let mut merged = String::new();
                    declarations.to_css(&mut merged).unwrap();
                    // Serialize parsed declarations rather than concatenate raw
                    // authored text, which can end in an unclosed CSS token.
                    if !merged.is_empty() {
                        merged.push_str("; ");
                    }
                    merged.push_str(&style);
                    style = merged;
                }
                let name = local_name!("style");
                let value =
                    clone_element.parse_attribute(&ns!(), &name, DOMString::from(style));
                clone_element.set_attribute_with_namespace(
                    cx, name.clone(), value, name, ns!(), None,
                );
            } else {
                // Leave the existing behavior for non-SVG foreign content.
                clone_element.set_attribute_from_parser(
                    cx,
                    QualName::new(None, ns!(), local_name!("style")),
                    DOMString::from(style),
                );
            }
        }
    }

    /// Shadow-geometry hit testing inside this svg viewport, per
    /// `svg_hit_test`. `client_point` is in CSS px relative to the viewport.
    /// Returns the innermost hit element, or None when nothing in the subtree
    /// intercepts the point (the caller then keeps whatever the ordinary
    /// hit test found — typically this root element itself).

    /// Parse (or reuse) the cached usvg geometry tree for the current
    /// serialization. Returns false when no tree is available.
    fn ensure_hit_test_tree(&self, cx: &mut js::context::JSContext) -> bool {
        self.serialize_and_cache_subtree(cx);
        let cached_url = self.cached_serialized_data_url.borrow().clone();
        let Some(Ok(url)) = cached_url else {
            return false;
        };
        let needs_parse = match &*self.hit_test_tree.borrow() {
            Some((cached, _)) => *cached != url,
            None => true,
        };
        if needs_parse {
            let data_url = url.as_str();
            let Some(base64_start) = data_url.find(";base64,") else {
                return false;
            };
            let encoded = &data_url[base64_start + 8..];
            let Ok(xml_bytes) =
                base64::engine::Engine::decode(&base64::engine::general_purpose::STANDARD, encoded)
            else {
                return false;
            };
            let Ok(xml) = String::from_utf8(xml_bytes) else {
                return false;
            };
            let options = self.owner_window().image_cache().usvg_options();
            // usvg rejects documents whose root width/height is zero, but
            // getBBox must reflect geometry regardless of viewport size.
            // Retry with a substituted epsilon-size viewport: user-unit
            // geometry is unaffected, and percentage lengths (which would
            // resolve against a zero viewport as zero) remain near-zero.
            let parsed = usvg::Tree::from_str(&xml, &options).or_else(|_| {
                match patch_zero_size_svg_root(&xml) {
                    Some(patched) => usvg::Tree::from_str(&patched, &options),
                    None => usvg::Tree::from_str(&xml, &options),
                }
            });
            let Ok(tree) = parsed else {
                return false;
            };
        *self.hit_test_tree.borrow_mut() = Some((url.clone(), Box::new(tree)));
        }
        true
    }

    /// The scaling factor from the svg viewport's user units to css pixels:
    /// the rasterized image fills the element's border box.
    fn user_unit_scale(&self, cx: &mut js::context::JSContext) -> Option<(f32, f32, f32, f32)> {
        let rect = self.upcast::<crate::dom::node::Node>().border_box(cx).unwrap_or_default();
        let width = rect.size.width.to_f32_px();
        let height = rect.size.height.to_f32_px();
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let tree_borrow = self.hit_test_tree.borrow();
        let (_, tree) = tree_borrow.as_ref()?;
        let tree_size = tree.size();
        Some((
            rect.origin.x.to_f32_px(),
            rect.origin.y.to_f32_px(),
            width / tree_size.width(),
            height / tree_size.height(),
        ))
    }

    /// The serialized-fragment id under which the given element appears in
    /// the shadow geometry tree.
    fn shadow_id_for(&self, element: &Element) -> Option<String> {
        self.hit_test_id_map
            .borrow()
            .iter()
            .find(|(_, mapped)| std::ptr::eq(&**mapped as &Element, element))
            .map(|(id, _)| id.str().to_string())
    }

    /// The bounding box of the element's geometry in the svg viewport's
    /// document user space (including all transforms), per the shadow
    /// geometry tree. Returns None when the element has no geometry.

    pub(crate) fn shadow_document_bbox(
        &self,
        cx: &mut js::context::JSContext,
        element: &Element,
    ) -> Option<(f32, f32, f32, f32)> {
        if !self.ensure_hit_test_tree(cx) {
            return None;
        }
        let id = self.shadow_id_for(element)?;
        let tree_borrow = self.hit_test_tree.borrow();
        let (_, tree) = tree_borrow.as_ref()?;
        fn find_abs(group: &usvg::Group, id: &str) -> Option<usvg::Rect> {
            for node in group.children() {
                match node {
                    usvg::Node::Group(child) => {
                        if child.id() == id {
                            return child.abs_bounding_box();
                        }
                        if let Some(rect) = find_abs(child, id) {
                            return Some(rect);
                        }
                    },
                    usvg::Node::Path(path) => {
                        if path.id() == id {
                            return path.abs_bounding_box();
                        }
                    },
                    usvg::Node::Image(image) => {
                        if image.id() == id {
                            return Some(image.abs_bounding_box());
                        }
                    },
                    usvg::Node::Text(text) => {
                        if text.id() == id {
                            return Some(text.abs_bounding_box());
                        }
                    },
                }
            }
            None
        }
        let rect = find_abs(tree.root(), &id)?;
        Some((rect.x(), rect.y(), rect.width(), rect.height()))
    }

    /// The bounding box of the element's geometry in its own local user space
    /// (excluding the element's own transform), per the shadow geometry tree:
    /// the getBBox semantics.
    pub(crate) fn shadow_local_bbox(
        &self,
        cx: &mut js::context::JSContext,
        element: &Element,
    ) -> Option<(f32, f32, f32, f32)> {
        if !self.ensure_hit_test_tree(cx) {
            return None;
        }
        let id = self.shadow_id_for(element)?;
        let tree_borrow = self.hit_test_tree.borrow();
        let (_, tree) = tree_borrow.as_ref()?;
        fn find_local(group: &usvg::Group, id: &str) -> Option<usvg::Rect> {
            for node in group.children() {
                match node {
                    usvg::Node::Group(child) => {
                        if child.id() == id {
                            return child.bounding_box();
                        }
                        if let Some(rect) = find_local(child, id) {
                            return Some(rect);
                        }
                    },
                    usvg::Node::Path(path) => {
                        if path.id() == id {
                            let bbox = path.bounding_box();
                            let degenerate = bbox.is_none_or(|r| r.width() == 0.0 && r.height() == 0.0 && r.x() == 0.0 && r.y() == 0.0);
                            if degenerate {
                                if let Some(cloud) = path_point_cloud_bbox(path.data()) {
                                    return Some(cloud);
                                }
                            }
                            return bbox;
                        }
                    },
                    usvg::Node::Image(image) => {
                        if image.id() == id {
                            return Some(image.bounding_box());
                        }
                    },
                    usvg::Node::Text(text) => {
                        if text.id() == id {
                            return Some(text.bounding_box());
                        }
                    },
                }
            }
            None
        }
        let rect = find_local(tree.root(), &id)?;
        Some((rect.x(), rect.y(), rect.width(), rect.height()))
    }

    /// Convert a document user-space bounding box into client coordinates.
    pub(crate) fn shadow_client_rect(
        &self,
        cx: &mut js::context::JSContext,
        element: &Element,
    ) -> Option<(f32, f32, f32, f32)> {
        let (ux, uy, uw, uh) = self.shadow_document_bbox(cx, element)?;
        let (ox, oy, sx, sy) = self.user_unit_scale(cx)?;
        Some((ox + ux * sx, oy + uy * sy, uw * sx, uh * sy))
    }

    pub(crate) fn hit_test_inner(
        &self,
        cx: &mut js::context::JSContext,
        client_x: f32,
        client_y: f32,
    ) -> Option<DomRoot<Element>> {
        use crate::dom::svg::svg_hit_test::hit_test_path;

        if !self.ensure_hit_test_tree(cx) {
            return None;
        }
        let tree_borrow = self.hit_test_tree.borrow();
        let (_, tree) = tree_borrow.as_ref()?;

        // Convert the client point into the svg viewport's user-space units:
        // the rasterized image fills the element's border box, so scale the
        // box coordinates by the ratio of intrinsic viewport to layout size.
        let rect = self.upcast::<Node>().border_box(cx).unwrap_or_default();
        let width = rect.size.width.to_f32_px();
        let height = rect.size.height.to_f32_px();
        if width <= 0.0 || height <= 0.0 {
            return None;
        }
        let tree_size = tree.size();
        let user_x = (client_x - rect.origin.x.to_f32_px()) * tree_size.width() / width;
        let user_y = (client_y - rect.origin.y.to_f32_px()) * tree_size.height() / height;
        let point = tiny_skia_path::Point::from_xy(user_x, user_y);

        // Collect paths in paint order (depth-first document order), then walk
        // in reverse so the topmost painted shape wins.
        // Entries are (path, owner id): for glyphs inside a text node the hit
        // maps to the text element, not the flattened glyph path ids.
        let mut ordered: Vec<(&usvg::Path, String, tiny_skia_path::Transform, Option<usvg::Rect>)> =
            Vec::new();
        fn collect<'a>(
            group: &'a usvg::Group,
            owner_override: Option<&str>,
            extra_ts: tiny_skia_path::Transform,
            text_box: Option<usvg::Rect>,
            out: &mut Vec<(&'a usvg::Path, String, tiny_skia_path::Transform, Option<usvg::Rect>)>,
        ) {
            for node in group.children() {
                match node {
                    usvg::Node::Group(child) => {
                        collect(child, owner_override, extra_ts, text_box, out)
                    },
                    usvg::Node::Path(path) => {
                        let owner = owner_override.unwrap_or_else(|| path.id()).to_string();
                        out.push((path, owner, extra_ts, text_box));
                    },
                    usvg::Node::Text(text) => {
                        // Glyphs inside the flattened group are local to it:
                        // compose the text node's absolute transform, and hit
                        // test over character cells rather than glyph outlines
                        // per the spec's text hit-testing rules.
                        let composed = extra_ts.pre_concat(text.abs_transform());
                        collect(
                            text.flattened(),
                            Some(text.id()),
                            composed,
                            Some(text.abs_bounding_box()),
                            out,
                        );
                    },
                    _ => {},
                }
            }
        }
        collect(
            tree.root(),
            None,
            tiny_skia_path::Transform::default(),
            None,
            &mut ordered,
        );

        let window = self.owner_window();
        use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
        use crate::dom::css::cssstyledeclaration::CSSStyleDeclaration;
        use crate::dom::bindings::codegen::Bindings::CSSStyleDeclarationBinding::CSSStyleDeclarationMethods;

        for (path, owner_id, extra_ts, text_box) in ordered.iter().rev() {
            let Some(element) = self
                .hit_test_id_map
                .borrow()
                .iter()
                .find(|(mapped_id, _)| mapped_id.str() == owner_id.as_str())
                .map(|(_, element)| DomRoot::from_ref(&**element))
            else {
                continue;
            };

            let computed = window.GetComputedStyle(cx, &element, None);
            let computed = computed.upcast::<CSSStyleDeclaration>();
            let mut get_value = |name: &str| -> String {
                computed
                    .GetPropertyValue(cx, DOMString::from(name))
                    .str()
                    .to_string()
            };
            let pointer_events = get_value("pointer-events");
            let visibility = get_value("visibility");
            let fill = get_value("fill");
            let stroke = get_value("stroke");

            if pointer_events == "none" {
                continue;
            }

            if pointer_events.to_ascii_lowercase() == "bounding-box" {
                // The bounding-box keyword hit tests the element's bounding
                // box regardless of fill, stroke or visibility.
                let bbox_owner = if let Some(tb) = text_box {
                    Some(*tb)
                } else {
                    path.abs_bounding_box()
                };
                if let Some(bbox) = bbox_owner {
                    let in_bbox = point.x >= bbox.left() && point.x <= bbox.right() &&
                        point.y >= bbox.top() && point.y <= bbox.bottom();
                    if in_bbox {
                        return Some(element);
                    }
                }
                continue;
            }

            // The stroke *region* is defined by stroke-width regardless of
            // whether the stroke paint is none, so it must come from the
            // computed style rather than the rasterized paint.
            let stroke_width: f32 = get_value("stroke-width")
                .trim_end_matches("px")
                .parse()
                .unwrap_or_else(|_| {
                    path.stroke().map(|stroke| stroke.width().get()).unwrap_or(0.0)
                });
            let effective_transform = extra_ts.pre_concat(path.abs_transform());
            let (mut in_fill, mut in_stroke) =
                hit_test_path(path.data(), effective_transform, stroke_width, point);
            if let Some(ink_box) = text_box {
                // Hit testing text is defined over character cells, per
                // <https://svgwg.org/svg2-draft/text.html#lpardclicka>: the
                // em-square vertical span around the ink bounding box is the
                // approximation used here (caps fill most of their cells).
                let font_size: f32 = get_value("font-size")
                    .trim_end_matches("px")
                    .parse()
                    .unwrap_or(16.0);
                let cell_bottom = ink_box.bottom() + font_size * 0.25;
                let cell_top = ink_box.bottom() - font_size;
                let in_cell = point.x >= ink_box.left() && point.x <= ink_box.right() &&
                    point.y >= cell_top && point.y <= cell_bottom;
                if in_cell {
                    in_fill = true;
                    if stroke_width > 0.0 {
                        in_stroke = true;
                    }
                }
            }
            if !in_fill && !in_stroke {
                continue;
            }

            let visible = visibility == "visible";
            // "Painted" is about the paint property value, not its opacity:
            // fill-opacity or stroke-opacity of zero still counts as painted.
            let fill_painted = fill != "none";
            let stroke_painted = stroke != "none";

            // <https://svgwg.org/svg2-draft/interact.html#PointerEventsProperty>
            // Computed keywords serialize lowercase; the SVG camelCase values
            // are the same keywords case-insensitively.
            let hit = match pointer_events.to_ascii_lowercase().as_str() {
                "visiblepainted" | "auto" => {
                    visible && ((in_fill && fill_painted) || (in_stroke && stroke_painted))
                },
                "visiblefill" => visible && in_fill,
                "visiblestroke" => visible && in_stroke,
                "visible" => visible && (in_fill || in_stroke),
                "painted" => (in_fill && fill_painted) || (in_stroke && stroke_painted),
                "fill" => in_fill,
                "stroke" => in_stroke,
                "all" => in_fill || in_stroke,
                _ => visible && ((in_fill && fill_painted) || (in_stroke && stroke_painted)),
            };
            if hit {
                return Some(element);
            }
        }

        // Group-level fallback for pointer-events: bounding-box — a group is
        // hit anywhere inside the union of its descendants' bounding boxes,
        // even where no descendant shape hits. Groups evaluate innermost
        // first; paths already had priority as the more specific hit.
        fn collect_groups<'a>(
            group: &'a usvg::Group,
            depth: usize,
            out: &mut Vec<(&'a usvg::Group, usize)>,
        ) {
            for node in group.children() {
                if let usvg::Node::Group(child) = node {
                    out.push((child, depth));
                    collect_groups(child, depth + 1, out);
                }
            }
        }
        let mut groups: Vec<(&usvg::Group, usize)> = Vec::new();
        collect_groups(tree.root(), 0, &mut groups);
        groups.sort_by(|a, b| b.1.cmp(&a.1));
        for (group, _) in groups.iter() {
            let id = group.id();
            if id.is_empty() {
                continue;
            }
            let Some(element) = self
                .hit_test_id_map
                .borrow()
                .iter()
                .find(|(mapped_id, _)| mapped_id.str() == id)
                .map(|(_, element)| DomRoot::from_ref(&**element))
            else {
                continue;
            };
            let computed = window.GetComputedStyle(cx, &element, None);
            let computed = computed.upcast::<CSSStyleDeclaration>();
            let pointer_events = computed
                .GetPropertyValue(cx, DOMString::from("pointer-events"))
                .str()
                .to_string();
            if pointer_events.to_ascii_lowercase() != "bounding-box" {
                continue;
            }
            if let Some(bbox) = group.abs_bounding_box() {
                let in_bbox = point.x >= bbox.left() && point.x <= bbox.right() &&
                    point.y >= bbox.top() && point.y <= bbox.bottom();
                if in_bbox {
                    return Some(element);
                }
            }
        }
        None
    }

    fn process_use_elements(&self, cx: &mut JSContext, root_node: &Node) {
        // The detached clone no longer belongs to the original tree scope.
        // Pair uses with their original nodes before appending any referenced
        // definitions; modifying the clone during traversal would invalidate
        // the pairing and could revisit newly appended uses.
        let uses: Vec<(DomRoot<SVGUseElement>, DomRoot<SVGUseElement>)> = self
            .upcast::<Node>()
            .traverse_preorder(ShadowIncluding::No)
            .zip(root_node.traverse_preorder(ShadowIncluding::No))
            .filter_map(|(original, cloned)| {
                Some((
                    DomRoot::downcast::<SVGUseElement>(original)?,
                    DomRoot::downcast::<SVGUseElement>(cloned)?,
                ))
            })
            .collect();

        for (original, cloned) in uses {
            self.process_single_use_element(cx, &original, cloned.upcast::<Element>(), root_node);
        }
    }

    fn process_single_use_element(
        &self,
        cx: &mut JSContext,
        original_use: &SVGUseElement,
        use_element: &Element,
        root_node: &Node,
    ) {
        let Some(referenced_element) = original_use.fragment_reference_target(cx) else {
            return;
        };
        let referenced_node = referenced_element.upcast::<Node>();

        // Don't use this node if it doesn't have an `<svg>` ancestor.
        if !referenced_node
            .inclusive_ancestors_unrooted(cx.no_gc(), ShadowIncluding::No)
            .any(|ancestor| ancestor.is::<SVGSVGElement>())
        {
            return;
        };

        // Don't use this node if it already exists within the same `<svg>` element.
        if referenced_node
            .inclusive_ancestors_unrooted(cx.no_gc(), ShadowIncluding::No)
            .any(|ancestor| *ancestor == self.upcast())
        {
            return;
        };

        let cloned_node = Node::clone(
            cx,
            referenced_node,
            None,
            CloneChildrenFlag::CloneChildren,
            None,
        );

        // The `<use>` element's own attributes must apply to the referenced
        // content: per SVG2 the clone is generated inside a shadow tree that
        // inherits presentation attributes (`fill`, `stroke`, ...) from the
        // `<use>`, and the use's `x`/`y` translate it. Since this serialized
        // rasterization has no shadow tree, approximate it by copying the
        // use's attributes onto the clone — `set_attribute_from_parser`
        // never overwrites, so the referenced element's own attributes keep
        // winning, exactly like the spec's inheritance order. Without this,
        // sprite-sheet icons rendered black regardless of the use's fill.
        if let Some(clone_element) = cloned_node.downcast::<Element>() {
            let mut copies: Vec<(DOMString, Option<Prefix>, DOMString)> = Vec::new();
            let mut x = DOMString::new();
            let mut y = DOMString::new();
            let mut use_transform = DOMString::new();
            for attr in use_element.attrs().borrow().iter() {
                let local = attr.local_name().clone();
                if *attr.namespace() != ns!() {
                    continue;
                }
                if local == local_name!("href") || local == local_name!("id") {
                    continue;
                }
                let value = attr.to_dom_string();
                if local == local_name!("x") {
                    x = value;
                    continue;
                }
                if local == local_name!("y") {
                    y = value;
                    continue;
                }
                if local == local_name!("transform") {
                    // The use's transform applies to the clone too — merged
                    // below rather than copied verbatim.
                    use_transform = value;
                    continue;
                }
                copies.push((
                    DOMString::from(&**attr.local_name()),
                    attr.prefix().cloned(),
                    value,
                ));
            }
            for (name, prefix, value) in copies {
                // Namespaced attributes were filtered out above, so the
                // prefix is always None here in practice.
                let local = LocalName::from(&*name.str());
                clone_element.set_attribute_from_parser(
                    cx,
                    QualName::new(prefix, ns!(), local),
                    value,
                );
            }
            // `x`/`y` on `<use>` translate the clone; fold them into its
            // transform attribute ahead of any transform it already has.
            let x_off = parse_double(&x.str()).unwrap_or(0.0);
            let y_off = parse_double(&y.str()).unwrap_or(0.0);
            if clone_element
                .get_string_attribute(&local_name!("transform"))
                .str()
                .is_empty()
            {
                let mut parts: Vec<String> = Vec::new();
                if x_off != 0.0 || y_off != 0.0 {
                    parts.push(format!("translate({x_off} {y_off})"));
                }
                if !use_transform.str().is_empty() {
                    parts.push(use_transform.str().to_string());
                }
                if !parts.is_empty() {
                    clone_element.set_attribute_from_parser(
                        cx,
                        QualName::new(None, ns!(), local_name!("transform")),
                        DOMString::from(parts.join(" ")),
                    );
                }
            }
        }
        let _ = root_node.AppendChild(cx, &cloned_node);
    }

    pub(crate) fn has_cached_serialization(&self) -> bool {
        self.cached_serialized_data_url.borrow().is_some()
    }

    pub(crate) fn invalidate_cached_serialized_subtree_and_rasterization_result(
        &self,
        no_gc: &NoGC,
    ) {
        // Keep the previous serialized URL and rasterization alive until
        // re-serialization produces a different URL and the replacement's
        // WebRender key is live, preventing blank-icon frames on hover or
        // ancestor attribute mutations.
        self.needs_reserialization.set(true);
        self.upcast::<Node>().dirty(no_gc, NodeDamage::Other);
    }

    /// <https://www.w3.org/TR/SVG11/coords.html#ViewBoxAttribute>
    fn ratio_from_view_box(&self, view_box: &str) -> Option<f32> {
        // A comma is a separator, not an optional leading or trailing token.
        // Reject empty comma-delimited fields before splitting whitespace.
        if view_box
            .split(',')
            .any(|part| part.trim_matches(char_is_whitespace).is_empty())
        {
            return None;
        }

        let mut iter = view_box
            .split(|c| char_is_whitespace(c) || c == ',')
            .filter(|part| !part.is_empty());
        let min_x = iter.next().and_then(|string| parse_double(string).ok())?;
        let min_y = iter.next().and_then(|string| parse_double(string).ok())?;
        let width = iter.next().and_then(|string| parse_double(string).ok())?;
        let height = iter.next().and_then(|string| parse_double(string).ok())?;

        // SVG viewBox coordinates are represented as finite floats. In
        // particular, don't cache an inf/inf or divide by an underflowed zero.
        if iter.next().is_some() ||
            ![min_x, min_y, width, height]
                .iter()
                .all(|value| (*value as f32).is_finite())
        {
            return None;
        }
        if width < 0.0 || height < 0.0 {
            Console::error_to_console(
                &self.global(),
                "ViewBox does not have valid dimension".into(),
            );
            return None;
        }
        if width as f32 == 0.0 || height as f32 == 0.0 {
            return None;
        }

        let ratio = (width / height) as f32;
        (ratio.is_finite() && ratio > 0.0).then_some(ratio)
    }
}

impl<'dom> LayoutDom<'dom, SVGSVGElement> {
    pub(crate) fn data(self) -> SVGElementData<'dom> {
        let svg_id = self.unsafe_get().uuid;
        let element = self.upcast::<Element>();
        let width = element.get_attr_for_layout(&ns!(), &local_name!("width"));
        let height = element.get_attr_for_layout(&ns!(), &local_name!("height"));
        let view_box_ratio = self.unsafe_get().viewbox_ratio.get();
        let source = self
            .unsafe_get()
            .cached_serialized_data_url
            .borrow()
            .clone();
        let needs_serialization =
            source.is_none() || self.unsafe_get().needs_reserialization.get();
        SVGElementData {
            source,
            needs_serialization,
            width,
            height,
            view_box_ratio,
            svg_id,
        }
    }
}

impl SVGSVGElementMethods<crate::DomTypeHolder> for SVGSVGElement {
    /// <https://svgwg.org/svg2-draft/>
    fn ViewBox(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedRect> {
        self.upcast::<SVGElement>().animated_rect(cx, &local_name!("viewBox"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn PreserveAspectRatio(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        self.upcast::<SVGElement>().animated_preserve_aspect_ratio(cx)
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGPoint>
    fn CreateSVGPoint(&self, cx: &mut JSContext) -> DomRoot<DOMPoint> {
        DOMPoint::new(cx, &self.global(), 0.0, 0.0, 0.0, 1.0)
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGMatrix>
    fn CreateSVGMatrix(&self, cx: &mut JSContext) -> DomRoot<DOMMatrix> {
        DOMMatrix::new(cx, &self.global(), true, Transform3D::identity())
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGRect>
    fn CreateSVGRect(&self, cx: &mut JSContext) -> DomRoot<DOMRect> {
        DOMRect::new(cx, &self.global(), 0.0, 0.0, 0.0, 0.0)
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGNumber>
    fn CreateSVGNumber(&self, cx: &mut JSContext) -> DomRoot<SVGNumber> {
        SVGNumber::new(cx, &self.global())
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGLength>
    fn CreateSVGLength(&self, cx: &mut JSContext) -> DomRoot<SVGLength> {
        SVGLength::new(cx, &self.global())
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGAngle>
    fn CreateSVGAngle(&self, cx: &mut JSContext) -> DomRoot<SVGAngle> {
        SVGAngle::new(cx, &self.global())
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGTransform>
    fn CreateSVGTransform(&self, cx: &mut JSContext) -> DomRoot<SVGTransform> {
        SVGTransform::new(cx, &self.global())
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__createSVGTransformFromMatrix>
    fn CreateSVGTransformFromMatrix(
        &self,
        cx: &mut JSContext,
        matrix: &crate::dom::bindings::codegen::Bindings::DOMMatrixBinding::DOMMatrix2DInit,
    ) -> DomRoot<SVGTransform> {
        let transform = SVGTransform::new(cx, &self.global());
        transform.SetMatrix(matrix);
        transform
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__deselectAll>
    fn DeselectAll(&self) {
        // Selection in SVG content is not yet implemented; per spec this
        // unselects any selected content, which is a no-op when nothing can
        // be selected.
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__pauseAnimations>
    fn PauseAnimations(&self) {
        if !self.timeline_paused.get() {
            self.timeline_offset.set(self.current_timeline_time());
            self.timeline_paused.set(true);
        }
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__unpauseAnimations>
    fn UnpauseAnimations(&self) {
        if self.timeline_paused.get() {
            self.timeline_base
                .set(self.timeline_epoch.get().elapsed().as_secs_f64());
            self.timeline_paused.set(false);
        }
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__animationsPaused>
    fn AnimationsPaused(&self) -> bool {
        self.timeline_paused.get()
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__getCurrentTime>
    fn GetCurrentTime(&self) -> Finite<f32> {
        Finite::new(self.current_timeline_time() as f32).unwrap()
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__setCurrentTime>
    fn SetCurrentTime(&self, seconds: Finite<f32>) {
        // Seeking adjusts the offset so that the running timeline reads the
        // requested time from this point forward.
        self.timeline_paused.set(false);
        self.timeline_base
            .set(self.timeline_epoch.get().elapsed().as_secs_f64());
        self.timeline_offset.set(*seconds as f64);
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__suspendRedraw>
    fn SuspendRedraw(&self, _max_wait_milliseconds: u32) -> u32 {
        // Deprecated no-op kept for compatibility; per spec the return value
        // is an arbitrary nonzero handle.
        1
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__unsuspendRedraw>
    fn UnsuspendRedraw(&self, _suspend_handle_id: u32) {
        // Deprecated no-op.
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__unsuspendRedrawAll>
    fn UnsuspendRedrawAll(&self) {
        // Deprecated no-op.
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__forceRedraw>
    fn ForceRedraw(&self) {
        // Deprecated no-op: rendering is continuous.
    }

    /// <https://svgwg.org/svg2-draft/>
    fn X(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("x"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Y(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length(cx, &local_name!("y"))
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Width(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("width"), 100.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/>
    fn Height(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedLength> {
        self.upcast::<SVGElement>().animated_length_lacuna(cx, &local_name!("height"), 100.0, crate::dom::svg::svglength::SVG_LENGTHTYPE_PERCENTAGE)
    }

    /// <https://svgwg.org/svg2-draft/struct.html#__svg__SVGSVGElement__getElementById>
    fn GetElementById(&self, element_id: DOMString) -> Option<DomRoot<Element>> {
        if element_id.is_empty() {
            return None;
        }

        let id = Atom::from(element_id);
        self.upcast::<Node>()
            .traverse_preorder(ShadowIncluding::No)
            .skip(1)
            .filter_map(DomRoot::downcast::<Element>)
            .find(|element| element.get_id().as_ref() == Some(&id))
    }
}

impl VirtualMethods for SVGSVGElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGGraphicsElement>() as &dyn VirtualMethods)
    }

    fn bind_to_tree(&self, cx: &mut js::context::JSContext, context: &crate::dom::node::BindContext) {
        if let Some(s) = self.super_type() {
            s.bind_to_tree(cx, context);
        }
        if context.tree_connected {
            self.owner_document().increment_inline_svg_count();
        }
        // Sprite sheets are svg-rooted and are often injected AFTER the use
        // elements that reference them (gmail/YouTube insert icons before the
        // defs arrive). A freshly-connected svg subtree may carry the missing
        // targets, so re-resolve every use in the document. Resolution is
        // idempotent: already-resolved uses cheaply reclone, unresolved ones
        // get their first chance at content.
        // Skip user-agent shadow-tree insertions: use-instance clones are svg
        // elements inserted into the use's (UA) shadow root — re-resolving from
        // there is infinite recursion (clone insertion triggers re-resolution
        // triggers clone insertion). Author shadow trees (YouTube player chrome
        // and friends) must NOT be skipped: sprites injected inside an author
        // shadow root need the same cross-invalidation as main-document ones,
        // which is exactly where video-player control icons live.
        if context.tree_connected &&
            !self.upcast::<Node>().is_in_ua_widget() &&
            !RE_RESOLUTION_IN_PROGRESS.with(|flag| flag.replace(true))
        {
            let document = self.upcast::<Node>().owner_doc();
            let this_node = self.upcast::<Node>();
            // Two-pass: collect first, act after. Re-resolution inserts
            // use-instance clones synchronously, and with a shadow-including
            // traversal those insertions land inside the traversal's own
            // scope — mutating a live traversal is unsound. The collect pass
            // is cheap relative to the rasterization work that follows.
            let mut uses = Vec::new();
            let mut svgs = Vec::new();
            for node in document
                .upcast::<Node>()
                .traverse_preorder(ShadowIncluding::Yes)
            {
                // Never touch user-agent widget content: use-instance clones
                // live there and re-resolving them is both wrong (they are
                // generated content, not author uses) and recursive.
                if node.is_in_ua_widget() {
                    continue;
                }
                if let Some(use_element) = node.downcast::<crate::dom::svg::svguseelement::SVGUseElement>() {
                    uses.push(DomRoot::from_ref(use_element));
                }
                if !std::ptr::eq(&*node as &crate::dom::node::Node, this_node) &&
                    let Some(svg) = node.downcast::<SVGSVGElement>()
                {
                    svgs.push(DomRoot::from_ref(svg));
                }
            }
            for use_element in uses {
                use_element.resolve_instance(cx);
            }
            // Rasterization reads the live document at serialization
            // time, so freshly-injected sprite content only needs every
            // OTHER svg's cached serialization dropped — re-resolution at
            // bind time can't work anyway since the injected subtree's ids
            // register after this hook runs.
            for svg in svgs {
                svg.invalidate_cached_serialized_subtree_and_rasterization_result(
                    cx.no_gc(),
                );
            }
            RE_RESOLUTION_IN_PROGRESS.with(|flag| flag.set(false));
        }
    }

    fn attribute_mutated(
        &self,
        cx: &mut js::context::JSContext,
        attr: AttrRef<'_>,
        mutation: AttributeMutation,
    ) {
        // Update the cache from the installed attribute, including removal.
        // Attribute parsing alone does not run when an attribute is removed.
        if attr.local_name() == &local_name!("viewBox") && attr.namespace() == &ns!() {
            let ratio = mutation
                .new_value(attr)
                .and_then(|value| self.ratio_from_view_box(value.as_ref()));
            self.viewbox_ratio.set(ratio);
        }

        self.super_type()
            .unwrap()
            .attribute_mutated(cx, attr, mutation);

        self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
    }

    fn attribute_affects_presentational_hints(&self, attr: AttrRef<'_>) -> bool {
        match attr.local_name() {
            &local_name!("width") | &local_name!("height") => true,
            _ => self
                .super_type()
                .unwrap()
                .attribute_affects_presentational_hints(attr),
        }
    }

    fn parse_plain_attribute(&self, name: &LocalName, value: DOMString) -> AttrValue {
        match *name {
            local_name!("width") | local_name!("height") => {
                let value = &value.str();
                let parser = &mut Parser::new(value);
                let doc = self.owner_document();
                let url = doc.url().into_url().into();
                let context = ParserContext::new(
                    Origin::Author,
                    &url,
                    None,
                    ParsingMode::ALLOW_UNITLESS_LENGTH,
                    doc.quirks_mode(),
                    /* namespaces = */ Default::default(),
                    None,
                    None,
                    /* attr_taint = */ Default::default(),
                );
                let val = LengthPercentage::parse_quirky(
                    &context,
                    parser,
                    style::values::specified::AllowQuirks::Always,
                );
                AttrValue::LengthPercentage(value.to_string(), val.ok())
            },

            _ => self
                .super_type()
                .unwrap()
                .parse_plain_attribute(name, value),
        }
    }

    fn children_changed(&self, cx: &mut JSContext, mutation: &ChildrenMutation) {
        if let Some(super_type) = self.super_type() {
            super_type.children_changed(cx, mutation);
        }

        self.invalidate_cached_serialized_subtree_and_rasterization_result(cx.no_gc());
    }

    fn unbind_from_tree(&self, cx: &mut js::context::JSContext, context: &UnbindContext<'_>) {
        if let Some(s) = self.super_type() {
            s.unbind_from_tree(cx, context);
        }

        let owner_window = self.owner_window();
        if let Some(Ok(url)) = self.cached_serialized_data_url.borrow_mut().take() {
            owner_window.layout_mut().remove_cached_image(&url);
            owner_window.image_cache().evict_completed_image(
                &url,
                owner_window.origin().immutable(),
                &None,
            );
        }
        self.needs_reserialization.set(true);
        // A removed element never re-serializes, so the deferred replace-when-ready
        // eviction would never fire — its rasterizations would leak until budget
        // eviction. Evict immediately; nothing renders this element anymore anyway.
        owner_window
            .image_cache()
            .evict_rasterized_image(&self.uuid);
        if context.tree_connected {
            self.owner_document().decrement_inline_svg_count();
        }
    }
}
