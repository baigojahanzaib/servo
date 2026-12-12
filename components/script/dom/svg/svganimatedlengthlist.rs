/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedLengthListBinding::SVGAnimatedLengthListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::globalscope::GlobalScope;
use crate::dom::svg::svglengthlist::SVGLengthList;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedLengthList>
#[dom_struct]
pub(crate) struct SVGAnimatedLengthList {
    reflector_: Reflector,
    base_val: Dom<SVGLengthList>,
    anim_val: Dom<SVGLengthList>,
}

impl SVGAnimatedLengthList {
    /// Create an animated list whose values are backed by an element
    /// attribute, per SVG2 reflection.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGAnimatedLengthList> {
        let base_val = SVGLengthList::new_backed(cx, global, element, attribute.clone());
        let anim_val = SVGLengthList::new_backed(cx, global, element, attribute);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedLengthList {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedLengthList> {
        let base_val = SVGLengthList::new_inherited();
        let anim_val = SVGLengthList::new_inherited();
        let base_val: DomRoot<SVGLengthList> = reflect_dom_object_with_proto(cx, Box::new(base_val), global, None);
        let anim_val: DomRoot<SVGLengthList> = reflect_dom_object_with_proto(cx, Box::new(anim_val), global, None);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedLengthList {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }
    /// Force both value lists to re-sync from the backing attribute, used
    /// when the attribute mutates so that held items update in place.
    pub(crate) fn resync(&self, cx: &mut JSContext) {
        self.base_val.sync(cx);
        self.anim_val.sync(cx);
    }

}

impl SVGAnimatedLengthListMethods<DomTypeHolder> for SVGAnimatedLengthList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedLengthList__baseVal>
    fn BaseVal(&self) -> DomRoot<SVGLengthList> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedLengthList__animVal>
    fn AnimVal(&self) -> DomRoot<SVGLengthList> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
