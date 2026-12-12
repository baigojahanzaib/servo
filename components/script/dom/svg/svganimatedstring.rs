/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::{LocalName, ns};
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedStringBinding::SVGAnimatedStringMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::element::Element;
use crate::dom::window::Window;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedString>
///
/// When backed by an element attribute (e.g. `className` backing `class`),
/// reads and writes reflect the attribute live per SVG2; standalone instances
/// hold their own value. The animated value equals the base value with no
/// active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedString {
    reflector_: Reflector,
    value: DomRefCell<DOMString>,
    backing_element: Option<Dom<Element>>,
    #[no_trace]
    backing_attribute: Option<LocalName>,
}

impl SVGAnimatedString {
    pub(crate) fn new_inherited() -> SVGAnimatedString {
        SVGAnimatedString {
            reflector_: Reflector::new(),
            value: DomRefCell::new(DOMString::new()),
            backing_element: None,
            backing_attribute: None,
        }
    }

    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &Window,
        element: &Element,
        attribute: LocalName,
    ) -> DomRoot<SVGAnimatedString> {
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedString {
                reflector_: Reflector::new(),
                value: DomRefCell::new(DOMString::new()),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
            }),
            global,
            None,
        )
    }

    fn live_value(&self) -> DOMString {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            element.get_string_attribute(attribute)
        } else {
            self.value.borrow().clone()
        }
    }
}

impl SVGAnimatedStringMethods<DomTypeHolder> for SVGAnimatedString {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedString__baseVal>
    fn BaseVal(&self) -> DOMString {
        self.live_value()
    }

    fn SetBaseVal(&self, cx: &mut JSContext, value: DOMString) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            // The content attribute must be parsed per its own type — e.g.
            // class is a token list — so go through the element's attribute
            // parsing rather than storing a bare string.
            let parsed = element.parse_attribute(&html5ever::ns!(), attribute, value);
            element.set_attribute(cx, attribute, parsed);
        } else {
            *self.value.borrow_mut() = value;
        }
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedString__animVal>
    fn AnimVal(&self) -> DOMString {
        self.live_value()
    }
}
