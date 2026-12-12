/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedIntegerBinding::SVGAnimatedIntegerMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedInteger>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedInteger {
    reflector_: Reflector,
    value: DomRefCell<i32>,
}

impl SVGAnimatedInteger {
    pub(crate) fn new_inherited() -> SVGAnimatedInteger {
        SVGAnimatedInteger {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0),
        }
    }
}

impl SVGAnimatedIntegerMethods<DomTypeHolder> for SVGAnimatedInteger {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedInteger__baseVal>
    fn BaseVal(&self) -> i32 {
        *self.value.borrow()
    }

    fn SetBaseVal(&self, value: i32) {
        *self.value.borrow_mut() = value;
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedInteger__animVal>
    fn AnimVal(&self) -> i32 {
        *self.value.borrow()
    }
}
