/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedPreserveAspectRatioBinding::SVGAnimatedPreserveAspectRatioMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::globalscope::GlobalScope;
use crate::dom::svg::svgpreserveaspectratio::SVGPreserveAspectRatio;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedPreserveAspectRatio>
///
/// Without SVG animation support `animVal` mirrors `baseVal`; the two are
/// distinct objects per SVG2 but read identically with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedPreserveAspectRatio {
    reflector_: Reflector,
    base_val: Dom<SVGPreserveAspectRatio>,
    anim_val: Dom<SVGPreserveAspectRatio>,
}

impl SVGAnimatedPreserveAspectRatio {
    /// Create an animated preserveAspectRatio backed by an element
    /// attribute, per SVG2 reflection.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        let base_val = SVGPreserveAspectRatio::new_backed(cx, global, element, attribute.clone());
        let anim_val = SVGPreserveAspectRatio::new_backed(cx, global, element, attribute);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedPreserveAspectRatio {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedPreserveAspectRatio> {
        let base_val = SVGPreserveAspectRatio::new(cx, global);
        let anim_val = SVGPreserveAspectRatio::new(cx, global);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedPreserveAspectRatio {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }
}

impl SVGAnimatedPreserveAspectRatioMethods<DomTypeHolder> for SVGAnimatedPreserveAspectRatio {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedPreserveAspectRatio__baseVal>
    fn BaseVal(&self) -> DomRoot<SVGPreserveAspectRatio> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedPreserveAspectRatio__animVal>
    fn AnimVal(&self) -> DomRoot<SVGPreserveAspectRatio> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
