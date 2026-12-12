/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::num::Finite;
use script_bindings::reflector::Reflector;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::SVGAngleBinding::SVGAngleMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};

const SVG_ANGLETYPE_UNKNOWN: u16 = 0;
const SVG_ANGLETYPE_UNSPECIFIED: u16 = 1;
const SVG_ANGLETYPE_DEG: u16 = 2;
const SVG_ANGLETYPE_RAD: u16 = 3;
const SVG_ANGLETYPE_GRAD: u16 = 4;

/// Conversion factor from the unit to degrees. Unspecified angles are in
/// degrees per SVG2.
fn unit_factor_to_deg(unit_type: u16) -> Option<f32> {
    match unit_type {
        SVG_ANGLETYPE_UNSPECIFIED | SVG_ANGLETYPE_DEG => Some(1.0),
        SVG_ANGLETYPE_RAD => Some(180.0 / std::f32::consts::PI),
        SVG_ANGLETYPE_GRAD => Some(0.9),
        _ => None,
    }
}

fn unit_suffix(unit_type: u16) -> &'static str {
    match unit_type {
        SVG_ANGLETYPE_DEG => "deg",
        SVG_ANGLETYPE_RAD => "rad",
        SVG_ANGLETYPE_GRAD => "grad",
        _ => "",
    }
}

fn unit_type_from_suffix(suffix: &str) -> u16 {
    match suffix {
        "deg" => SVG_ANGLETYPE_DEG,
        "rad" => SVG_ANGLETYPE_RAD,
        "grad" => SVG_ANGLETYPE_GRAD,
        "" => SVG_ANGLETYPE_UNSPECIFIED,
        _ => SVG_ANGLETYPE_UNKNOWN,
    }
}

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGAngle>
#[dom_struct]
pub(crate) struct SVGAngle {
    reflector_: Reflector,
    value_in_specified_units: DomRefCell<f32>,
    unit_type: DomRefCell<u16>,
    backing_element: Option<script_bindings::root::Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
}

impl SVGAngle {
    pub(crate) fn new_inherited() -> SVGAngle {
        SVGAngle {
            reflector_: Reflector::new(),
            value_in_specified_units: DomRefCell::new(0.0),
            unit_type: DomRefCell::new(SVG_ANGLETYPE_UNKNOWN),
            backing_element: None,
            backing_attribute: None,
        }
    }

    /// Create an angle backed by an element attribute: reads parse the
    /// attribute per the SVG angle grammar on every access, writes
    /// re-serialize through the element's own attribute parsing.
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> script_bindings::root::DomRoot<SVGAngle> {
        let angle = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGAngle {
                reflector_: Reflector::new(),
                value_in_specified_units: DomRefCell::new(0.0),
                unit_type: DomRefCell::new(SVG_ANGLETYPE_UNKNOWN),
                backing_element: Some(script_bindings::root::Dom::from_ref(element)),
                backing_attribute: Some(attribute),
            }),
            global,
            None,
        );
        angle.sync_from_attribute();
        angle
    }

    pub(crate) fn sync_from_attribute(&self) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            let text = text.trim();
            let split = text
                .find(|c: char| c.is_ascii_alphabetic())
                .unwrap_or(text.len());
            let (number, suffix) = text.split_at(split);
            if let Ok(parsed) = number.trim().parse::<f32>() {
                *self.value_in_specified_units.borrow_mut() = parsed;
                *self.unit_type.borrow_mut() = unit_type_from_suffix(suffix.trim());
            } else {
                // Non-numeric values (auto, auto-start-reverse) yield the
                // zero unspecified angle per the orientAngle value rules.
                *self.value_in_specified_units.borrow_mut() = 0.0;
                *self.unit_type.borrow_mut() = SVG_ANGLETYPE_UNSPECIFIED;
            }
        }
    }

    fn write_back(&self, cx: &mut js::context::JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let value = *self.value_in_specified_units.borrow();
            let suffix = unit_suffix(*self.unit_type.borrow());
            let serialized = DOMString::from(format!("{}{}", value, suffix));
            let parsed = element.parse_attribute(&html5ever::ns!(), attribute, serialized);
            element.set_attribute(cx, attribute, parsed);
            self.sync_from_attribute();
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &crate::dom::globalscope::GlobalScope) -> script_bindings::root::DomRoot<SVGAngle> {
        script_bindings::reflector::reflect_dom_object_with_proto(cx, Box::new(SVGAngle::new_inherited()), global, None)
    }

}

impl SVGAngleMethods<DomTypeHolder> for SVGAngle {
    fn UnitType(&self) -> u16 {
        self.sync_from_attribute();
        *self.unit_type.borrow()
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGAngle__value>
    /// The angle value in degrees.
    fn GetValue(&self) -> Fallible<Finite<f32>> {
        self.sync_from_attribute();
        let unit_type = *self.unit_type.borrow();
        let value = *self.value_in_specified_units.borrow();
        match unit_factor_to_deg(unit_type) {
            Some(factor) => Ok(Finite::new(value * factor).unwrap()),
            None => Ok(Finite::new(value).unwrap()),
        }
    }

    fn SetValue(&self, cx: &mut js::context::JSContext, value: Finite<f32>) -> Fallible<()> {
        let value = *value;
        let unit_type = *self.unit_type.borrow();
        match unit_factor_to_deg(unit_type) {
            Some(factor) => {
                *self.value_in_specified_units.borrow_mut() = value / factor;
            },
            None => {
                *self.value_in_specified_units.borrow_mut() = value;
            },
        }
        self.write_back(cx);
        Ok(())
    }

    fn ValueInSpecifiedUnits(&self) -> Finite<f32> {
        self.sync_from_attribute();
        return Finite::new(*self.value_in_specified_units.borrow()).unwrap();
    }


    fn SetValueInSpecifiedUnits(&self, cx: &mut js::context::JSContext, value: Finite<f32>) {
        *self.value_in_specified_units.borrow_mut() = *value;
        self.write_back(cx);
    }

    fn GetValueAsString(&self) -> Fallible<DOMString> {
        self.sync_from_attribute();
        let value = *self.value_in_specified_units.borrow();
        let suffix = unit_suffix(*self.unit_type.borrow());
        Ok(DOMString::from(format!("{}{}", value, suffix)))
    }

    fn SetValueAsString(&self, cx: &mut js::context::JSContext, value: DOMString) -> Fallible<()> {
        let text: String = value.into();
        let text = text.trim();
        let split = text
            .find(|c: char| c.is_ascii_alphabetic())
            .unwrap_or(text.len());
        let (number, suffix) = text.split_at(split);
        let parsed: f32 = number.trim().parse().map_err(|_| Error::Syntax(None))?;
        let unit_type = unit_type_from_suffix(suffix.trim());
        if unit_type == SVG_ANGLETYPE_UNKNOWN && !suffix.is_empty() {
            return Err(Error::NotSupported(None));
        }
        *self.value_in_specified_units.borrow_mut() = parsed;
        *self.unit_type.borrow_mut() = unit_type;
        self.write_back(cx);
        Ok(())
    }

    fn NewValueSpecifiedUnits(&self, cx: &mut js::context::JSContext, unit_type: u16, value_in_specified_units: Finite<f32>) -> Fallible<()> {
        let value_in_specified_units = *value_in_specified_units;
        if unit_type > SVG_ANGLETYPE_GRAD {
            return Err(Error::NotSupported(None));
        }
        *self.unit_type.borrow_mut() = unit_type;
        *self.value_in_specified_units.borrow_mut() = value_in_specified_units;
        self.write_back(cx);
        Ok(())
    }

    fn ConvertToSpecifiedUnits(&self, cx: &mut js::context::JSContext, unit_type: u16) -> Fallible<()> {
        if unit_type > SVG_ANGLETYPE_GRAD {
            return Err(Error::NotSupported(None));
        }
        let old_type = *self.unit_type.borrow();
        let value = *self.value_in_specified_units.borrow();
        match (unit_factor_to_deg(old_type), unit_factor_to_deg(unit_type)) {
            (Some(from), Some(into)) => {
                let degrees = value * from;
                *self.value_in_specified_units.borrow_mut() = degrees / into;
                *self.unit_type.borrow_mut() = unit_type;
                Ok(())
            },
            _ => Err(Error::NotSupported(None)),
        }
    }
}
