/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::LocalName;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedEnumerationBinding::SVGAnimatedEnumerationMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::element::Element;
use crate::dom::globalscope::GlobalScope;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedEnumeration>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedEnumeration {
    reflector_: Reflector,
    value: DomRefCell<u16>,
    backing_element: Option<Dom<Element>>,
    #[no_trace]
    backing_attribute: Option<LocalName>,
    /// Keyword table: (value, keyword) pairs per the attribute's grammar.
    #[no_trace]
    keywords: &'static [(u16, &'static str)],
    /// The attribute's lacuna value, returned when absent or invalid.
    default_value: u16,
}

impl SVGAnimatedEnumeration {
    pub(crate) fn new_inherited() -> SVGAnimatedEnumeration {
        SVGAnimatedEnumeration {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0),
            backing_element: None,
            backing_attribute: None,
            keywords: &[],
            default_value: 0,
        }
    }

    /// Create an enumeration backed by an element attribute: reads parse the
    /// attribute keyword live, writes serialize the keyword back. Absent or
    /// invalid attributes yield the attribute's lacuna (default) value.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &Element,
        attribute: LocalName,
        keywords: &'static [(u16, &'static str)],
        default_value: u16,
    ) -> DomRoot<SVGAnimatedEnumeration> {
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedEnumeration {
                reflector_: Reflector::new(),
                value: DomRefCell::new(default_value),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
                keywords,
                default_value,
            }),
            global,
            None,
        )
    }

    fn sync_from_attribute(&self) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            let text = text.trim();
            let parsed = self
                .keywords
                .iter()
                .find(|(_, kw)| *kw == text)
                .map(|(value, _)| *value);
            *self.value.borrow_mut() = parsed.unwrap_or(self.default_value);
        }
    }

    fn write_back(&self, cx: &mut JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let value = *self.value.borrow();
            if let Some((_, keyword)) = self.keywords.iter().find(|(v, _)| *v == value) {
                let serialized = DOMString::from(*keyword);
                let parsed = element.parse_attribute(&html5ever::ns!(), attribute, serialized);
                element.set_attribute(cx, attribute, parsed);
            }
        }
    }
}

impl SVGAnimatedEnumerationMethods<DomTypeHolder> for SVGAnimatedEnumeration {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedEnumeration__baseVal>
    fn BaseVal(&self) -> u16 {
        self.sync_from_attribute();
        *self.value.borrow()
    }

    fn SetBaseVal(&self, cx: &mut JSContext, value: u16) {
        *self.value.borrow_mut() = value;
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedEnumeration__animVal>
    fn AnimVal(&self) -> u16 {
        self.sync_from_attribute();
        *self.value.borrow()
    }
}
