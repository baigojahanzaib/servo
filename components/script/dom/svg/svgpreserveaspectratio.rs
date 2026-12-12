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
    backing_element: Option<script_bindings::root::Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
}

impl SVGPreserveAspectRatio {
    pub(crate) fn new_inherited() -> SVGPreserveAspectRatio {
        SVGPreserveAspectRatio {
            reflector_: Reflector::new(),
            align: DomRefCell::new(6), // SVG_PRESERVEASPECTRATIO_XMIDYMID, the spec default
            meet_or_slice: DomRefCell::new(1), // SVG_MEETORSLICE_MEET
            backing_element: None,
            backing_attribute: None,
        }
    }

    /// Create a preserveAspectRatio value backed by an element attribute:
    /// reads parse the attribute per the preserveAspectRatio grammar on
    /// every access, writes serialize back through attribute parsing.
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> script_bindings::root::DomRoot<SVGPreserveAspectRatio> {
        let par = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGPreserveAspectRatio {
                reflector_: Reflector::new(),
                align: DomRefCell::new(6),
                meet_or_slice: DomRefCell::new(1),
                backing_element: Some(script_bindings::root::Dom::from_ref(element)),
                backing_attribute: Some(attribute),
            }),
            global,
            None,
        );
        par.sync_from_attribute();
        par
    }

    fn sync_from_attribute(&self) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            let mut tokens = text.split_whitespace();
            let align_token = tokens.next().unwrap_or("");
            let align = match align_token {
                "none" => 1,
                "xMinYMin" => 2,
                "xMidYMin" => 3,
                "xMaxYMin" => 4,
                "xMinYMid" => 5,
                "xMidYMid" => 6,
                "xMaxYMid" => 7,
                "xMinYMax" => 8,
                "xMidYMax" => 9,
                "xMaxYMax" => 10,
                _ => 0,
            };
            let meet = match tokens.next() {
                Some("slice") => 2,
                Some("meet") => 1,
                _ if align == 1 => 0, // 'none' carries no meet-or-slice
                _ => 1,               // meet is the lacuna value
            };
            if align == 0 && !align_token.is_empty() {
                // Invalid alignment: the whole value is the unknown lacuna.
                *self.align.borrow_mut() = 0;
                *self.meet_or_slice.borrow_mut() = 0;
                return;
            }
            *self.align.borrow_mut() = if align_token.is_empty() { 6 } else { align };
            *self.meet_or_slice.borrow_mut() = meet;
        }
    }

    fn write_back(&self, cx: &mut js::context::JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let align = *self.align.borrow();
            let align_token = match align {
                1 => "none",
                2 => "xMinYMin",
                3 => "xMidYMin",
                4 => "xMaxYMin",
                5 => "xMinYMid",
                6 => "xMidYMid",
                7 => "xMaxYMid",
                8 => "xMinYMax",
                9 => "xMidYMax",
                10 => "xMaxYMax",
                _ => return,
            };
            let meet_token = match *self.meet_or_slice.borrow() {
                2 => " slice",
                1 if align != 1 => " meet",
                _ => "",
            };
            let serialized = script_bindings::str::DOMString::from(format!("{}{}", align_token, meet_token));
            let parsed = element.parse_attribute(&html5ever::ns!(), attribute, serialized);
            element.set_attribute(cx, attribute, parsed);
            self.sync_from_attribute();
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &crate::dom::globalscope::GlobalScope) -> script_bindings::root::DomRoot<SVGPreserveAspectRatio> {
        script_bindings::reflector::reflect_dom_object_with_proto(cx, Box::new(SVGPreserveAspectRatio::new_inherited()), global, None)
    }
}

impl SVGPreserveAspectRatioMethods<DomTypeHolder> for SVGPreserveAspectRatio {
    fn Align(&self) -> u16 {
        self.sync_from_attribute();
        *self.align.borrow()
    }

    fn SetAlign(&self, cx: &mut js::context::JSContext, value: u16) {
        *self.align.borrow_mut() = value;
        self.write_back(cx);
    }

    fn MeetOrSlice(&self) -> u16 {
        self.sync_from_attribute();
        *self.meet_or_slice.borrow()
    }

    fn SetMeetOrSlice(&self, cx: &mut js::context::JSContext, value: u16) {
        *self.meet_or_slice.borrow_mut() = value;
        self.write_back(cx);
    }
}
