/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedBooleanBinding::SVGAnimatedBooleanMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedBoolean>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedBoolean {
    reflector_: Reflector,
    value: DomRefCell<bool>,
}

impl SVGAnimatedBoolean {
    pub(crate) fn new_inherited() -> SVGAnimatedBoolean {
        SVGAnimatedBoolean {
            reflector_: Reflector::new(),
            value: DomRefCell::new(false),
        }
    }
}

impl SVGAnimatedBooleanMethods<DomTypeHolder> for SVGAnimatedBoolean {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedBoolean__baseVal>
    fn BaseVal(&self) -> bool {
        *self.value.borrow()
    }

    fn SetBaseVal(&self, value: bool) {
        *self.value.borrow_mut() = value;
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedBoolean__animVal>
    fn AnimVal(&self) -> bool {
        *self.value.borrow()
    }
}
