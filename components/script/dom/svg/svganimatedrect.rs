/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedRectBinding::SVGAnimatedRectMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::codegen::Bindings::DOMRectBinding::DOMRectMethods;
use crate::dom::geometry::domrect::DOMRect;
use crate::dom::globalscope::GlobalScope;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedRect>
///
/// The legacy SVGRect type is a window alias of DOMRect per the current SVG2
/// draft, so the backing objects are DOMRects.
#[dom_struct]
pub(crate) struct SVGAnimatedRect {
    reflector_: Reflector,
    base_val: Dom<DOMRect>,
    anim_val: Dom<DOMRect>,
    backing_element: Option<Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
}

impl SVGAnimatedRect {
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedRect> {
        let base_val = DOMRect::new(cx, global, 0.0, 0.0, 0.0, 0.0);
        let anim_val = DOMRect::new(cx, global, 0.0, 0.0, 0.0, 0.0);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedRect {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
                backing_element: None,
                backing_attribute: None,
            }),
            global,
            None,
        )
    }
}

impl SVGAnimatedRect {
    /// Create an animated rect backed by an element attribute (viewBox):
    /// reads parse the attribute into the rect objects on every access, so
    /// external attribute mutations reflect while object identity holds.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGAnimatedRect> {
        let base_val = DOMRect::new(cx, global, 0.0, 0.0, 0.0, 0.0);
        let anim_val = DOMRect::new(cx, global, 0.0, 0.0, 0.0, 0.0);
        let rect = reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedRect {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
            }),
            global,
            None,
        );
        rect.sync_from_attribute();
        rect
    }

    /// Parse the viewBox grammar — four whitespace/comma-separated numbers —
    /// into both rect objects. Invalid or absent attributes yield the zero
    /// rect, the lacuna value.
    fn sync_from_attribute(&self) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            let numbers: Vec<f64> = text
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .filter_map(|s| s.parse::<f64>().ok())
                .collect();
            let (x, y, w, h) = if numbers.len() == 4 {
                (numbers[0], numbers[1], numbers[2], numbers[3])
            } else {
                (0.0, 0.0, 0.0, 0.0)
            };
            for rect in [&*self.base_val, &*self.anim_val] {
                rect.SetX(x);
                rect.SetY(y);
                rect.SetWidth(w);
                rect.SetHeight(h);
            }
        }
    }
}

impl SVGAnimatedRectMethods<DomTypeHolder> for SVGAnimatedRect {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedRect__baseVal>
    fn BaseVal(&self) -> DomRoot<DOMRect> {
        self.sync_from_attribute();
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedRect__animVal>
    fn AnimVal(&self) -> DomRoot<DOMRect> {
        self.sync_from_attribute();
        DomRoot::from_ref(&*self.anim_val)
    }
}
