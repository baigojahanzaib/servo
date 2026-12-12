/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::num::Finite;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedNumberBinding::SVGAnimatedNumberMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedNumber>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedNumber {
    reflector_: Reflector,
    value: DomRefCell<f32>,
}

impl SVGAnimatedNumber {
    pub(crate) fn new_inherited() -> SVGAnimatedNumber {
        SVGAnimatedNumber {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0.0),
        }
    }
}

impl SVGAnimatedNumberMethods<DomTypeHolder> for SVGAnimatedNumber {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedNumber__baseVal>
    fn BaseVal(&self) -> Finite<f32> {
        Finite::new(*self.value.borrow()).unwrap()
    }

    fn SetBaseVal(&self, value: Finite<f32>) {
        *self.value.borrow_mut() = *value;
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedNumber__animVal>
    fn AnimVal(&self) -> Finite<f32> {
        Finite::new(*self.value.borrow()).unwrap()
    }
}
