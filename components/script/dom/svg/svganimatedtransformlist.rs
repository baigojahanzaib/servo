/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGAnimatedTransformListBinding::SVGAnimatedTransformListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::globalscope::GlobalScope;
use crate::dom::svg::svgtransformlist::SVGTransformList;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedTransformList>
#[dom_struct]
pub(crate) struct SVGAnimatedTransformList {
    reflector_: Reflector,
    base_val: Dom<SVGTransformList>,
    anim_val: Dom<SVGTransformList>,
}

impl SVGAnimatedTransformList {
    /// Create an animated transform list whose values are backed by an
    /// element attribute, per SVG2 reflection of the transform attribute.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGAnimatedTransformList> {
        let base_val = SVGTransformList::new_backed(cx, global, element, attribute.clone());
        let anim_val = SVGTransformList::new_backed(cx, global, element, attribute);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedTransformList {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGAnimatedTransformList> {
        let base_val = SVGTransformList::new_inherited();
        let anim_val = SVGTransformList::new_inherited();
        let base_val: DomRoot<SVGTransformList> = reflect_dom_object_with_proto(cx, Box::new(base_val), global, None);
        let anim_val: DomRoot<SVGTransformList> = reflect_dom_object_with_proto(cx, Box::new(anim_val), global, None);
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedTransformList {
                reflector_: Reflector::new(),
                base_val: Dom::from_ref(&*base_val),
                anim_val: Dom::from_ref(&*anim_val),
            }),
            global,
            None,
        )
    }
    /// Force both value lists to re-sync from the backing attribute.
    pub(crate) fn resync(&self, cx: &mut JSContext) {
        use crate::dom::bindings::reflector::DomGlobal;
        let global = self.base_val.global();
        self.base_val.sync_from_attribute(cx, &global);
        self.anim_val.sync_from_attribute(cx, &global);
    }

}

impl SVGAnimatedTransformListMethods<DomTypeHolder> for SVGAnimatedTransformList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedTransformList__baseVal>
    fn BaseVal(&self) -> DomRoot<SVGTransformList> {
        DomRoot::from_ref(&*self.base_val)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedTransformList__animVal>
    fn AnimVal(&self) -> DomRoot<SVGTransformList> {
        DomRoot::from_ref(&*self.anim_val)
    }
}
