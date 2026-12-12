/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedAngleBinding::SVGAnimatedAngleMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::globalscope::GlobalScope;
use crate::dom::svg::svgangle::SVGAngle;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedAngle>
///
/// Without SVG animation support `animVal` mirrors `baseVal`; the two are
/// distinct objects per SVG2 but read identically with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedAngle {
    reflector_: Reflector,
    base_val: Dom<SVGAngle>,
    anim_val: Dom<SVGAngle>,
}

impl SVGAnimatedAngle {
    /// Create an animated angle whose values are backed by an element
    /// attribute, per SVG2 reflection.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGAnimatedAngle> {
        let base_val = SVGAngle::new_backed(cx, global, element, attribute.clone());
        let anim_val = SVGAngle::new_backed(cx, global, element, attribute);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedAngle {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedAngle> {
        let base_val = SVGAngle::new(cx, global);
        let anim_val = SVGAngle::new(cx, global);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedAngle {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }
}

impl SVGAnimatedAngleMethods<DomTypeHolder> for SVGAnimatedAngle {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedAngle__baseVal>
    fn BaseVal(&self) -> DomRoot<SVGAngle> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedAngle__animVal>
    fn AnimVal(&self) -> DomRoot<SVGAngle> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
