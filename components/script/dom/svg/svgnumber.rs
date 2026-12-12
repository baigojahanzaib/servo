/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::num::Finite;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGNumberBinding::SVGNumberMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGNumber>
#[dom_struct]
pub(crate) struct SVGNumber {
    reflector_: Reflector,
    value: DomRefCell<f32>,
}

impl SVGNumber {
    pub(crate) fn new_inherited() -> SVGNumber {
        SVGNumber {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0.0),
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &crate::dom::globalscope::GlobalScope) -> script_bindings::root::DomRoot<SVGNumber> {
        script_bindings::reflector::reflect_dom_object_with_proto(cx, Box::new(SVGNumber::new_inherited()), global, None)
    }

}

impl SVGNumberMethods<DomTypeHolder> for SVGNumber {
    fn Value(&self) -> Finite<f32> {
        Finite::new(*self.value.borrow()).unwrap()
    }

    fn SetValue(&self, value: Finite<f32>) {
        *self.value.borrow_mut() = *value;
    }
}
