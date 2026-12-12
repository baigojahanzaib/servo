/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::num::Finite;
use script_bindings::reflector::Reflector;
use html5ever::{LocalName, local_name};
use script_bindings::root::Dom;
use script_bindings::str::DOMString;

use crate::dom::element::Element;
use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
use crate::dom::node::NodeTraits;

use crate::dom::bindings::codegen::Bindings::SVGLengthBinding::SVGLengthMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};

// Unit type constants per <https://svgwg.org/svg2-draft/types.html#InterfaceSVGLength>.
pub(crate) const SVG_LENGTHTYPE_UNKNOWN: u16 = 0;
pub(crate) const SVG_LENGTHTYPE_NUMBER: u16 = 1;
pub(crate) const SVG_LENGTHTYPE_PERCENTAGE: u16 = 2;
const SVG_LENGTHTYPE_EMS: u16 = 3;
const SVG_LENGTHTYPE_EXS: u16 = 4;
const SVG_LENGTHTYPE_PX: u16 = 5;
const SVG_LENGTHTYPE_CM: u16 = 6;
const SVG_LENGTHTYPE_MM: u16 = 7;
const SVG_LENGTHTYPE_IN: u16 = 8;
const SVG_LENGTHTYPE_PT: u16 = 9;
const SVG_LENGTHTYPE_PC: u16 = 10;

/// Conversion factor from the absolute unit to CSS user units (px), per
/// css-values-4 absolute length units. Returns `None` for units without an
/// absolute conversion (number, percentage, font-relative units).
fn absolute_unit_factor(unit_type: u16) -> Option<f32> {
    match unit_type {
        SVG_LENGTHTYPE_NUMBER | SVG_LENGTHTYPE_PX => Some(1.0),
        SVG_LENGTHTYPE_IN => Some(96.0),
        SVG_LENGTHTYPE_CM => Some(96.0 / 2.54),
        SVG_LENGTHTYPE_MM => Some(96.0 / 25.4),
        SVG_LENGTHTYPE_PT => Some(96.0 / 72.0),
        SVG_LENGTHTYPE_PC => Some(16.0),
        _ => None,
    }
}

fn unit_suffix(unit_type: u16) -> &'static str {
    match unit_type {
        SVG_LENGTHTYPE_PERCENTAGE => "%",
        SVG_LENGTHTYPE_EMS => "em",
        SVG_LENGTHTYPE_EXS => "ex",
        SVG_LENGTHTYPE_PX => "px",
        SVG_LENGTHTYPE_CM => "cm",
        SVG_LENGTHTYPE_MM => "mm",
        SVG_LENGTHTYPE_IN => "in",
        SVG_LENGTHTYPE_PT => "pt",
        SVG_LENGTHTYPE_PC => "pc",
        _ => "",
    }
}

fn unit_type_from_suffix(suffix: &str) -> u16 {
    match suffix {
        "%" => SVG_LENGTHTYPE_PERCENTAGE,
        "em" => SVG_LENGTHTYPE_EMS,
        "ex" => SVG_LENGTHTYPE_EXS,
        "px" => SVG_LENGTHTYPE_PX,
        "cm" => SVG_LENGTHTYPE_CM,
        "mm" => SVG_LENGTHTYPE_MM,
        "in" => SVG_LENGTHTYPE_IN,
        "pt" => SVG_LENGTHTYPE_PT,
        "pc" => SVG_LENGTHTYPE_PC,
        "" => SVG_LENGTHTYPE_NUMBER,
        _ => SVG_LENGTHTYPE_UNKNOWN,
    }
}

/// The user-unit factor of a CSS viewport unit (`vw`/`vh`/`vmin`/`vmax`)
/// against the window of the backing element, if any. Per SVG2 these units
/// are valid in SVG length attributes but report `SVG_LENGTHTYPE_UNKNOWN` as
/// their unit type, since the SVG unit-type enumeration predates them.
fn viewport_unit_factor(suffix: &str, element: &Element) -> Option<f32> {
    if !matches!(suffix, "vw" | "vh" | "vmin" | "vmax") {
        return None;
    }
    let window = element.owner_window();
    let width = window.InnerWidth() as f32;
    let height = window.InnerHeight() as f32;
    match suffix {
        "vw" => Some(width / 100.0),
        "vh" => Some(height / 100.0),
        "vmin" => Some(width.min(height) / 100.0),
        "vmax" => Some(width.max(height) / 100.0),
        _ => None,
    }
}

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGLength>
///
/// Stores the value in the specified unit alongside the unit type, converting
/// on read per the absolute-unit factors. Font-relative (em/ex), percentage
/// and unknown units have no absolute conversion context here, so cross-unit
/// conversion involving them raises — conversion requires a viewport/font
/// context this standalone value does not carry.
#[dom_struct]
pub(crate) struct SVGLength {
    reflector_: Reflector,
    value_in_specified_units: DomRefCell<f32>,
    unit_type: DomRefCell<u16>,
    backing_element: Option<Dom<Element>>,
    #[no_trace]
    backing_attribute: Option<LocalName>,
    /// The lacuna value used when the backing attribute is absent or invalid,
    /// in specified units with its unit type.
    default_specified_units: DomRefCell<f32>,
    default_unit_type: DomRefCell<u16>,
    /// The raw unit suffix as written when it does not map to a known SVG unit
    /// type (e.g. the CSS viewport units `vw`/`vh`/`vmin`/`vmax`, which per
    /// SVG2 report `SVG_LENGTHTYPE_UNKNOWN` but still resolve against the
    /// viewport). Preserved so write-back round-trips the original unit.
    raw_suffix: DomRefCell<Option<String>>,
}

impl SVGLength {
    pub(crate) fn new_inherited() -> SVGLength {
        SVGLength {
            reflector_: Reflector::new(),
            value_in_specified_units: DomRefCell::new(0.0),
            unit_type: DomRefCell::new(SVG_LENGTHTYPE_UNKNOWN),
            backing_element: None,
            backing_attribute: None,
            default_specified_units: DomRefCell::new(0.0),
            default_unit_type: DomRefCell::new(SVG_LENGTHTYPE_UNKNOWN),
            raw_suffix: DomRefCell::new(None),
        }
    }

    pub(crate) fn new(cx: &mut js::context::JSContext, global: &crate::dom::globalscope::GlobalScope) -> script_bindings::root::DomRoot<SVGLength> {
        script_bindings::reflector::reflect_dom_object_with_proto(cx, Box::new(SVGLength::new_inherited()), global, None)
    }

}

impl SVGLength {
    /// Create a length backed by an element attribute: reads parse the
    /// attribute live per the SVG length grammar, writes update the attribute.
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        window: &crate::dom::globalscope::GlobalScope,
        element: &Element,
        attribute: LocalName,
    ) -> script_bindings::root::DomRoot<SVGLength> {
        let length = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGLength {
                reflector_: Reflector::new(),
                value_in_specified_units: DomRefCell::new(0.0),
                unit_type: DomRefCell::new(SVG_LENGTHTYPE_UNKNOWN),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
                default_specified_units: DomRefCell::new(0.0),
                default_unit_type: DomRefCell::new(SVG_LENGTHTYPE_UNKNOWN),
                raw_suffix: DomRefCell::new(None),
            }),
            window,
            None,
        );
        length.sync_from_attribute();
        length
    }

    /// Set the lacuna value used when the backing attribute is absent or
    /// invalid, then re-sync. Must be called right after construction.
    pub(crate) fn set_lacuna(&self, specified_units: f32, unit_type: u16) {
        *self.default_specified_units.borrow_mut() = specified_units;
        *self.default_unit_type.borrow_mut() = unit_type;
        self.sync_from_attribute();
    }

    /// Parse the backing attribute into the stored value, per the SVG length
    /// grammar. Invalid or absent attributes yield the zero unspecified value.
    pub(crate) fn sync_from_attribute(&self) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            let text = text.trim();
            let split = text
                .find(|c: char| c.is_ascii_alphabetic() || c == '%')
                .unwrap_or(text.len());
            let (number, suffix) = text.split_at(split);
            let non_negative_geometry = matches!(
                *attribute,
                local_name!("width") |
                    local_name!("height") |
                    local_name!("rx") |
                    local_name!("ry") |
                    local_name!("r") |
                    local_name!("fr")
            );
            if let Ok(parsed) = number.trim().parse::<f32>() {
                if non_negative_geometry && parsed < 0.0 {
                    // Geometry properties in the non-negative range treat an
                    // out-of-range value as invalid: the element falls back to
                    // the initial (lacuna) value, per SVG2 #InvalidValues.
                    *self.value_in_specified_units.borrow_mut() =
                        *self.default_specified_units.borrow();
                    *self.unit_type.borrow_mut() = *self.default_unit_type.borrow();
                } else {
                    let suffix = suffix.trim();
                    let unit_type = unit_type_from_suffix(suffix);
                    *self.value_in_specified_units.borrow_mut() = parsed;
                    *self.unit_type.borrow_mut() = unit_type;
                    if unit_type == SVG_LENGTHTYPE_UNKNOWN && !suffix.is_empty() {
                        *self.raw_suffix.borrow_mut() = Some(suffix.to_ascii_lowercase());
                    } else {
                        *self.raw_suffix.borrow_mut() = None;
                    }
                }
            } else {
                *self.value_in_specified_units.borrow_mut() = *self.default_specified_units.borrow();
                *self.unit_type.borrow_mut() = *self.default_unit_type.borrow();
            }
        }
    }

    /// Write the current value back into the backing content attribute and
    /// re-sync, so the stored value always matches the parsed attribute.
    fn write_back(&self, cx: &mut js::context::JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let value = *self.value_in_specified_units.borrow();
            let suffix = self.serialization_suffix();
            let serialized = DOMString::from(format!("{}{}", value, suffix));
            let parsed = element.parse_attribute(&html5ever::ns!(), attribute, serialized);
            element.set_attribute(cx, attribute, parsed);
            self.sync_from_attribute();
        }
    }

    fn is_backed(&self) -> bool {
        self.backing_element.is_some()
    }

    /// The suffix to serialize with the current value: the preserved raw
    /// suffix for unknown units (viewport units), the canonical suffix
    /// otherwise.
    fn serialization_suffix(&self) -> String {
        if *self.unit_type.borrow() == SVG_LENGTHTYPE_UNKNOWN {
            if let Some(raw) = &*self.raw_suffix.borrow() {
                return raw.clone();
            }
        }
        unit_suffix(*self.unit_type.borrow()).to_string()
    }

    /// The user-unit factor of the current unit, resolving CSS viewport units
    /// against the backing element's window. Returns `None` when the unit has
    /// no conversion context here (percentages, font-relative, or unknown
    /// units without a backing viewport).
    fn user_unit_factor(&self) -> Option<f32> {
        let unit_type = *self.unit_type.borrow();
        if let Some(factor) = absolute_unit_factor(unit_type) {
            return Some(factor);
        }
        if unit_type == SVG_LENGTHTYPE_UNKNOWN {
            if let (Some(raw), Some(element)) =
                (&*self.raw_suffix.borrow(), &self.backing_element)
            {
                return viewport_unit_factor(raw, element);
            }
        }
        None
    }
}

impl SVGLengthMethods<DomTypeHolder> for SVGLength {
    fn UnitType(&self) -> u16 {
        self.sync_from_attribute();
        *self.unit_type.borrow()
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLength__value>
    fn GetValue(&self) -> Fallible<Finite<f32>> {
        self.sync_from_attribute();
        let unit_type = *self.unit_type.borrow();
        let value = *self.value_in_specified_units.borrow();
        if let Some(factor) = self.user_unit_factor() {
            return Ok(Finite::new(value * factor).unwrap());
        }
        let _ = unit_type;
        // Percentage, font-relative and unresolved unknown units are valid
        // specified units; per SVG2 the value in user units of a percentage
        // length against an unknown reference is not defined — Gecko and
        // Blink resolve the number as-is for percentages, so mirror that.
        Ok(Finite::new(value).unwrap())
    }

    fn SetValue(&self, cx: &mut js::context::JSContext, value: Finite<f32>) -> Fallible<()> {
        let value = *value;
        match self.user_unit_factor() {
            Some(factor) => {
                *self.value_in_specified_units.borrow_mut() = value / factor;
            },
            _ => {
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
        let suffix = self.serialization_suffix();
        Ok(DOMString::from(format!("{}{}", value, suffix)))
    }

    fn SetValueAsString(&self, cx: &mut js::context::JSContext, value: DOMString) -> Fallible<()> {
        let text: String = value.into();
        let text = text.trim();
        let split = text
            .find(|c: char| c.is_ascii_alphabetic() || c == '%')
            .unwrap_or(text.len());
        let (number, suffix) = text.split_at(split);
        let parsed: f32 = number
            .trim()
            .parse()
            .map_err(|_| Error::Syntax(None))?;
        let unit_type = unit_type_from_suffix(suffix.trim());
        if unit_type == SVG_LENGTHTYPE_UNKNOWN && !suffix.is_empty() {
            return Err(Error::NotSupported(None));
        }
        *self.value_in_specified_units.borrow_mut() = parsed;
        *self.unit_type.borrow_mut() = unit_type;
        self.write_back(cx);
        Ok(())
    }

    fn NewValueSpecifiedUnits(&self, cx: &mut js::context::JSContext, unit_type: u16, value_in_specified_units: Finite<f32>) -> Fallible<()> {
        let value_in_specified_units = *value_in_specified_units;
        if unit_type > SVG_LENGTHTYPE_PC {
            return Err(Error::NotSupported(None));
        }
        *self.unit_type.borrow_mut() = unit_type;
        *self.value_in_specified_units.borrow_mut() = value_in_specified_units;
        self.write_back(cx);
        Ok(())
    }

    fn ConvertToSpecifiedUnits(&self, cx: &mut js::context::JSContext, unit_type: u16) -> Fallible<()> {
        if unit_type > SVG_LENGTHTYPE_PC {
            return Err(Error::NotSupported(None));
        }
        let old_type = *self.unit_type.borrow();
        let value = *self.value_in_specified_units.borrow();
        // Cross-unit conversion requires absolute factors on both sides;
        // anything else (percentages, font-relative) has no reference context
        // in a standalone value.
        match (absolute_unit_factor(old_type), absolute_unit_factor(unit_type)) {
            (Some(from), Some(into)) => {
                let user_units = value * from;
                *self.value_in_specified_units.borrow_mut() = user_units / into;
                *self.unit_type.borrow_mut() = unit_type;
                self.write_back(cx);
                Ok(())
            },
            _ => Err(Error::NotSupported(None)),
        }
    }
}
