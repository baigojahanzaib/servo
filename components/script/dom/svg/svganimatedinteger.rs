/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use dom_struct::dom_struct;
use html5ever::LocalName;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;
use script_bindings::root::{Dom, DomRoot};
use script_bindings::str::DOMString;

use crate::dom::element::Element;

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
    backing_element: Option<Dom<Element>>,
    #[no_trace]
    backing_attribute: Option<LocalName>,
    default_value: i32,
    /// For integer-pair attributes (orderX/orderY sharing `order`): which
    /// component this object reflects.
    pair_index: Option<u8>,
}

/// Strict SVG `<integer>` grammar: sign and digits only.
fn parse_svg_integer(text: &str) -> Option<i32> {
    let bytes = text.as_bytes();
    let mut i = 0;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let digit_start = i;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
    }
    if i == digit_start || i != bytes.len() {
        return None;
    }
    text.parse::<i32>().ok()
}

fn parse_integer_pair(text: &str) -> Option<Vec<i32>> {
    let text = text.trim();
    if text.is_empty() {
        return None;
    }
    let mut components = Vec::new();
    for part in text.split([',', ' ', '\t', '\n', '\r']) {
        if part.is_empty() {
            continue;
        }
        components.push(parse_svg_integer(part)?);
    }
    if components.is_empty() || components.len() > 2 {
        return None;
    }
    Some(components)
}

impl SVGAnimatedInteger {
    pub(crate) fn new_inherited() -> SVGAnimatedInteger {
        SVGAnimatedInteger {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0),
            backing_element: None,
            backing_attribute: None,
            default_value: 0,
            pair_index: None,
        }
    }

    pub(crate) fn new_backed_pair(
        cx: &mut JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &Element,
        attribute: LocalName,
        default_value: i32,
        pair_index: Option<u8>,
    ) -> DomRoot<SVGAnimatedInteger> {
        script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedInteger {
                reflector_: Reflector::new(),
                value: DomRefCell::new(default_value),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
                default_value,
                pair_index,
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
            if let Some(index) = self.pair_index {
                let value = parse_integer_pair(text)
                    .map(|components| {
                        if components.len() == 1 {
                            components[0]
                        } else {
                            components[index as usize]
                        }
                    })
                    .unwrap_or(self.default_value);
                *self.value.borrow_mut() = value;
                return;
            }
            *self.value.borrow_mut() = parse_svg_integer(text).unwrap_or(self.default_value);
        }
    }

    fn write_back(&self, cx: &mut JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let value = *self.value.borrow();
            let serialized = if let Some(index) = self.pair_index {
                let text = element.get_string_attribute(attribute);
                let text: &str = &text.str();
                let mut components: Vec<i32> = text
                    .trim()
                    .split([',', ' ', '\t', '\n', '\r'])
                    .filter(|part| !part.is_empty())
                    .filter_map(|part| parse_svg_integer(part))
                    .collect();
                while components.len() < 2 {
                    components.push(if components.len() == 1 { components[0] } else { 0 });
                }
                components[index as usize] = value;
                DOMString::from(format!("{} {}", components[0], components[1]))
            } else {
                DOMString::from(format!("{}", value))
            };
            let parsed = element.parse_attribute(&html5ever::ns!(), attribute, serialized);
            element.set_attribute(cx, attribute, parsed);
        }
    }
}

impl SVGAnimatedIntegerMethods<DomTypeHolder> for SVGAnimatedInteger {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedInteger__baseVal>
    fn BaseVal(&self) -> i32 {
        self.sync_from_attribute();
        *self.value.borrow()
    }

    fn SetBaseVal(&self, cx: &mut JSContext, value: i32) {
        *self.value.borrow_mut() = value;
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedInteger__animVal>
    fn AnimVal(&self) -> i32 {
        self.sync_from_attribute();
        *self.value.borrow()
    }
}
