/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use cssparser::Parser;
use js::context::JSContext;
use style::color::AbsoluteColor;
use style::stylesheets::CssRuleType;
use style::values::computed::color::Color as ComputedColor;
use style::values::specified::color::Color;
use style_traits::ParsingMode;

use crate::css::css::{ANONYMOUS_CONTENT_URL_DATA, parser_context_for_anonymous_content};
use crate::dom::bindings::str::DOMString;
use crate::dom::document::Document;
use crate::dom::execcommand::basecommand::CommandName;
use crate::dom::selection::Selection;

pub(crate) fn parse_css_color(value: &DOMString) -> Option<AbsoluteColor> {
    if value.str().eq_ignore_ascii_case("currentcolor") {
        return None;
    }
    let string = value.str();
    let mut parser = Parser::new(&string);
    let context = parser_context_for_anonymous_content(
        CssRuleType::Style,
        ParsingMode::DEFAULT,
        &ANONYMOUS_CONTENT_URL_DATA,
    );
    Color::parse_and_compute(&context, &mut parser, None)
        .ok()
        .and_then(|color| match color {
            ComputedColor::Absolute(color) => Some(color),
            _ => None,
        })
}

fn is_valid_css_color(value: &DOMString) -> bool {
    parse_css_color(value).is_some()
}

/// <https://w3c.github.io/editing/docs/execCommand/#the-forecolor-command>
pub(crate) fn execute_forecolor_command(
    cx: &mut JSContext,
    document: &Document,
    selection: &Selection,
    value: DOMString,
) -> bool {
    // Step 1. If value is not a valid CSS color, prepend "#" to it.
    let value = if !is_valid_css_color(&value) {
        ("#".to_owned() + &*value.str()).into()
    } else {
        value
    };
    // Step 2. If value is still not a valid CSS color, or if it is currentColor, return false.
    if !is_valid_css_color(&value) {
        return false;
    }
    // Step 3. Set the selection's value to value.
    selection.set_the_selection_value(cx, Some(value), CommandName::ForeColor, document);
    // Step 4. Return true.
    true
}

pub(crate) fn serialize_to_simple_color(absolute_color: AbsoluteColor) -> DOMString {
    let r = absolute_color
        .c0()
        .map(|v| (v * 255.0).round() as u8)
        .unwrap_or_default();
    let g = absolute_color
        .c1()
        .map(|v| (v * 255.0).round() as u8)
        .unwrap_or_default();
    let b = absolute_color
        .c2()
        .map(|v| (v * 255.0).round() as u8)
        .unwrap_or_default();

    format!("#{r:02x}{g:02x}{b:02x}").into()
}
