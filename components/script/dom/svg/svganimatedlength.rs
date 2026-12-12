/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedLengthBinding::SVGAnimatedLengthMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::globalscope::GlobalScope;
use crate::dom::svg::svglength::SVGLength;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedLength>
///
/// Without SVG animation support `animVal` mirrors `baseVal`; the two are
/// distinct objects per SVG2 but read identically with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedLength {
    reflector_: Reflector,
    base_val: Dom<SVGLength>,
    anim_val: Dom<SVGLength>,
}

impl SVGAnimatedLength {
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedLength> {
        let base_val = SVGLength::new(cx, global);
        let anim_val = SVGLength::new(cx, global);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedLength {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }
}

impl SVGAnimatedLengthMethods<DomTypeHolder> for SVGAnimatedLength {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedLength__baseVal>
    fn BaseVal(&self) -> DomRoot<SVGLength> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedLength__animVal>
    fn AnimVal(&self) -> DomRoot<SVGLength> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
