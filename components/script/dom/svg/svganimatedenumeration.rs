/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedEnumerationBinding::SVGAnimatedEnumerationMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedEnumeration>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedEnumeration {
    reflector_: Reflector,
    value: DomRefCell<u16>,
}

impl SVGAnimatedEnumeration {
    pub(crate) fn new_inherited() -> SVGAnimatedEnumeration {
        SVGAnimatedEnumeration {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0),
        }
    }
}

impl SVGAnimatedEnumerationMethods<DomTypeHolder> for SVGAnimatedEnumeration {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedEnumeration__baseVal>
    fn BaseVal(&self) -> u16 {
        *self.value.borrow()
    }

    fn SetBaseVal(&self, value: u16) {
        *self.value.borrow_mut() = value;
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedEnumeration__animVal>
    fn AnimVal(&self) -> u16 {
        *self.value.borrow()
    }
}
