/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedRectBinding::SVGAnimatedRectMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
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
            }),
            global,
            None,
        )
    }
}

impl SVGAnimatedRectMethods<DomTypeHolder> for SVGAnimatedRect {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedRect__baseVal>
    fn BaseVal(&self) -> DomRoot<DOMRect> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedRect__animVal>
    fn AnimVal(&self) -> DomRoot<DOMRect> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
