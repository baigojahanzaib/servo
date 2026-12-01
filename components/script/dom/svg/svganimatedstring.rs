/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedStringBinding::SVGAnimatedStringMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use script_bindings::reflector::Reflector;

use script_bindings::cell::DomRefCell;

/// Surface-parity SVGAnimatedString — exists as a global interface object so
/// `typeof SVGAnimatedString` resolves and prototype probes work. Google's
/// sign-in scripts reference it (uncaught "SVGAnimatedString is not defined"
/// observed on accounts.google.com). No element vends live instances yet.
#[dom_struct]
pub(crate) struct SVGAnimatedString {
    reflector_: Reflector,
    value: DomRefCell<DOMString>,
}

impl SVGAnimatedString {
    pub(crate) fn new_inherited() -> SVGAnimatedString {
        SVGAnimatedString {
            reflector_: Reflector::new(),
            value: DomRefCell::new(DOMString::new()),
        }
    }
}

impl SVGAnimatedStringMethods<DomTypeHolder> for SVGAnimatedString {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedString__baseVal>
    fn BaseVal(&self) -> DOMString {
        self.value.borrow().clone()
    }

    fn SetBaseVal(&self, value: DOMString) {
        *self.value.borrow_mut() = value;
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedString__animVal>
    fn AnimVal(&self) -> DOMString {
        self.value.borrow().clone()
    }
}
