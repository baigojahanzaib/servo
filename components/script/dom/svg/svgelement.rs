/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix, local_name, ns};
use js::context::{JSContext, NoGC};
use js::rust::HandleObject;
use script_bindings::codegen::GenericBindings::ElementBinding::ScrollLogicalPosition;
use script_bindings::codegen::GenericBindings::WindowBinding::ScrollBehavior;
use script_bindings::str::DOMString;
use style::attr::AttrValue;
use style::parser::ParserContext;
use style::properties::{PropertyDeclaration, longhands};
use style::stylesheets::{CssRuleType, Origin, UrlExtraData};
use style::values::generics::NonNegative;
use style::values::specified;
use style_traits::ParsingMode;
use stylo_dom::ElementState;

use crate::dom::bindings::codegen::Bindings::HTMLOrSVGOrMathMLElementBinding::FocusOptions;
use crate::dom::bindings::codegen::Bindings::SVGElementBinding::SVGElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::{Dom, DomRoot, LayoutDom, MutNullableDom};
use crate::dom::css::cssstyledeclaration::{CSSModificationAccess, CSSStyleOwner};
use crate::dom::css::cssstyleproperties::CSSStyleProperties;
use crate::dom::document::Document;
use crate::dom::document::focus::FocusableArea;
use crate::dom::domstringmap::DOMStringMap;
use crate::dom::element::attributes::storage::AttrRef;
use crate::dom::element::{AttributeMutation, Element};
use crate::dom::node::focus::FocusTrigger;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::iterators::ShadowIncluding;
use crate::dom::node::{ChildrenMutation, Node, NodeTraits};
use crate::dom::svg::svgcircleelement::SVGCircleElement;
use crate::dom::svg::svgellipseelement::SVGEllipseElement;
use crate::dom::svg::svgimageelement::SVGImageElement;
use crate::dom::svg::svgpathelement::SVGPathElement;
use crate::dom::svg::svgrectelement::SVGRectElement;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;
use crate::dom::svg::svgsvgelement::SVGSVGElement;
use crate::dom::window::scrolling_box::{ScrollAxisState, ScrollRequirement};

#[dom_struct]
pub(crate) struct SVGElement {
    element: Element,
    style_decl: MutNullableDom<CSSStyleProperties>,
    dataset: MutNullableDom<DOMStringMap>,
    class_name: MutNullableDom<SVGAnimatedString>,
    animated_lengths: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedlength::SVGAnimatedLength>,
        )>,
    >,
    animated_strings: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedstring::SVGAnimatedString>,
        )>,
    >,
    animated_enumerations: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration>,
        )>,
    >,
    animated_numbers: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<(html5ever::LocalName, Option<u8>)>,
            Dom<crate::dom::svg::svganimatednumber::SVGAnimatedNumber>,
        )>,
    >,
    animated_integers: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<(html5ever::LocalName, Option<u8>)>,
            Dom<crate::dom::svg::svganimatedinteger::SVGAnimatedInteger>,
        )>,
    >,
    point_lists: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svgpointlist::SVGPointList>,
        )>,
    >,
    animated_rects: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedrect::SVGAnimatedRect>,
        )>,
    >,
    animated_preserve_aspect_ratios: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<
                crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio,
            >,
        )>,
    >,
    animated_length_lists: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedlengthlist::SVGAnimatedLengthList>,
        )>,
    >,
    animated_number_lists: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatednumberlist::SVGAnimatedNumberList>,
        )>,
    >,
    animated_angles: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<crate::dom::svg::svganimatedangle::SVGAnimatedAngle>,
        )>,
    >,
    animated_transform_lists: script_bindings::cell::DomRefCell<
        Vec<(
            crate::dom::bindings::trace::NoTrace<html5ever::LocalName>,
            Dom<
                crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList,
            >,
        )>,
    >,
}

impl SVGElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGElement {
        SVGElement::new_inherited_with_state(ElementState::empty(), tag_name, prefix, document)
    }

    pub(crate) fn new_inherited_with_state(
        state: ElementState,
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGElement {
        SVGElement {
            element: Element::new_inherited_with_state(state, tag_name, ns!(svg), prefix, document),
            style_decl: Default::default(),
            dataset: Default::default(),
            class_name: Default::default(),
            animated_lengths: Default::default(),
            animated_strings: Default::default(),
            animated_enumerations: Default::default(),
            animated_numbers: Default::default(),
            animated_integers: Default::default(),
            point_lists: Default::default(),
            animated_transform_lists: Default::default(),
            animated_angles: Default::default(),
            animated_length_lists: Default::default(),
            animated_number_lists: Default::default(),
            animated_rects: Default::default(),
            animated_preserve_aspect_ratios: Default::default(),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGElement::new_inherited(tag_name, prefix, document)),
            document,
            proto,
        )
    }

    fn as_element(&self) -> &Element {
        self.upcast::<Element>()
    }

    /// Lazily create (or return the cached) SVGAnimatedLength reflecting the
    /// given geometric content attribute, per SVG2 attribute reflection. The
    /// same object is returned across reads, as required by [SameObject].
    pub(crate) fn animated_integer(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: i32,
    ) -> DomRoot<crate::dom::svg::svganimatedinteger::SVGAnimatedInteger> {
        self.animated_integer_impl(cx, attribute, default_value, None)
    }

    pub(crate) fn animated_integer_pair(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: i32,
        pair_index: u8,
    ) -> DomRoot<crate::dom::svg::svganimatedinteger::SVGAnimatedInteger> {
        self.animated_integer_impl(cx, attribute, default_value, Some(pair_index))
    }

    fn animated_integer_impl(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: i32,
        pair_index: Option<u8>,
    ) -> DomRoot<crate::dom::svg::svganimatedinteger::SVGAnimatedInteger> {
        if let Some((_, existing)) = self
            .animated_integers
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == (attribute.clone(), pair_index))
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedinteger::SVGAnimatedInteger::new_backed_pair(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
            default_value,
            pair_index,
        );
        self.animated_integers
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace((attribute.clone(), pair_index)),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    pub(crate) fn point_list(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svgpointlist::SVGPointList> {
        if let Some((_, existing)) = self
            .point_lists
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == attribute.clone())
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let list = crate::dom::svg::svgpointlist::SVGPointList::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.point_lists
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*list),
            ));
        list
    }

    pub(crate) fn animated_length(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedlength::SVGAnimatedLength> {
        if let Some((_, existing)) = self
            .animated_lengths
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedlength::SVGAnimatedLength::new_backed(
            cx,
            &window,
            self.as_element(),
            attribute.clone(),
        );
        self.animated_lengths
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Like `animated_length`, but with a lacuna value used when the backing
    /// attribute is absent or invalid (per-attribute spec defaults like
    /// x2="100%").
    pub(crate) fn animated_length_lacuna(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        specified_units: f32,
        unit_type: u16,
    ) -> DomRoot<crate::dom::svg::svganimatedlength::SVGAnimatedLength> {
        let animated = self.animated_length(cx, attribute);
        if specified_units != 0.0 ||
            unit_type != crate::dom::svg::svglength::SVG_LENGTHTYPE_UNKNOWN
        {
            animated.set_lacuna(specified_units, unit_type);
        }
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedString reflecting the
    /// given content attribute (e.g. `href`), preserving [SameObject] identity.
    pub(crate) fn animated_string(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedstring::SVGAnimatedString> {
        if let Some((_, existing)) = self
            .animated_strings
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedstring::SVGAnimatedString::new_backed(
            cx,
            &window,
            self.as_element(),
            attribute.clone(),
        );
        self.animated_strings
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedEnumeration reflecting
    /// the given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_enumeration(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        keywords: &'static [(u16, &'static str)],
        default_value: u16,
    ) -> DomRoot<crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration> {
        if let Some((_, existing)) = self
            .animated_enumerations
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
            keywords,
            default_value,
        );
        self.animated_enumerations
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedRect reflecting the
    /// given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_rect(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedrect::SVGAnimatedRect> {
        if let Some((_, existing)) = self
            .animated_rects
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedrect::SVGAnimatedRect::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_rects
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedPreserveAspectRatio
    /// reflecting the preserveAspectRatio content attribute.
    pub(crate) fn animated_preserve_aspect_ratio(
        &self,
        cx: &mut js::context::JSContext,
    ) -> DomRoot<
        crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio,
    > {
        let attribute = html5ever::local_name!("preserveAspectRatio");
        if let Some((_, existing)) = self
            .animated_preserve_aspect_ratios
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedpreserveaspectratio::SVGAnimatedPreserveAspectRatio::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_preserve_aspect_ratios
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedLengthList reflecting
    /// the given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_length_list(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedlengthlist::SVGAnimatedLengthList> {
        if let Some((_, existing)) = self
            .animated_length_lists
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedlengthlist::SVGAnimatedLengthList::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_length_lists
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedNumberList reflecting
    /// the given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_number_list(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatednumberlist::SVGAnimatedNumberList> {
        if let Some((_, existing)) = self
            .animated_number_lists
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatednumberlist::SVGAnimatedNumberList::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_number_lists
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedAngle reflecting the
    /// given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_angle(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedangle::SVGAnimatedAngle> {
        if let Some((_, existing)) = self
            .animated_angles
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedangle::SVGAnimatedAngle::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_angles
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedTransformList
    /// reflecting the given content attribute, preserving [SameObject]
    /// identity.
    pub(crate) fn animated_transform_list(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
    ) -> DomRoot<crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList> {
        if let Some((_, existing)) = self
            .animated_transform_lists
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == *attribute)
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatedtransformlist::SVGAnimatedTransformList::new_backed(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
        );
        self.animated_transform_lists
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace(attribute.clone()),
                Dom::from_ref(&*animated),
            ));
        animated
    }

    /// Lazily create (or return the cached) SVGAnimatedNumber reflecting the
    /// given content attribute, preserving [SameObject] identity.
    pub(crate) fn animated_number(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: f32,
    ) -> DomRoot<crate::dom::svg::svganimatednumber::SVGAnimatedNumber> {
        self.animated_number_impl(cx, attribute, default_value, None)
    }

    /// Like `animated_number`, but for one component of a number-pair content
    /// attribute (e.g. baseFrequencyX reflecting the first number of
    /// `baseFrequency`).
    pub(crate) fn animated_number_pair(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: f32,
        pair_index: u8,
    ) -> DomRoot<crate::dom::svg::svganimatednumber::SVGAnimatedNumber> {
        self.animated_number_impl(cx, attribute, default_value, Some(pair_index))
    }

    fn animated_number_impl(
        &self,
        cx: &mut js::context::JSContext,
        attribute: &html5ever::LocalName,
        default_value: f32,
        pair_index: Option<u8>,
    ) -> DomRoot<crate::dom::svg::svganimatednumber::SVGAnimatedNumber> {
        if let Some((_, existing)) = self
            .animated_numbers
            .borrow()
            .iter()
            .find(|(name, _)| name.0 == (attribute.clone(), pair_index))
        {
            return DomRoot::from_ref(&**existing);
        }
        let window = self.owner_window();
        let animated = crate::dom::svg::svganimatednumber::SVGAnimatedNumber::new_backed_pair(
            cx,
            window.upcast(),
            self.as_element(),
            attribute.clone(),
            default_value,
            pair_index,
        );
        self.animated_numbers
            .borrow_mut()
            .push((
                crate::dom::bindings::trace::NoTrace((attribute.clone(), pair_index)),
                Dom::from_ref(&*animated),
            ));
        animated
    }
}


impl SVGElement {
    /// Invalidate the nearest SVG root and every enclosing SVG root in the
    /// same DOM tree. An enclosing root serializes its entire subtree, including
    /// nested SVGs, so invalidating only the nearest root can leave its pixels stale.
    pub(crate) fn invalidate_nearest_svg_serialization_cache(&self, no_gc: &js::context::NoGC) {
        let node = self.as_element().upcast::<Node>();
        let svg_ancestors: Vec<DomRoot<SVGSVGElement>> = node
            .inclusive_ancestors_unrooted(no_gc, ShadowIncluding::No)
            .filter_map(|ancestor| ancestor.downcast::<SVGSVGElement>().map(DomRoot::from_ref))
            .collect();
        for svg in svg_ancestors {
            svg.invalidate_cached_serialized_subtree_and_rasterization_result(no_gc);
        }
    }
}

impl VirtualMethods for SVGElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.as_element() as &dyn VirtualMethods)
    }

    fn attribute_mutated(
        &self,
        cx: &mut js::context::JSContext,
        attr: AttrRef<'_>,
        mutation: AttributeMutation,
    ) {
        self.super_type()
            .unwrap()
            .attribute_mutated(cx, attr, mutation);
        let element = self.as_element();
        if let (&local_name!("nonce"), mutation) = (attr.local_name(), mutation) {
            match mutation {
                AttributeMutation::Set(_) => {
                    let nonce = &**attr.value();
                    element.update_nonce_internal_slot(nonce.to_owned(), cx.no_gc());
                },
                AttributeMutation::Removed => {
                    element.update_nonce_internal_slot(String::new(), cx.no_gc());
                },
            }
        }
        self.invalidate_nearest_svg_serialization_cache(cx.no_gc());

        // Eagerly re-synchronize backed list reflection objects for this
        // attribute, so that items held by script update in place per the
        // SVG2 list synchronization rules.
        let mutated = attr.local_name().clone();
        for (_, shell) in self.animated_number_lists.borrow().iter() {
            shell.resync(cx);
        }
        for (_, shell) in self.animated_length_lists.borrow().iter() {
            shell.resync(cx);
        }
        for (_, shell) in self.animated_transform_lists.borrow().iter() {
            shell.resync(cx);
        }
        for (_, list) in self.point_lists.borrow().iter() {
            list.sync(cx);
        }
        let _ = mutated;
    }

    fn children_changed(&self, cx: &mut JSContext, mutation: &ChildrenMutation) {
        if let Some(s) = self.super_type() {
            s.children_changed(cx, mutation);
        }
        self.invalidate_nearest_svg_serialization_cache(cx.no_gc());
    }

    fn attribute_affects_presentational_hints(&self, attr: AttrRef<'_>) -> bool {
        matches!(
            attr.local_name(),
            &local_name!("fill") |
                &local_name!("fill-opacity") |
                &local_name!("fill-rule") |
                &local_name!("clip-rule") |
                &local_name!("stroke") |
                &local_name!("stroke-width") |
                &local_name!("stroke-linecap") |
                &local_name!("stroke-linejoin") |
                &local_name!("stroke-dasharray") |
                &local_name!("stroke-dashoffset") |
                &local_name!("stroke-miterlimit") |
                &local_name!("stroke-opacity") |
                &local_name!("stop-color") |
                &local_name!("stop-opacity") |
                &local_name!("display") |
                &local_name!("visibility") |
                &local_name!("opacity") |
                &local_name!("cx") |
                &local_name!("cy") |
                &local_name!("r") |
                &local_name!("rx") |
                &local_name!("ry") |
                &local_name!("x") |
                &local_name!("y") |
                &local_name!("width") |
                &local_name!("height") |
                &local_name!("d") |
                &local_name!("color") |
                &local_name!("font-family") |
                &local_name!("font-size") |
                &local_name!("font-style") |
                &local_name!("font-weight") |
                &local_name!("font-stretch") |
                &local_name!("text-anchor") |
                &local_name!("letter-spacing") |
                &local_name!("dominant-baseline") |
                &local_name!("alignment-baseline") |
                &local_name!("pointer-events")
        ) || self
            .super_type()
            .unwrap()
            .attribute_affects_presentational_hints(attr)
    }
}

impl SVGElementMethods<crate::DomTypeHolder> for SVGElement {
    /// <https://html.spec.whatwg.org/multipage/#the-style-attribute>
    fn Style(&self, cx: &mut JSContext) -> DomRoot<CSSStyleProperties> {
        self.style_decl.or_init(|| {
            let global = self.owner_window();
            CSSStyleProperties::new(
                cx,
                &global,
                CSSStyleOwner::Element(Dom::from_ref(self.upcast())),
                None,
                CSSModificationAccess::ReadWrite,
            )
        })
    }

    // https://html.spec.whatwg.org/multipage/#globaleventhandlers
    global_event_handlers!();

    /// <https://html.spec.whatwg.org/multipage/#dom-dataset>
    fn Dataset(&self, cx: &mut JSContext) -> DomRoot<DOMStringMap> {
        self.dataset
            .or_init(|| DOMStringMap::new(cx, self.upcast()))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-noncedelement-nonce>
    fn Nonce(&self) -> DOMString {
        self.as_element().nonce_value().into()
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGElement__ownerSVGElement>
    fn GetOwnerSVGElement(&self, no_gc: &NoGC) -> Option<DomRoot<SVGSVGElement>> {
        let mut ancestor = self
            .upcast::<Node>()
            .parent_in_flat_tree(no_gc)
            .into_parent();
        while let Some(node) = ancestor {
            let element = node.downcast::<Element>()?;
            if element.namespace() != &ns!(svg) ||
                element.local_name() == &local_name!("foreignObject")
            {
                return None;
            }
            if let Some(svg) = node.downcast::<SVGSVGElement>() {
                return Some(DomRoot::from_ref(svg));
            }
            ancestor = node.parent_in_flat_tree(no_gc).into_parent();
        }
        None
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-noncedelement-nonce>
    fn SetNonce(&self, cx: &mut JSContext, value: DOMString) {
        self.as_element()
            .update_nonce_internal_slot(String::from(value), cx.no_gc())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-fe-autofocus>
    fn Autofocus(&self) -> bool {
        self.element.has_attribute(&local_name!("autofocus"))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-fe-autofocus>
    fn SetAutofocus(&self, cx: &mut JSContext, autofocus: bool) {
        self.element
            .set_bool_attribute(cx, &local_name!("autofocus"), autofocus);
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-focus>
    fn Focus(&self, cx: &mut js::context::JSContext, options: &FocusOptions) {
        // 1. If the allow focus steps given this's node document return false, then return.
        // TODO: Implement this.

        // 2. Run the focusing steps for this.
        if !self
            .upcast::<Node>()
            .run_the_focusing_steps(cx, None, FocusTrigger::Script)
        {
            // The specification seems to imply we should scroll into view even if this element
            // is not a focusable area. No browser does this, so we return early in that case.
            // See https://github.com/whatwg/html/issues/12231.
            return;
        }

        // > 3. If options["focusVisible"] is true, or does not exist but in an
        // >    implementation-defined  way the user agent determines it would be best to do so,
        // >    then indicate focus. TODO: Implement this.
        // TODO: Implement this.

        // > 4. If options["preventScroll"] is false, then scroll a target into view given this,
        // >    "auto", "center", and "center".
        if !options.preventScroll {
            let scroll_axis = ScrollAxisState {
                position: ScrollLogicalPosition::Center,
                requirement: ScrollRequirement::IfNotVisible,
            };
            self.upcast::<Element>().scroll_into_view_with_options(
                cx,
                ScrollBehavior::Smooth,
                scroll_axis,
                scroll_axis,
                None,
                None,
            );
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-blur>
    fn Blur(&self, cx: &mut js::context::JSContext) {
        // TODO: Run the unfocusing steps. Focus the top-level document, not
        //       the current document.
        if !self.as_element().focus_state() {
            return;
        }
        // <https://html.spec.whatwg.org/multipage/#unfocusing-steps>
        self.owner_document().focus_handler().focus(
            cx,
            &FocusableArea::Viewport,
            FocusTrigger::Script,
        );
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGElement__className>
    fn ClassName(&self, cx: &mut JSContext) -> DomRoot<SVGAnimatedString> {
        self.class_name.or_init(|| {
            SVGAnimatedString::new_backed(
                cx,
                &self.owner_window(),
                self.as_element(),
                local_name!("class"),
            )
        })
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGElement__viewportElement>
    fn GetViewportElement(&self) -> Option<DomRoot<SVGElement>> {
        // Elements establishing a new viewport per SVG2 struct: svg, symbol,
        // image and foreignObject.
        self.upcast::<Node>()
            .ancestors()
            .filter_map(DomRoot::downcast::<Element>)
            .filter(|element| {
                element.namespace() == &ns!(svg)
                    && matches!(
                        element.local_name(),
                        &local_name!("svg") |
                            &local_name!("symbol") |
                            &local_name!("image") |
                            &local_name!("foreignObject")
                    )
            })
            .filter_map(|element| DomRoot::downcast::<SVGElement>(element))
            .next()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-tabindex>
    fn TabIndex(&self) -> i32 {
        self.element.tab_index()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-tabindex>
    fn SetTabIndex(&self, cx: &mut JSContext, tab_index: i32) {
        self.element
            .set_attribute(cx, &local_name!("tabindex"), tab_index.into());
    }
}

impl<'dom> LayoutDom<'dom, SVGElement> {

    /// Whether the geometry attribute holds a negative numeric value, which is
    /// invalid for non-negative geometry properties (r/rx/ry/width/height) and
    /// must be ignored per the SVG geometry spec, falling back to the initial
    /// value. Presentation attributes cannot use calc(), so inspecting the
    /// numeric prefix per the SVG number grammar is sufficient.
    fn attr_is_negative(&self, attribute: &str) -> bool {
        let element = self.upcast::<Element>();
        let Some(value) = element.get_attr_val_for_layout(&ns!(), &LocalName::from(attribute)) else {
            return false;
        };
        let trimmed = value.trim_start();
        if !trimmed.starts_with('-') {
            return false;
        }
        let mut prefix_len = 1;
        for ch in trimmed[1..].chars() {
            if ch.is_ascii_digit() || ch == '.' {
                prefix_len += 1;
            } else {
                break;
            }
        }
        trimmed[..prefix_len].parse::<f64>().is_ok_and(|v| v < 0.0)
    }

    pub(crate) fn synthesize_presentational_hints(
        self,
        document: LayoutDom<'dom, Document>,
        push: &mut impl FnMut(PropertyDeclaration),
    ) {
        let element = self.upcast::<Element>();

        if element.is::<SVGSVGElement>() {
            if let Some(width) = element
                .get_attr_for_layout(&ns!(), &local_name!("width"))
                .and_then(AttrValue::as_length_percentage)
            {
                push(PropertyDeclaration::Width(
                    specified::Size::LengthPercentage(NonNegative(width.clone())),
                ));
            }
            if let Some(height) = element
                .get_attr_for_layout(&ns!(), &local_name!("height"))
                .and_then(AttrValue::as_length_percentage)
            {
                push(PropertyDeclaration::Height(
                    specified::Size::LengthPercentage(NonNegative(height.clone())),
                ));
            }
        }
        let url_data = UrlExtraData(document.url_for_layout().get_arc());
        let parsing_mode =
            ParsingMode::ALLOW_UNITLESS_LENGTH | ParsingMode::ALLOW_ALL_NUMERIC_VALUES;
        let parser_context = ParserContext::new(
            Origin::Author,
            &url_data,
            Some(CssRuleType::Style),
            parsing_mode,
            document.quirks_mode(),
            Default::default(),
            None,
            None,
            Default::default(),
        );

        self.parse_svg_attribute(
            &parser_context,
            "fill",
            longhands::fill::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "fill-opacity",
            longhands::fill_opacity::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "fill-rule",
            longhands::fill_rule::parse_declared,
            push,
        );

        self.parse_svg_attribute(
            &parser_context,
            "stroke",
            longhands::stroke::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-width",
            longhands::stroke_width::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-linecap",
            longhands::stroke_linecap::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-linejoin",
            longhands::stroke_linejoin::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-dasharray",
            longhands::stroke_dasharray::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-dashoffset",
            longhands::stroke_dashoffset::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-miterlimit",
            longhands::stroke_miterlimit::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stroke-opacity",
            longhands::stroke_opacity::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "display",
            longhands::display::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "visibility",
            longhands::visibility::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "pointer-events",
            longhands::pointer_events::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "opacity",
            longhands::opacity::parse_declared,
            push,
        );

        // The isolated SVG rasterizer copies these computed values into the
        // serialized subtree. Resolve their presentation attributes in the
        // cascade, rather than accidentally baking in the initial values.
        self.parse_svg_attribute(
            &parser_context,
            "stop-color",
            longhands::stop_color::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "stop-opacity",
            longhands::stop_opacity::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "clip-rule",
            longhands::clip_rule::parse_declared,
            push,
        );

        // Parse geometry attributes based on element type
        // <circle>: https://svgwg.org/svg2-draft/shapes.html#CircleElement
        if element.downcast::<SVGCircleElement>().is_some() {
            self.parse_svg_attribute(&parser_context, "cx", longhands::cx::parse_declared, push);
            self.parse_svg_attribute(&parser_context, "cy", longhands::cy::parse_declared, push);
            if !self.attr_is_negative("r") {
                self.parse_svg_attribute(&parser_context, "r", longhands::r::parse_declared, push);
            }
        }
        // <ellipse>: https://svgwg.org/svg2-draft/shapes.html#EllipseElement
        if element.downcast::<SVGEllipseElement>().is_some() {
            self.parse_svg_attribute(&parser_context, "cx", longhands::cx::parse_declared, push);
            self.parse_svg_attribute(&parser_context, "cy", longhands::cy::parse_declared, push);
            if !self.attr_is_negative("rx") {
                self.parse_svg_attribute(&parser_context, "rx", longhands::rx::parse_declared, push);
            }
            if !self.attr_is_negative("ry") {
                self.parse_svg_attribute(&parser_context, "ry", longhands::ry::parse_declared, push);
            }
        }
        // <rect>: https://svgwg.org/svg2-draft/shapes.html#RectElement
        if element.downcast::<SVGRectElement>().is_some() {
            self.parse_svg_attribute(&parser_context, "x", longhands::x::parse_declared, push);
            self.parse_svg_attribute(&parser_context, "y", longhands::y::parse_declared, push);
            if !self.attr_is_negative("width") {
                self.parse_svg_attribute(
                    &parser_context,
                    "width",
                    longhands::width::parse_declared,
                    push,
                );
            }
            if !self.attr_is_negative("height") {
                self.parse_svg_attribute(
                    &parser_context,
                    "height",
                    longhands::height::parse_declared,
                    push,
                );
            }
            if !self.attr_is_negative("rx") {
                self.parse_svg_attribute(&parser_context, "rx", longhands::rx::parse_declared, push);
            }
            if !self.attr_is_negative("ry") {
                self.parse_svg_attribute(&parser_context, "ry", longhands::ry::parse_declared, push);
            }
        }
        // <image>: https://svgwg.org/svg2-draft/embedded.html#ImageElement
        if element.downcast::<SVGImageElement>().is_some() {
            self.parse_svg_attribute(&parser_context, "x", longhands::x::parse_declared, push);
            self.parse_svg_attribute(&parser_context, "y", longhands::y::parse_declared, push);
            if !self.attr_is_negative("width") {
                self.parse_svg_attribute(
                    &parser_context,
                    "width",
                    longhands::width::parse_declared,
                    push,
                );
            }
            if !self.attr_is_negative("height") {
                self.parse_svg_attribute(
                    &parser_context,
                    "height",
                    longhands::height::parse_declared,
                    push,
                );
            }
        }
        // Resolve text and color presentation attributes before copying
        // computed styles to the isolated SVG rasterization subtree. Use
        // the ordinary cascade so inheritance and author CSS still apply.
        self.parse_svg_attribute(
            &parser_context,
            "color",
            longhands::color::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "font-family",
            longhands::font_family::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "font-size",
            longhands::font_size::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "font-style",
            longhands::font_style::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "font-weight",
            longhands::font_weight::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "font-stretch",
            longhands::font_width::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "text-anchor",
            longhands::text_anchor::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "letter-spacing",
            longhands::letter_spacing::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "dominant-baseline",
            longhands::dominant_baseline::parse_declared,
            push,
        );
        self.parse_svg_attribute(
            &parser_context,
            "alignment-baseline",
            longhands::alignment_baseline::parse_declared,
            push,
        );

        // <path>: https://svgwg.org/svg2-draft/paths.html#PathElement
        if element.downcast::<SVGPathElement>().is_some() {
            // The d CSS property only accepts `none` or `path(<string>)`,
            // but the SVG presentation attribute uses raw path data (e.g. "M0,0 L1,1").
            // Wrap the raw path data in `path("...")` so the CSS parser can handle it.
            if let Some(value) = element.get_attr_val_for_layout(&ns!(), &local_name!("d")) {
                if value.eq_ignore_ascii_case("none") {
                    let mut parser = cssparser::Parser::new(value);
                    if let Ok(property) =
                        parser.parse_entirely(|i| longhands::d::parse_declared(&parser_context, i))
                    {
                        push(property);
                    }
                } else {
                    let wrapped = format!("path(\"{}\")", value);
                    let mut parser = cssparser::Parser::new(&wrapped);
                    if let Ok(property) = parser.parse_entirely(|parse_input| {
                        longhands::d::parse_declared(&parser_context, parse_input)
                    }) {
                        push(property);
                    }
                }
            }
        }
    }

    fn parse_svg_attribute<F>(
        self,
        parser_context: &ParserContext,
        attr_name: &str,
        parse: F,
        push: &mut impl FnMut(PropertyDeclaration),
    ) where
        F: for<'i> FnOnce(
            &ParserContext,
            &mut cssparser::Parser<'i>,
        ) -> Result<PropertyDeclaration, style_traits::ParseError>,
    {
        let element = self.upcast::<Element>();
        if let Some(value) = element.get_attr_val_for_layout(&ns!(), &LocalName::from(attr_name)) {
            let mut parser = cssparser::Parser::new(value);
            if let Ok(property) =
                parser.parse_entirely(|parse_input| parse(parser_context, parse_input))
            {
                push(property);
            }
        }
    }
}
