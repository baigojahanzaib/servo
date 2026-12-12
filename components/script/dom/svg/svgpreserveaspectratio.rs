/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;

use crate::dom::bindings::codegen::Bindings::SVGPreserveAspectRatioBinding::SVGPreserveAspectRatioMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGPreserveAspectRatio>
#[dom_struct]
pub(crate) struct SVGPreserveAspectRatio {
    reflector_: Reflector,
    align: DomRefCell<u16>,
    meet_or_slice: DomRefCell<u16>,
}

impl SVGPreserveAspectRatio {
    pub(crate) fn new_inherited() -> SVGPreserveAspectRatio {
        SVGPreserveAspectRatio {
            reflector_: Reflector::new(),
            align: DomRefCell::new(6), // SVG_PRESERVEASPECTRATIO_XMIDYMID, the spec default
            meet_or_slice: DomRefCell::new(1), // SVG_MEETORSLICE_MEET
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &crate::dom::globalscope::GlobalScope) -> script_bindings::root::DomRoot<SVGPreserveAspectRatio> {
        script_bindings::reflector::reflect_dom_object_with_proto(cx, Box::new(SVGPreserveAspectRatio::new_inherited()), global, None)
    }
}

impl SVGPreserveAspectRatioMethods<DomTypeHolder> for SVGPreserveAspectRatio {
    fn Align(&self) -> u16 {
        *self.align.borrow()
    }

    fn SetAlign(&self, value: u16) {
        *self.align.borrow_mut() = value;
    }

    fn MeetOrSlice(&self) -> u16 {
        *self.meet_or_slice.borrow()
    }

    fn SetMeetOrSlice(&self, value: u16) {
        *self.meet_or_slice.borrow_mut() = value;
    }
}
