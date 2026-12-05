/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use style::counter_style::{
    CounterBound, CounterStyle, CounterStyleRule, Symbol, SymbolsType, System,
};
use style::properties::longhands::list_style_type::computed_value::T as ListStyleType;
use style::values::computed::Image;
use style::values::generics::counters::Content;
use stylo_atoms::atom;

use crate::context::LayoutContext;
use crate::dom_traversal::{
    NodeAndStyleInfo, PseudoElementContentItem, generate_pseudo_element_content,
};
use crate::replaced::ReplacedContents;

/// <https://drafts.csswg.org/css-lists/#content-property>
pub(crate) fn make_marker<'dom>(
    context: &LayoutContext,
    info: &NodeAndStyleInfo<'dom>,
) -> Option<(NodeAndStyleInfo<'dom>, Vec<PseudoElementContentItem>)> {
    let marker_info =
        info.with_pseudo_element(context, style::selector_parser::PseudoElement::Marker)?;
    let style = &marker_info.style;
    let list_style = style.get_list();

    // https://drafts.csswg.org/css-lists/#marker-image
    let marker_image = || match &list_style.list_style_image {
        Image::Url(url) => Some(vec![
            PseudoElementContentItem::Replaced(ReplacedContents::from_image_url(
                marker_info.node,
                context,
                url,
            )?),
            PseudoElementContentItem::Text(" ".into()),
        ]),
        // XXX: Non-None image types unimplemented.
        Image::ImageSet(..) |
        Image::Gradient(..) |
        Image::Image(..) |
        Image::CrossFade(..) |
        Image::PaintWorklet(..) |
        Image::None => None,
        Image::LightDark(..) => unreachable!("light-dark() should be disabled"),
    };

    let content = match &marker_info.style.get_counters().content {
        Content::Items(_) => generate_pseudo_element_content(&marker_info, context),
        Content::None => return None,
        Content::Normal => marker_image().or_else(|| {
            Some(vec![PseudoElementContentItem::Text(marker_string(
                context,
                &list_style.list_style_type,
                crate::counters::counter_value_for_node(
                    context,
                    info.node,
                    "list-item",
                )
                .unwrap_or(0),
            )?)])
        })?,
    };

    Some((marker_info, content))
}

fn symbol_to_string(symbol: &Symbol) -> &str {
    match symbol {
        Symbol::String(string) => string,
        Symbol::Ident(ident) => &ident.0,
    }
}



fn symbols_fallback(value: i32) -> String {
    value.to_string()
}

fn numeric_symbols_magnitude(mut magnitude: i64, symbols: &[Symbol]) -> String {
    let base = symbols.len() as i64;
    let mut digits = Vec::new();
    loop {
        digits.push(&symbols[(magnitude % base) as usize]);
        magnitude /= base;
        if magnitude == 0 {
            break;
        }
    }
    digits
        .iter()
        .rev()
        .map(|symbol| symbol_to_string(*symbol))
        .collect::<Vec<_>>()
        .join("")
}

fn numeric_symbols_representation(value: i32, symbols: &[Symbol]) -> String {
    if symbols.len() < 2 {
        return symbols_fallback(value);
    }
    let representation = numeric_symbols_magnitude((value as i64).abs(), symbols);
    if value < 0 {
        format!("-{representation}")
    } else {
        representation
    }
}

fn alphabetic_symbols_representation(mut value: i32, symbols: &[Symbol]) -> String {
    if value <= 0 || symbols.len() < 2 {
        return symbols_fallback(value);
    }
    let base = symbols.len() as i32;
    let mut digits = Vec::new();
    while value > 0 {
        value -= 1;
        digits.push(&symbols[(value % base) as usize]);
        value /= base;
    }
    digits
        .iter()
        .rev()
        .map(|symbol| symbol_to_string(*symbol))
        .collect::<Vec<_>>()
        .join("")
}

fn symbolic_symbols_representation(value: i32, symbols: &[Symbol]) -> String {
    if value <= 0 || symbols.is_empty() {
        return symbols_fallback(value);
    }
    let count = symbols.len() as i32;
    let index = (value - 1).rem_euclid(count) as usize;
    let repetitions = ((value - 1) / count) + 1;
    symbol_to_string(&symbols[index]).repeat(repetitions as usize)
}

fn fixed_symbols_representation(value: i32, symbols: &[Symbol], first_symbol_value: i32) -> String {
    let index = value as i64 - first_symbol_value as i64;
    if (0..symbols.len() as i64).contains(&index) {
        symbol_to_string(&symbols[index as usize]).to_string()
    } else {
        symbols_fallback(value)
    }
}

fn cyclic_symbols_representation(value: i32, symbols: &[Symbol]) -> String {
    if symbols.is_empty() {
        return symbols_fallback(value);
    }
    symbol_to_string(
        &symbols[((value as i64 - 1).rem_euclid(symbols.len() as i64)) as usize],
    )
    .to_string()
}

fn additive_symbols_representation(
    value: i32,
    additive_symbols: &style::counter_style::AdditiveSymbols,
) -> Option<String> {
    if value < 0 {
        return None;
    }
    let tuples = additive_symbols.0.as_ref();
    if value == 0 {
        return tuples
            .iter()
            .find(|tuple| tuple.weight.resolve() == Some(0))
            .map(|tuple| symbol_to_string(&tuple.symbol).to_string());
    }
    let mut remainder = value;
    let mut result = String::new();
    for tuple in tuples {
        let Some(weight) = tuple.weight.resolve() else {
            return None;
        };
        if weight == 0 {
            continue;
        }
        while remainder >= weight {
            result.push_str(symbol_to_string(&tuple.symbol));
            remainder -= weight;
        }
    }
    (remainder == 0).then_some(result)
}

fn lookup_counter_style_rule(
    context: &LayoutContext,
    name: &style::Atom,
) -> Option<CounterStyleRule> {
    for (data, origin) in context
        .style_context
        .stylist
        .iter_extra_data_origins()
    {
        if let Some(rule) = data.counter_styles.get(name) {
            return Some(rule.read_with(context.style_context.guards.for_origin(origin)).clone());
        }
    }
    None
}

fn counter_value_in_ranges(
    value: i32,
    ranges: &style::counter_style::CounterRanges,
) -> bool {
    if ranges.0.is_empty() {
        return true;
    }
    ranges.0.iter().any(|range| {
        let start_matches = match &range.start {
            CounterBound::Integer(start) => start.resolve().is_some_and(|start| value >= start),
            CounterBound::Infinite => true,
        };
        let end_matches = match &range.end {
            CounterBound::Integer(end) => end.resolve().is_some_and(|end| value <= end),
            CounterBound::Infinite => true,
        };
        start_matches && end_matches
    })
}

fn generate_fallback_counter_representation(
    context: &LayoutContext,
    rule: &CounterStyleRule,
    value: i32,
    depth: usize,
) -> String {
    if depth >= 16 {
        return value.to_string();
    }
    let fallback = rule
        .descriptors()
        .fallback
        .as_ref()
        .map(|fallback| fallback.0.clone());
    let Some(name) = fallback else {
        return value.to_string();
    };
    generate_named_counter_representation(context, &name.0, value, depth + 1)
}

fn generate_custom_counter_representation(
    context: &LayoutContext,
    rule: &CounterStyleRule,
    value: i32,
    depth: usize,
) -> String {
    if depth >= 16 {
        return value.to_string();
    }
    let descriptors = rule.descriptors();
    if let Some(ranges) = descriptors.range.as_ref() &&
        !counter_value_in_ranges(value, ranges)
    {
        return generate_fallback_counter_representation(context, rule, value, depth);
    }

    let representation = match rule.resolved_system() {
        System::Cyclic => descriptors
            .symbols
            .as_ref()
            .map(|symbols| cyclic_symbols_representation(value, symbols.0.as_ref())),
        System::Numeric => descriptors.symbols.as_ref().and_then(|symbols| {
            let symbols = symbols.0.as_ref();
            (symbols.len() >= 2).then(|| {
                let representation = numeric_symbols_magnitude((value as i64).abs(), symbols);
                if value >= 0 {
                    representation
                } else if let Some(negative) = descriptors.negative.as_ref() {
                    let prefix = symbol_to_string(&negative.0);
                    let suffix = negative
                        .1
                        .as_ref()
                        .map(symbol_to_string)
                        .unwrap_or_default();
                    format!("{prefix}{representation}{suffix}")
                } else {
                    format!("-{representation}")
                }
            })
        }),
        System::Alphabetic => descriptors.symbols.as_ref().and_then(|symbols| {
            let symbols = symbols.0.as_ref();
            (value > 0 && symbols.len() >= 2)
                .then(|| alphabetic_symbols_representation(value, symbols))
        }),
        System::Symbolic => descriptors.symbols.as_ref().and_then(|symbols| {
            let symbols = symbols.0.as_ref();
            (value > 0 && !symbols.is_empty())
                .then(|| symbolic_symbols_representation(value, symbols))
        }),
        System::Fixed {
            first_symbol_value,
        } => descriptors.symbols.as_ref().and_then(|symbols| {
            let first_symbol_value = first_symbol_value
                .as_ref()
                .and_then(|value| value.resolve())
                .unwrap_or(1);
            let symbols = symbols.0.as_ref();
            let index = value as i64 - first_symbol_value as i64;
            (0..symbols.len() as i64)
                .contains(&index)
                .then(|| symbol_to_string(&symbols[index as usize]).to_string())
        }),
        System::Additive => descriptors
            .additive_symbols
            .as_ref()
            .and_then(|symbols| additive_symbols_representation(value, symbols)),
        System::Extends(_) => None,
    };

    representation.unwrap_or_else(|| {
        generate_fallback_counter_representation(context, rule, value, depth)
    })
}

fn generate_named_counter_representation(
    context: &LayoutContext,
    name: &style::Atom,
    value: i32,
    depth: usize,
) -> String {
    if let Some(rule) = lookup_counter_style_rule(context, name) {
        return generate_custom_counter_representation(context, &rule, value, depth);
    }
    generate_predefined_counter_representation(&CounterStyle::Name(style::values::CustomIdent(name.clone())), value)
}

fn generate_inline_symbols_representation(
    ty: SymbolsType,
    symbols: &[Symbol],
    value: i32,
) -> String {
    match ty {
        SymbolsType::Cyclic => cyclic_symbols_representation(value, symbols),
        SymbolsType::Numeric => numeric_symbols_representation(value, symbols),
        SymbolsType::Alphabetic => alphabetic_symbols_representation(value, symbols),
        SymbolsType::Symbolic => symbolic_symbols_representation(value, symbols),
        SymbolsType::Fixed => fixed_symbols_representation(value, symbols, 1),
    }
}

fn alphabetic_representation(mut value: i32, uppercase: bool) -> Option<String> {
    if value <= 0 {
        return None;
    }
    let mut digits = Vec::new();
    while value > 0 {
        value -= 1;
        digits.push((value % 26) as u8);
        value /= 26;
    }
    let base = if uppercase { b'A' } else { b'a' };
    Some(
        digits
            .iter()
            .rev()
            .map(|digit| (base + digit) as char)
            .collect(),
    )
}

fn roman_representation(mut value: i32, uppercase: bool) -> Option<String> {
    if !(1..=3999).contains(&value) {
        return None;
    }
    const NUMERALS: &[(i32, &str)] = &[
        (1000, "m"),
        (900, "cm"),
        (500, "d"),
        (400, "cd"),
        (100, "c"),
        (90, "xc"),
        (50, "l"),
        (40, "xl"),
        (10, "x"),
        (9, "ix"),
        (5, "v"),
        (4, "iv"),
        (1, "i"),
    ];
    let mut result = String::new();
    for (threshold, numeral) in NUMERALS {
        while value >= *threshold {
            result.push_str(numeral);
            value -= threshold;
        }
    }
    if uppercase {
        result.make_ascii_uppercase();
    }
    Some(result)
}

/// <https://drafts.csswg.org/css-counter-styles-3/#generate-a-counter>
pub(crate) fn generate_counter_representation(
    context: &LayoutContext,
    counter_style: &CounterStyle,
    value: i32,
) -> String {
    if let CounterStyle::Name(name) = counter_style &&
        let Some(rule) = lookup_counter_style_rule(context, &name.0)
    {
        return generate_custom_counter_representation(context, &rule, value, 0);
    }
    generate_predefined_counter_representation(counter_style, value)
}

fn generate_predefined_counter_representation(
    counter_style: &CounterStyle,
    value: i32,
) -> String {
    if let CounterStyle::Name(name) = counter_style {
        if name.0 == atom!("decimal") {
            return value.to_string();
        }
        if name.0 == atom!("decimal-leading-zero") {
            let sign = if value < 0 { "-" } else { "" };
            let digits = (value as i64).abs().to_string();
            return format!("{sign}{}{}", "0".repeat(2usize.saturating_sub(digits.len())), digits);
        }
        if name.0 == atom!("lower-alpha") || name.0 == atom!("lower-latin") {
            if let Some(representation) = alphabetic_representation(value, false) {
                return representation;
            }
            return value.to_string();
        }
        if name.0 == atom!("upper-alpha") || name.0 == atom!("upper-latin") {
            if let Some(representation) = alphabetic_representation(value, true) {
                return representation;
            }
            return value.to_string();
        }
        if name.0 == atom!("lower-roman") {
            if let Some(representation) = roman_representation(value, false) {
                return representation;
            }
            return value.to_string();
        }
        if name.0 == atom!("upper-roman") {
            if let Some(representation) = roman_representation(value, true) {
                return representation;
            }
            return value.to_string();
        }
    }
    // TODO: Most predefined counter styles still need value-dependent algorithms.
    // Until then they retain their historical zero-value representation.
    match counter_style {
        CounterStyle::None | CounterStyle::String(_) => unreachable!("Invalid counter style"),
        CounterStyle::Name(name) => match name.0 {
            atom!("disc") => "\u{2022}",            /* "•" */
            atom!("circle") => "\u{25E6}",          /* "◦" */
            atom!("square") => "\u{25AA}",          /* "▪" */
            atom!("disclosure-open") => "\u{25BE}", /* "▾" */
            // TODO: Use U+25C2 "◂" depending on the direction.
            atom!("disclosure-closed") => "\u{25B8}", /* "▸" */
            atom!("decimal-leading-zero") => "00",
            atom!("arabic-indic") => "\u{660}", /* "٠" */
            atom!("bengali") => "\u{9E6}",      /* "০" */
            atom!("cambodian") | atom!("khmer") => "\u{17E0}", /* "០" */
            atom!("devanagari") => "\u{966}",   /* "०" */
            atom!("gujarati") => "\u{AE6}",     /* "૦" */
            atom!("gurmukhi") => "\u{A66}",     /* "੦" */
            atom!("kannada") => "\u{CE6}",      /* "೦" */
            atom!("lao") => "\u{ED0}",          /* "໐" */
            atom!("malayalam") => "\u{D66}",    /* "൦" */
            atom!("mongolian") => "\u{1810}",   /* "᠐" */
            atom!("myanmar") => "\u{1040}",     /* "၀" */
            atom!("oriya") => "\u{B66}",        /* "୦" */
            atom!("persian") => "\u{6F0}",      /* "۰" */
            atom!("tamil") => "\u{BE6}",        /* "௦" */
            atom!("telugu") => "\u{C66}",       /* "౦" */
            atom!("thai") => "\u{E50}",         /* "๐" */
            atom!("tibetan") => "\u{F20}",      /* "༠" */
            atom!("cjk-decimal") |
            atom!("cjk-earthly-branch") |
            atom!("cjk-heavenly-stem") |
            atom!("japanese-informal") => "\u{3007}", /* "〇" */
            atom!("korean-hangul-formal") => "\u{C601}", /* "영" */
            atom!("korean-hanja-informal") |
            atom!("korean-hanja-formal") |
            atom!("japanese-formal") |
            atom!("simp-chinese-informal") |
            atom!("simp-chinese-formal") |
            atom!("trad-chinese-informal") |
            atom!("trad-chinese-formal") |
            atom!("cjk-ideographic") => "\u{96F6}", /* "零" */
            // Fall back to decimal.
            _ => "0",
        },
        CounterStyle::Symbols { ty, symbols } => {
            return generate_inline_symbols_representation(*ty, symbols.0.as_ref(), value);
        },
    }
    .to_string()
}

/// <https://drafts.csswg.org/css-lists/#marker-string>
pub(crate) fn marker_string(
    context: &LayoutContext,
    list_style_type: &ListStyleType,
    counter_value: i32,
) -> Option<String> {
    let suffix = match &list_style_type.0 {
        CounterStyle::None => return None,
        CounterStyle::String(string) => return Some(string.to_string()),
        CounterStyle::Name(name) => match name.0 {
            atom!("disc") |
            atom!("circle") |
            atom!("square") |
            atom!("disclosure-open") |
            atom!("disclosure-closed") => " ",
            atom!("hiragana") |
            atom!("hiragana-iroha") |
            atom!("katakana") |
            atom!("katakana-iroha") |
            atom!("cjk-decimal") |
            atom!("cjk-earthly-branch") |
            atom!("cjk-heavenly-stem") |
            atom!("japanese-informal") |
            atom!("japanese-formal") |
            atom!("simp-chinese-informal") |
            atom!("simp-chinese-formal") |
            atom!("trad-chinese-informal") |
            atom!("trad-chinese-formal") |
            atom!("cjk-ideographic") => "\u{3001}", /* "、" */
            atom!("korean-hangul-formal") |
            atom!("korean-hanja-informal") |
            atom!("korean-hanja-formal") => ", ",
            atom!("ethiopic-numeric") => "/ ",
            _ => ". ",
        },
        CounterStyle::Symbols { .. } => " ",
    };
    Some(format!(
        "{}{}",
        generate_counter_representation(context, &list_style_type.0, counter_value),
        suffix
    ))
}
