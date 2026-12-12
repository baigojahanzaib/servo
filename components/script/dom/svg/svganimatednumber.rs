/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::LocalName;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::num::Finite;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};
use script_bindings::str::DOMString;

use crate::dom::element::Element;
use crate::dom::globalscope::GlobalScope;

use crate::dom::bindings::codegen::Bindings::SVGAnimatedNumberBinding::SVGAnimatedNumberMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedNumber>
///
/// Without SVG animation support the animated value always equals the base
/// value, per the SVG2 animation-value sandwich with no active animations.
#[dom_struct]
pub(crate) struct SVGAnimatedNumber {
    reflector_: Reflector,
    value: DomRefCell<f32>,
    backing_element: Option<Dom<Element>>,
    #[no_trace]
    backing_attribute: Option<LocalName>,
    default_value: f32,
    /// For number-pair attributes (e.g. baseFrequencyX/baseFrequencyY sharing
    /// the `baseFrequency` content attribute): which component this object
    /// reflects.
    pair_index: Option<u8>,
}

impl SVGAnimatedNumber {
    pub(crate) fn new_inherited() -> SVGAnimatedNumber {
        SVGAnimatedNumber {
            reflector_: Reflector::new(),
            value: DomRefCell::new(0.0),
            backing_element: None,
            backing_attribute: None,
            default_value: 0.0,
            pair_index: None,
        }
    }
}

impl SVGAnimatedNumber {
    /// Create a number backed by an element attribute: reads parse the
    /// attribute as a number live, writes serialize back. Absent or invalid
    /// attributes yield the attribute's lacuna value.
    pub(crate) fn new_backed(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &Element,
        attribute: LocalName,
        default_value: f32,
    ) -> DomRoot<SVGAnimatedNumber> {
        Self::new_backed_pair(cx, global, element, attribute, default_value, None)
    }

    pub(crate) fn new_backed_pair(
        cx: &mut JSContext,
        global: &GlobalScope,
        element: &Element,
        attribute: LocalName,
        default_value: f32,
        pair_index: Option<u8>,
    ) -> DomRoot<SVGAnimatedNumber> {
        reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAnimatedNumber {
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
                let components: Vec<f32> = text
                    .split([',', ' ', '\t', '\n'])
                    .filter(|part| !part.is_empty())
                    .filter_map(|part| part.parse::<f32>().ok())
                    .collect();
                let value = if components.len() == 1 {
                    components[0]
                } else {
                    components.get(index as usize).copied().unwrap_or(self.default_value)
                };
                *self.value.borrow_mut() = value;
                return;
            }
            let parsed = if let Some(percent) = text.strip_suffix('%') {
                percent.trim().parse::<f32>().ok().map(|v| v / 100.0)
            } else {
                text.parse::<f32>().ok()
            };
            *self.value.borrow_mut() = parsed.unwrap_or(self.default_value);
        }
    }

    fn write_back(&self, cx: &mut JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let value = *self.value.borrow();
            let serialized = if let Some(index) = self.pair_index {
                let text = element.get_string_attribute(attribute);
                let text: &str = &text.str();
                let mut components: Vec<f32> = text
                    .trim()
                    .split([',', ' ', '\t', '\n'])
                    .filter(|part| !part.is_empty())
                    .filter_map(|part| part.parse::<f32>().ok())
                    .collect();
                while components.len() < 2 {
                    components.push(if components.len() == 1 { components[0] } else { 0.0 });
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

impl SVGAnimatedNumberMethods<DomTypeHolder> for SVGAnimatedNumber {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedNumber__baseVal>
    fn BaseVal(&self) -> Finite<f32> {
        self.sync_from_attribute();
        Finite::new(*self.value.borrow()).unwrap()
    }

    fn SetBaseVal(&self, cx: &mut JSContext, value: Finite<f32>) {
        *self.value.borrow_mut() = *value;
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAnimatedNumber__animVal>
    fn AnimVal(&self) -> Finite<f32> {
        self.sync_from_attribute();
        Finite::new(*self.value.borrow()).unwrap()
    }
}
