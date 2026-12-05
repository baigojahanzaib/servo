/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use layout_api::{LayoutElement, LayoutNode};
use script::layout_dom::ServoLayoutNode;
use style::counter_style::{
    AdditiveSymbols, CounterBound, CounterRanges, CounterStyle, CounterStyleRule, Fallback,
    Negative, Pad, Symbol, Symbols, SymbolsType, System,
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
                info.node,
                &list_style.list_style_type,
                crate::counters::counter_value_for_node(
                    context,
                    info.node,
                    "list-item",
                )
                .unwrap_or(0),
                marker_info.style.writing_mode.is_bidi_ltr(),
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
    node: ServoLayoutNode<'_>,
    name: &style::Atom,
) -> Option<CounterStyleRule> {
    let read_rule = |rule: &servo_arc::Arc<style::shared_lock::Locked<CounterStyleRule>>, origin| {
        rule.read_with(context.style_context.guards.for_origin(origin))
            .clone()
    };

    if let Some(element) = node.as_element() {
        // Tree-scope resolution needs to walk containing shadow roots and their hosts.
        // That parent-chain access is only available through the dangerous style element;
        // layout uses it here while the DOM is immutable for the layout pass.
        #[expect(unsafe_code)]
        let style_element = unsafe { element.dangerous_style_element() };
        return context
            .style_context
            .stylist
            .lookup_counter_style(name, style_element)
            .map(|(rule, origin)| read_rule(rule, origin));
    }

    for (data, origin) in context
        .style_context
        .stylist
        .iter_extra_data_origins()
    {
        if let Some(rule) = data.counter_styles.get(name) {
            return Some(read_rule(rule, origin));
        }
    }
    None
}

#[derive(Clone)]
enum EffectiveCounterAlgorithm {
    System {
        system: System,
        symbols: Option<Symbols>,
        additive_symbols: Option<AdditiveSymbols>,
    },
    PredefinedDecimal {
        intrinsic_minimum_length: usize,
    },
    Predefined(style::Atom),
}

/// The descriptors used to generate a counter representation after flattening
/// `system: extends` chains. Descriptors explicitly present on the extending
/// rule override the extended rule; the remaining descriptors are inherited.
#[derive(Clone)]
struct EffectiveCounterStyle {
    algorithm: EffectiveCounterAlgorithm,
    negative: Option<Negative>,
    prefix: Option<Symbol>,
    suffix: Option<Symbol>,
    range: Option<CounterRanges>,
    pad: Option<Pad>,
    fallback: Option<Fallback>,
}

fn decimal_counter_representation(value: i32) -> CustomCounterRepresentation {
    CustomCounterRepresentation {
        magnitude: value.to_string(),
        negative_prefix: String::new(),
        negative_suffix: String::new(),
        prefix: None,
        suffix: None,
        pad: None,
    }
}

fn merge_extended_descriptors(
    extended: &mut EffectiveCounterStyle,
    rule: &CounterStyleRule,
) {
    let descriptors = rule.descriptors();
    if let Some(negative) = descriptors.negative.as_ref() {
        extended.negative = Some(negative.clone());
    }
    if let Some(prefix) = descriptors.prefix.as_ref() {
        extended.prefix = Some(prefix.clone());
    }
    if let Some(suffix) = descriptors.suffix.as_ref() {
        extended.suffix = Some(suffix.clone());
    }
    if let Some(range) = descriptors.range.as_ref() {
        extended.range = Some(range.clone());
    }
    if let Some(pad) = descriptors.pad.as_ref() {
        extended.pad = Some(pad.clone());
    }
    if let Some(fallback) = descriptors.fallback.as_ref() {
        extended.fallback = Some(fallback.clone());
    }
}

fn resolve_effective_counter_style(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    rule: &CounterStyleRule,
    depth: usize,
) -> Option<EffectiveCounterStyle> {
    if depth >= 16 {
        return Some(EffectiveCounterStyle {
            algorithm: EffectiveCounterAlgorithm::Predefined(atom!("decimal")),
            negative: None,
            prefix: None,
            suffix: None,
            range: None,
            pad: None,
            fallback: None,
        });
    }

    let descriptors = rule.descriptors();
    if let System::Extends(name) = rule.resolved_system() {
        let mut extended =
            resolve_named_effective_counter_style(context, node, &name.0, depth + 1)?;
        merge_extended_descriptors(&mut extended, rule);
        return Some(extended);
    }

    Some(EffectiveCounterStyle {
        algorithm: EffectiveCounterAlgorithm::System {
            system: rule.resolved_system().clone(),
            symbols: descriptors.symbols.clone(),
            additive_symbols: descriptors.additive_symbols.clone(),
        },
        negative: descriptors.negative.clone(),
        prefix: descriptors.prefix.clone(),
        suffix: descriptors.suffix.clone(),
        range: descriptors.range.clone(),
        pad: descriptors.pad.clone(),
        fallback: descriptors.fallback.clone(),
    })
}

fn resolve_named_effective_counter_style(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    name: &style::Atom,
    depth: usize,
) -> Option<EffectiveCounterStyle> {
    if depth >= 16 {
        return None;
    }
    if let Some(rule) = lookup_counter_style_rule(context, node, name) {
        return resolve_effective_counter_style(context, node, &rule, depth + 1);
    }
    let algorithm = if name == &atom!("decimal") {
        EffectiveCounterAlgorithm::PredefinedDecimal {
            intrinsic_minimum_length: 0,
        }
    } else if name == &atom!("decimal-leading-zero") {
        EffectiveCounterAlgorithm::PredefinedDecimal {
            intrinsic_minimum_length: 2,
        }
    } else {
        EffectiveCounterAlgorithm::Predefined(name.clone())
    };
    Some(EffectiveCounterStyle {
        algorithm,
        negative: None,
        prefix: None,
        suffix: None,
        range: None,
        pad: None,
        fallback: None,
    })
}

#[derive(Clone)]
struct CustomCounterRepresentation {
    magnitude: String,
    negative_prefix: String,
    negative_suffix: String,
    prefix: Option<String>,
    suffix: Option<String>,
    pad: Option<(i32, String)>,
}

impl CustomCounterRepresentation {
    fn padded_magnitude(&self) -> String {
        let mut magnitude = self.magnitude.clone();
        if let Some((minimum_length, pad_symbol)) = &self.pad {
            let length = magnitude.chars().count() +
                self.negative_prefix.chars().count() +
                self.negative_suffix.chars().count();
            let missing = (*minimum_length as usize).saturating_sub(length);
            if missing > 0 {
                magnitude.insert_str(0, &pad_symbol.repeat(missing));
            }
        }
        magnitude
    }

    fn counter_text(&self) -> String {
        format!(
            "{}{}{}",
            self.negative_prefix,
            self.padded_magnitude(),
            self.negative_suffix
        )
    }

    fn marker_text(&self, default_suffix: &str) -> String {
        format!(
            "{}{}{}{}{}",
            self.prefix.as_deref().unwrap_or_default(),
            self.negative_prefix,
            self.padded_magnitude(),
            self.negative_suffix,
            self.suffix.as_deref().unwrap_or(default_suffix),
        )
    }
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

fn fallback_counter_representation(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    fallback: Option<&Fallback>,
    value: i32,
    depth: usize,
    is_ltr: bool,
) -> CustomCounterRepresentation {
    if depth >= 16 {
        return decimal_counter_representation(value);
    }
    let Some(fallback) = fallback else {
        return decimal_counter_representation(value);
    };
    generate_named_counter_representation_parts(
        context,
        node,
        &fallback.0.0,
        value,
        depth + 1,
        is_ltr,
    )
}

fn counter_style_metadata(
    style: &EffectiveCounterStyle,
) -> (Option<String>, Option<String>, Option<(i32, String)>) {
    (
        style.prefix.as_ref().map(|symbol| symbol_to_string(symbol).to_string()),
        style.suffix.as_ref().map(|symbol| symbol_to_string(symbol).to_string()),
        style.pad.as_ref().and_then(|pad| {
            pad.0.resolve().map(|length| {
                (length.max(0), symbol_to_string(&pad.1).to_string())
            })
        }),
    )
}

fn generate_effective_counter_representation_parts(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    style: &EffectiveCounterStyle,
    value: i32,
    depth: usize,
    is_ltr: bool,
) -> CustomCounterRepresentation {
    if depth >= 16 {
        return decimal_counter_representation(value);
    }
    if let Some(ranges) = style.range.as_ref() &&
        !counter_value_in_ranges(value, ranges)
    {
        return fallback_counter_representation(
            context,
            node,
            style.fallback.as_ref(),
            value,
            depth,
            is_ltr,
        );
    }

    let mut negative_prefix = String::new();
    let mut negative_suffix = String::new();
    let magnitude = match &style.algorithm {
        EffectiveCounterAlgorithm::PredefinedDecimal {
            intrinsic_minimum_length,
        } => {
            if value < 0 {
                if let Some(negative) = style.negative.as_ref() {
                    negative_prefix = symbol_to_string(&negative.0).to_string();
                    negative_suffix = negative
                        .1
                        .as_ref()
                        .map(symbol_to_string)
                        .unwrap_or_default()
                        .to_string();
                } else {
                    negative_prefix = "-".into();
                }
            }
            let digits = (value as i64).abs().to_string();
            let intrinsic_padding = if style.pad.is_some() {
                0
            } else {
                intrinsic_minimum_length.saturating_sub(
                    digits.len() +
                        negative_prefix.chars().count() +
                        negative_suffix.chars().count(),
                )
            };
            Some(format!("{}{}", "0".repeat(intrinsic_padding), digits))
        },
        EffectiveCounterAlgorithm::Predefined(name) => Some(generate_predefined_counter_representation(
            &CounterStyle::Name(style::values::CustomIdent(name.clone())),
            value,
            is_ltr,
        )),
        EffectiveCounterAlgorithm::System {
            system,
            symbols,
            additive_symbols,
        } => match system {
            System::Cyclic => symbols
                .as_ref()
                .map(|symbols| cyclic_symbols_representation(value, symbols.0.as_ref())),
            System::Numeric => symbols.as_ref().and_then(|symbols| {
                let symbols = symbols.0.as_ref();
                (symbols.len() >= 2).then(|| {
                    if value < 0 {
                        if let Some(negative) = style.negative.as_ref() {
                            negative_prefix = symbol_to_string(&negative.0).to_string();
                            negative_suffix = negative
                                .1
                                .as_ref()
                                .map(symbol_to_string)
                                .unwrap_or_default()
                                .to_string();
                        } else {
                            negative_prefix = "-".into();
                        }
                    }
                    numeric_symbols_magnitude((value as i64).abs(), symbols)
                })
            }),
            System::Alphabetic => symbols.as_ref().and_then(|symbols| {
                let symbols = symbols.0.as_ref();
                (value > 0 && symbols.len() >= 2)
                    .then(|| alphabetic_symbols_representation(value, symbols))
            }),
            System::Symbolic => symbols.as_ref().and_then(|symbols| {
                let symbols = symbols.0.as_ref();
                (value > 0 && !symbols.is_empty())
                    .then(|| symbolic_symbols_representation(value, symbols))
            }),
            System::Fixed {
                first_symbol_value,
            } => symbols.as_ref().and_then(|symbols| {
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
            System::Additive => additive_symbols
                .as_ref()
                .and_then(|symbols| additive_symbols_representation(value, symbols)),
            System::Extends(_) => unreachable!("extends systems are flattened before generation"),
        },
    };

    let Some(magnitude) = magnitude else {
        return fallback_counter_representation(
            context,
            node,
            style.fallback.as_ref(),
            value,
            depth,
            is_ltr,
        );
    };
    let (prefix, suffix, pad) = counter_style_metadata(style);
    CustomCounterRepresentation {
        magnitude,
        negative_prefix,
        negative_suffix,
        prefix,
        suffix,
        pad,
    }
}

fn generate_custom_counter_representation_parts(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    rule: &CounterStyleRule,
    value: i32,
    depth: usize,
    is_ltr: bool,
) -> CustomCounterRepresentation {
    let Some(style) = resolve_effective_counter_style(context, node, rule, depth) else {
        return decimal_counter_representation(value);
    };
    generate_effective_counter_representation_parts(context, node, &style, value, depth, is_ltr)
}

fn generate_custom_counter_representation(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    rule: &CounterStyleRule,
    value: i32,
    depth: usize,
    is_ltr: bool,
) -> String {
    generate_custom_counter_representation_parts(context, node, rule, value, depth, is_ltr)
        .counter_text()
}

fn generate_named_counter_representation_parts(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    name: &style::Atom,
    value: i32,
    depth: usize,
    is_ltr: bool,
) -> CustomCounterRepresentation {
    if let Some(rule) = lookup_counter_style_rule(context, node, name) {
        return generate_custom_counter_representation_parts(
            context,
            node,
            &rule,
            value,
            depth,
            is_ltr,
        );
    }
    CustomCounterRepresentation {
        magnitude: generate_predefined_counter_representation(
            &CounterStyle::Name(style::values::CustomIdent(name.clone())),
            value,
            is_ltr,
        ),
        negative_prefix: String::new(),
        negative_suffix: String::new(),
        prefix: None,
        suffix: None,
        pad: None,
    }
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

fn decimal_digit_counter_representation(value: i32, digits: &[&str; 10]) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let magnitude = (value as i64)
        .abs()
        .to_string()
        .chars()
        .map(|digit| digits[digit.to_digit(10).expect("decimal digit") as usize])
        .collect::<String>();
    format!("{sign}{magnitude}")
}

fn predefined_decimal_digits(name: &style::Atom) -> Option<[&'static str; 10]> {
    match *name {
        atom!("arabic-indic") => Some(["٠", "١", "٢", "٣", "٤", "٥", "٦", "٧", "٨", "٩"]),
        atom!("bengali") => Some(["০", "১", "২", "৩", "৪", "৫", "৬", "৭", "৮", "৯"]),
        atom!("cambodian") | atom!("khmer") => Some(["០", "១", "២", "៣", "៤", "៥", "៦", "៧", "៨", "៩"]),
        atom!("cjk-decimal") => Some(["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"]),
        atom!("devanagari") => Some(["०", "१", "२", "३", "४", "५", "६", "७", "८", "९"]),
        atom!("gujarati") => Some(["૦", "૧", "૨", "૩", "૪", "૫", "૬", "૭", "૮", "૯"]),
        atom!("gurmukhi") => Some(["੦", "੧", "੨", "੩", "੪", "੫", "੬", "੭", "੮", "੯"]),
        atom!("kannada") => Some(["೦", "೧", "೨", "೩", "೪", "೫", "೬", "೭", "೮", "೯"]),
        atom!("lao") => Some(["໐", "໑", "໒", "໓", "໔", "໕", "໖", "໗", "໘", "໙"]),
        atom!("malayalam") => Some(["൦", "൧", "൨", "൩", "൪", "൫", "൬", "൭", "൮", "൯"]),
        atom!("mongolian") => Some(["᠐", "᠑", "᠒", "᠓", "᠔", "᠕", "᠖", "᠗", "᠘", "᠙"]),
        atom!("myanmar") => Some(["၀", "၁", "၂", "၃", "၄", "၅", "၆", "၇", "၈", "၉"]),
        atom!("oriya") => Some(["୦", "୧", "୨", "୩", "୪", "୫", "୬", "୭", "୮", "୯"]),
        atom!("persian") => Some(["۰", "۱", "۲", "۳", "۴", "۵", "۶", "۷", "۸", "۹"]),
        atom!("tamil") => Some(["௦", "௧", "௨", "௩", "௪", "௫", "௬", "௭", "௮", "௯"]),
        atom!("telugu") => Some(["౦", "౧", "౨", "౩", "౪", "౫", "౬", "౭", "౮", "౯"]),
        atom!("thai") => Some(["๐", "๑", "๒", "๓", "๔", "๕", "๖", "๗", "๘", "๙"]),
        atom!("tibetan") => Some(["༠", "༡", "༢", "༣", "༤", "༥", "༦", "༧", "༨", "༩"]),
        _ => None,
    }
}

fn alphabetic_str_counter_representation(mut value: i32, symbols: &[&str]) -> String {
    if value <= 0 {
        return value.to_string();
    }
    let base = symbols.len() as i32;
    let mut digits = Vec::new();
    while value > 0 {
        value -= 1;
        digits.push(symbols[(value % base) as usize]);
        value /= base;
    }
    digits.iter().rev().copied().collect::<String>()
}

fn fixed_str_counter_representation(
    value: i32,
    symbols: &[&str],
    fallback: impl FnOnce(i32) -> String,
) -> String {
    if (1..=symbols.len() as i32).contains(&value) {
        symbols[value as usize - 1].to_string()
    } else {
        fallback(value)
    }
}

fn predefined_alphabetic_symbols(name: &style::Atom) -> Option<&'static [&'static str]> {
    match *name {
        atom!("lower-greek") => Some(&[
            "α", "β", "γ", "δ", "ε", "ζ", "η", "θ", "ι", "κ", "λ", "μ",
            "ν", "ξ", "ο", "π", "ρ", "σ", "τ", "υ", "φ", "χ", "ψ", "ω",
        ]),
        atom!("hiragana-iroha") => Some(&[
            "い", "ろ", "は", "に", "ほ", "へ", "と", "ち", "り", "ぬ",
            "る", "を", "わ", "か", "よ", "た", "れ", "そ", "つ", "ね",
            "な", "ら", "む", "う", "ゐ", "の", "お", "く", "や", "ま",
            "け", "ふ", "こ", "え", "て", "あ", "さ", "き", "ゆ", "め",
            "み", "し", "ゑ", "ひ", "も", "せ", "す",
        ]),
        atom!("katakana-iroha") => Some(&[
            "イ", "ロ", "ハ", "ニ", "ホ", "ヘ", "ト", "チ", "リ", "ヌ",
            "ル", "ヲ", "ワ", "カ", "ヨ", "タ", "レ", "ソ", "ツ", "ネ",
            "ナ", "ラ", "ム", "ウ", "ヰ", "ノ", "オ", "ク", "ヤ", "マ",
            "ケ", "フ", "コ", "エ", "テ", "ア", "サ", "キ", "ユ", "メ",
            "ミ", "シ", "ヱ", "ヒ", "モ", "セ", "ス",
        ]),
        atom!("hiragana") => Some(&[
            "あ", "い", "う", "え", "お", "か", "き", "く", "け", "こ",
            "さ", "し", "す", "せ", "そ", "た", "ち", "つ", "て", "と",
            "な", "に", "ぬ", "ね", "の", "は", "ひ", "ふ", "へ", "ほ",
            "ま", "み", "む", "め", "も", "や", "ゆ", "よ", "ら", "り",
            "る", "れ", "ろ", "わ", "ゐ", "ゑ", "を", "ん",
        ]),
        atom!("katakana") => Some(&[
            "ア", "イ", "ウ", "エ", "オ", "カ", "キ", "ク", "ケ", "コ",
            "サ", "シ", "ス", "セ", "ソ", "タ", "チ", "ツ", "テ", "ト",
            "ナ", "ニ", "ヌ", "ネ", "ノ", "ハ", "ヒ", "フ", "ヘ", "ホ",
            "マ", "ミ", "ム", "メ", "モ", "ヤ", "ユ", "ヨ", "ラ", "リ",
            "ル", "レ", "ロ", "ワ", "ヰ", "ヱ", "ヲ", "ン",
        ]),
        _ => None,
    }
}


fn additive_str_counter_representation(
    mut value: i32,
    symbols: &[(i32, &str)],
    max_value: i32,
) -> String {
    if value <= 0 || value > max_value {
        return value.to_string();
    }
    let mut representation = String::new();
    for &(weight, symbol) in symbols {
        while value >= weight {
            representation.push_str(symbol);
            value -= weight;
        }
    }
    representation
}

const ARMENIAN_ADDITIVE_SYMBOLS: &[(i32, &str)] = &[
    (9000, "\u{554}"), (8000, "\u{553}"), (7000, "\u{552}"), (6000, "\u{551}"),
    (5000, "\u{550}"), (4000, "\u{54F}"), (3000, "\u{54E}"), (2000, "\u{54D}"),
    (1000, "\u{54C}"), (900, "\u{54B}"), (800, "\u{54A}"), (700, "\u{549}"),
    (600, "\u{548}"), (500, "\u{547}"), (400, "\u{546}"), (300, "\u{545}"),
    (200, "\u{544}"), (100, "\u{543}"), (90, "\u{542}"), (80, "\u{541}"),
    (70, "\u{540}"), (60, "\u{53F}"), (50, "\u{53E}"), (40, "\u{53D}"),
    (30, "\u{53C}"), (20, "\u{53B}"), (10, "\u{53A}"), (9, "\u{539}"),
    (8, "\u{538}"), (7, "\u{537}"), (6, "\u{536}"), (5, "\u{535}"),
    (4, "\u{534}"), (3, "\u{533}"), (2, "\u{532}"), (1, "\u{531}"),
];

const LOWER_ARMENIAN_ADDITIVE_SYMBOLS: &[(i32, &str)] = &[
    (9000, "\u{584}"), (8000, "\u{583}"), (7000, "\u{582}"), (6000, "\u{581}"),
    (5000, "\u{580}"), (4000, "\u{57F}"), (3000, "\u{57E}"), (2000, "\u{57D}"),
    (1000, "\u{57C}"), (900, "\u{57B}"), (800, "\u{57A}"), (700, "\u{579}"),
    (600, "\u{578}"), (500, "\u{577}"), (400, "\u{576}"), (300, "\u{575}"),
    (200, "\u{574}"), (100, "\u{573}"), (90, "\u{572}"), (80, "\u{571}"),
    (70, "\u{570}"), (60, "\u{56F}"), (50, "\u{56E}"), (40, "\u{56D}"),
    (30, "\u{56C}"), (20, "\u{56B}"), (10, "\u{56A}"), (9, "\u{569}"),
    (8, "\u{568}"), (7, "\u{567}"), (6, "\u{566}"), (5, "\u{565}"),
    (4, "\u{564}"), (3, "\u{563}"), (2, "\u{562}"), (1, "\u{561}"),
];

const GEORGIAN_ADDITIVE_SYMBOLS: &[(i32, &str)] = &[
    (10000, "\u{10F5}"), (9000, "\u{10F0}"), (8000, "\u{10EF}"), (7000, "\u{10F4}"),
    (6000, "\u{10EE}"), (5000, "\u{10ED}"), (4000, "\u{10EC}"), (3000, "\u{10EB}"),
    (2000, "\u{10EA}"), (1000, "\u{10E9}"), (900, "\u{10E8}"), (800, "\u{10E7}"),
    (700, "\u{10E6}"), (600, "\u{10E5}"), (500, "\u{10E4}"), (400, "\u{10F3}"),
    (300, "\u{10E2}"), (200, "\u{10E1}"), (100, "\u{10E0}"), (90, "\u{10DF}"),
    (80, "\u{10DE}"), (70, "\u{10DD}"), (60, "\u{10F2}"), (50, "\u{10DC}"),
    (40, "\u{10DB}"), (30, "\u{10DA}"), (20, "\u{10D9}"), (10, "\u{10D8}"),
    (9, "\u{10D7}"), (8, "\u{10F1}"), (7, "\u{10D6}"), (6, "\u{10D5}"),
    (5, "\u{10D4}"), (4, "\u{10D3}"), (3, "\u{10D2}"), (2, "\u{10D1}"),
    (1, "\u{10D0}"),
];

const HEBREW_ADDITIVE_SYMBOLS: &[(i32, &str)] = &[
    (10000, "\u{5D9}\u{5F3}"), (9000, "\u{5D8}\u{5F3}"), (8000, "\u{5D7}\u{5F3}"),
    (7000, "\u{5D6}\u{5F3}"), (6000, "\u{5D5}\u{5F3}"), (5000, "\u{5D4}\u{5F3}"),
    (4000, "\u{5D3}\u{5F3}"), (3000, "\u{5D2}\u{5F3}"), (2000, "\u{5D1}\u{5F3}"),
    (1000, "\u{5D0}\u{5F3}"), (400, "\u{5EA}"), (300, "\u{5E9}"),
    (200, "\u{5E8}"), (100, "\u{5E7}"), (90, "\u{5E6}"), (80, "\u{5E4}"),
    (70, "\u{5E2}"), (60, "\u{5E1}"), (50, "\u{5E0}"), (40, "\u{5DE}"),
    (30, "\u{5DC}"), (20, "\u{5DB}"), (19, "\u{5D9}\u{5D8}"),
    (18, "\u{5D9}\u{5D7}"), (17, "\u{5D9}\u{5D6}"), (16, "\u{5D8}\u{5D6}"),
    (15, "\u{5D8}\u{5D5}"), (10, "\u{5D9}"), (9, "\u{5D8}"), (8, "\u{5D7}"),
    (7, "\u{5D6}"), (6, "\u{5D5}"), (5, "\u{5D4}"), (4, "\u{5D3}"),
    (3, "\u{5D2}"), (2, "\u{5D1}"), (1, "\u{5D0}"),
];





fn nko_ordinal_counter_representation(value: i32) -> String {
    const DIGITS: [&str; 10] = [
        "\u{7C0}", "\u{7C1}", "\u{7C2}", "\u{7C3}", "\u{7C4}",
        "\u{7C5}", "\u{7C6}", "\u{7C7}", "\u{7C8}", "\u{7C9}",
    ];
    let mut representation = decimal_digit_counter_representation(value, &DIGITS);
    representation.push(if (value as i64).abs() % 10 == 1 {
        '\u{0307}'
    } else {
        '\u{0323}'
    });
    representation
}

struct ChineseCounterStyle {
    digits: [&'static str; 10],
    ten: &'static str,
    hundred: &'static str,
    thousand: &'static str,
    ten_thousand: &'static str,
    hundred_million: &'static str,
    trillion: &'static str,
    negative: &'static str,
    informal: bool,
}

fn chinese_group_representation(group: i64, style: &ChineseCounterStyle) -> String {
    let mut representation = String::new();
    let mut previous_place = None;
    for (place, marker) in [
        (1000, style.thousand),
        (100, style.hundred),
        (10, style.ten),
        (1, ""),
    ] {
        let digit = (group / place) % 10;
        if digit == 0 {
            continue;
        }
        if previous_place.is_some_and(|previous| previous / place > 10) {
            representation.push_str(style.digits[0]);
        }
        let omit_leading_one = style.informal && (10..=19).contains(&group) && place == 10 && digit == 1;
        if !omit_leading_one {
            representation.push_str(style.digits[digit as usize]);
        }
        representation.push_str(marker);
        previous_place = Some(place);
    }
    representation
}

fn chinese_counter_representation(value: i32, style: &ChineseCounterStyle) -> String {
    if value == 0 {
        return style.digits[0].to_string();
    }
    let mut magnitude = (value as i64).abs();
    let mut groups = Vec::new();
    while magnitude > 0 {
        groups.push(magnitude % 10000);
        magnitude /= 10000;
    }
    let group_markers = [
        "",
        style.ten_thousand,
        style.hundred_million,
        style.trillion,
    ];
    let mut representation = String::new();
    let mut previous_group_index = None;
    for index in (0..groups.len()).rev() {
        let group = groups[index];
        if group == 0 {
            continue;
        }
        if previous_group_index.is_some_and(|previous| previous - index > 1 || group < 1000) {
            representation.push_str(style.digits[0]);
        }
        representation.push_str(&chinese_group_representation(group, style));
        representation.push_str(group_markers[index]);
        previous_group_index = Some(index);
    }
    if value < 0 {
        format!("{}{}", style.negative, representation)
    } else {
        representation
    }
}

const SIMP_CHINESE_INFORMAL_COUNTER_STYLE: ChineseCounterStyle = ChineseCounterStyle {
    digits: ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
    ten: "十",
    hundred: "百",
    thousand: "千",
    ten_thousand: "万",
    hundred_million: "亿",
    trillion: "万亿",
    negative: "负",
    informal: true,
};

const SIMP_CHINESE_FORMAL_COUNTER_STYLE: ChineseCounterStyle = ChineseCounterStyle {
    digits: ["零", "壹", "贰", "叁", "肆", "伍", "陆", "柒", "捌", "玖"],
    ten: "拾",
    hundred: "佰",
    thousand: "仟",
    ten_thousand: "万",
    hundred_million: "亿",
    trillion: "万亿",
    negative: "负",
    informal: false,
};

const TRAD_CHINESE_INFORMAL_COUNTER_STYLE: ChineseCounterStyle = ChineseCounterStyle {
    ten_thousand: "萬",
    hundred_million: "億",
    trillion: "兆",
    negative: "負",
    ..SIMP_CHINESE_INFORMAL_COUNTER_STYLE
};

const TRAD_CHINESE_FORMAL_COUNTER_STYLE: ChineseCounterStyle = ChineseCounterStyle {
    digits: ["零", "壹", "貳", "參", "肆", "伍", "陸", "柒", "捌", "玖"],
    ten: "拾",
    hundred: "佰",
    thousand: "仟",
    ten_thousand: "萬",
    hundred_million: "億",
    trillion: "兆",
    negative: "負",
    informal: false,
};

fn predefined_chinese_counter_style(name: &style::Atom) -> Option<&'static ChineseCounterStyle> {
    match *name {
        atom!("simp-chinese") | atom!("simp-chinese-informal") => Some(&SIMP_CHINESE_INFORMAL_COUNTER_STYLE),
        atom!("simp-chinese-formal") => Some(&SIMP_CHINESE_FORMAL_COUNTER_STYLE),
        atom!("trad-chinese") | atom!("trad-chinese-informal") | atom!("cjk-ideographic") => {
            Some(&TRAD_CHINESE_INFORMAL_COUNTER_STYLE)
        },
        atom!("trad-chinese-formal") => Some(&TRAD_CHINESE_FORMAL_COUNTER_STYLE),
        _ => None,
    }
}

struct CjkLimitedCounterStyle {
    digits: [&'static str; 10],
    ten: &'static str,
    hundred: &'static str,
    thousand: &'static str,
    negative: &'static str,
    omit_leading_one: bool,
}

fn cjk_limited_counter_representation(value: i32, style: &CjkLimitedCounterStyle) -> String {
    let value64 = value as i64;
    if !(-9999..=9999).contains(&value64) {
        return cjk_decimal_counter_fallback(value);
    }
    if value == 0 {
        return style.digits[0].to_string();
    }

    let magnitude = value64.abs();
    let mut representation = String::new();
    for (place, marker) in [
        (1000, style.thousand),
        (100, style.hundred),
        (10, style.ten),
    ] {
        let digit = (magnitude / place) % 10;
        if digit != 0 {
            if digit != 1 || !style.omit_leading_one {
                representation.push_str(style.digits[digit as usize]);
            }
            representation.push_str(marker);
        }
    }
    let ones = magnitude % 10;
    if ones != 0 {
        representation.push_str(style.digits[ones as usize]);
    }
    if value < 0 {
        format!("{}{}", style.negative, representation)
    } else {
        representation
    }
}

const JAPANESE_INFORMAL_COUNTER_STYLE: CjkLimitedCounterStyle = CjkLimitedCounterStyle {
    digits: ["〇", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
    ten: "十",
    hundred: "百",
    thousand: "千",
    negative: "マイナス",
    omit_leading_one: true,
};

const JAPANESE_FORMAL_COUNTER_STYLE: CjkLimitedCounterStyle = CjkLimitedCounterStyle {
    digits: ["零", "壱", "弐", "参", "四", "伍", "六", "七", "八", "九"],
    ten: "拾",
    hundred: "百",
    thousand: "阡",
    negative: "マイナス",
    omit_leading_one: false,
};

const KOREAN_HANGUL_COUNTER_STYLE: CjkLimitedCounterStyle = CjkLimitedCounterStyle {
    digits: ["영", "일", "이", "삼", "사", "오", "육", "칠", "팔", "구"],
    ten: "십",
    hundred: "백",
    thousand: "천",
    negative: "마이너스 ",
    omit_leading_one: false,
};

const KOREAN_HANJA_INFORMAL_COUNTER_STYLE: CjkLimitedCounterStyle = CjkLimitedCounterStyle {
    digits: ["零", "一", "二", "三", "四", "五", "六", "七", "八", "九"],
    ten: "十",
    hundred: "百",
    thousand: "千",
    negative: "마이너스 ",
    omit_leading_one: true,
};

const KOREAN_HANJA_FORMAL_COUNTER_STYLE: CjkLimitedCounterStyle = CjkLimitedCounterStyle {
    digits: ["零", "壹", "貳", "參", "四", "五", "六", "七", "八", "九"],
    ten: "拾",
    hundred: "百",
    thousand: "仟",
    negative: "마이너스 ",
    omit_leading_one: false,
};

fn predefined_cjk_limited_counter_style(name: &style::Atom) -> Option<&'static CjkLimitedCounterStyle> {
    match *name {
        atom!("japanese") | atom!("japanese-informal") => Some(&JAPANESE_INFORMAL_COUNTER_STYLE),
        atom!("japanese-formal") => Some(&JAPANESE_FORMAL_COUNTER_STYLE),
        atom!("korean-hangul") | atom!("korean-hangul-formal") => Some(&KOREAN_HANGUL_COUNTER_STYLE),
        atom!("korean-hanja") | atom!("korean-hanja-informal") => Some(&KOREAN_HANJA_INFORMAL_COUNTER_STYLE),
        atom!("korean-hanja-formal") => Some(&KOREAN_HANJA_FORMAL_COUNTER_STYLE),
        _ => None,
    }
}

fn ethiopic_numeric_counter_representation(value: i32) -> String {
    const UNITS: [&str; 10] = [
        "", "\u{1369}", "\u{136A}", "\u{136B}", "\u{136C}",
        "\u{136D}", "\u{136E}", "\u{136F}", "\u{1370}", "\u{1371}",
    ];
    const TENS: [&str; 10] = [
        "", "\u{1372}", "\u{1373}", "\u{1374}", "\u{1375}",
        "\u{1376}", "\u{1377}", "\u{1378}", "\u{1379}", "\u{137A}",
    ];
    if value <= 0 {
        return value.to_string();
    }
    if value == 1 {
        return "\u{1369}".to_string();
    }

    let mut remainder = value;
    let mut groups = Vec::new();
    while remainder > 0 {
        groups.push(remainder % 100);
        remainder /= 100;
    }
    let most_significant_index = groups.len() - 1;
    let mut representations = vec![String::new(); groups.len()];
    for (index, &group) in groups.iter().enumerate() {
        let remove_digits = group == 0 ||
            (index == most_significant_index && group == 1) ||
            (index % 2 == 1 && group == 1);
        if !remove_digits {
            let units = (group % 10) as usize;
            let tens = (group / 10) as usize;
            representations[index].push_str(TENS[tens]);
            representations[index].push_str(UNITS[units]);
        }
        if index % 2 == 1 {
            if group != 0 {
                representations[index].push('\u{137B}');
            }
        } else if index != 0 {
            representations[index].push('\u{137C}');
        }
    }
    representations.iter().rev().map(String::as_str).collect()
}

fn predefined_additive_counter_style(
    name: &style::Atom,
) -> Option<(&'static [(i32, &'static str)], i32)> {
    match *name {
        atom!("armenian") | atom!("upper-armenian") => Some((ARMENIAN_ADDITIVE_SYMBOLS, 9999)),
        atom!("lower-armenian") => Some((LOWER_ARMENIAN_ADDITIVE_SYMBOLS, 9999)),
        atom!("georgian") => Some((GEORGIAN_ADDITIVE_SYMBOLS, 19999)),
        atom!("hebrew") => Some((HEBREW_ADDITIVE_SYMBOLS, 10999)),
        _ => None,
    }
}

fn cjk_decimal_counter_fallback(value: i32) -> String {
    if value < 0 {
        value.to_string()
    } else {
        decimal_digit_counter_representation(
            value,
            &predefined_decimal_digits(&atom!("cjk-decimal")).expect("cjk-decimal digits"),
        )
    }
}

/// <https://drafts.csswg.org/css-counter-styles-3/#generate-a-counter>
pub(crate) fn generate_counter_representation(
    context: &LayoutContext,
    node: ServoLayoutNode<'_>,
    counter_style: &CounterStyle,
    value: i32,
    is_ltr: bool,
) -> String {
    if let CounterStyle::Name(name) = counter_style &&
        let Some(rule) = lookup_counter_style_rule(context, node, &name.0)
    {
        return generate_custom_counter_representation(context, node, &rule, value, 0, is_ltr);
    }
    generate_predefined_counter_representation(counter_style, value, is_ltr)
}

fn generate_predefined_counter_representation(
    counter_style: &CounterStyle,
    value: i32,
    is_ltr: bool,
) -> String {
    if let CounterStyle::Name(name) = counter_style {
        if name.0 == atom!("decimal") {
            return value.to_string();
        }
        if name.0 == atom!("decimal-leading-zero") {
            let sign = if value < 0 { "-" } else { "" };
            let digits = (value as i64).abs().to_string();
            let padding = 2usize.saturating_sub(digits.len() + sign.len());
            return format!("{sign}{}{}", "0".repeat(padding), digits);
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
        if name.0 == atom!("nko-ordinal") {
            return nko_ordinal_counter_representation(value);
        }
        if let Some(style) = predefined_chinese_counter_style(&name.0) {
            return chinese_counter_representation(value, style);
        }
        if let Some(style) = predefined_cjk_limited_counter_style(&name.0) {
            return cjk_limited_counter_representation(value, style);
        }
        if name.0 == atom!("ethiopic-numeric") {
            return ethiopic_numeric_counter_representation(value);
        }
        if let Some((symbols, max_value)) = predefined_additive_counter_style(&name.0) {
            return additive_str_counter_representation(value, symbols, max_value);
        }
        if let Some(symbols) = predefined_alphabetic_symbols(&name.0) {
            return alphabetic_str_counter_representation(value, symbols);
        }
        if name.0 == atom!("cjk-earthly-branch") {
            return fixed_str_counter_representation(
                value,
                &["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"],
                cjk_decimal_counter_fallback,
            );
        }
        if name.0 == atom!("cjk-heavenly-stem") {
            return fixed_str_counter_representation(
                value,
                &["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"],
                cjk_decimal_counter_fallback,
            );
        }
        if let Some(digits) = predefined_decimal_digits(&name.0) {
            if name.0 == atom!("cjk-decimal") && value < 0 {
                return value.to_string();
            }
            return decimal_digit_counter_representation(value, &digits);
        }
    }
    // Unknown counter-style names fall back to decimal. At this point the
    // remaining recognized names are symbolic bullet styles whose representation
    // intentionally does not depend on the counter value.
    if let CounterStyle::Name(name) = counter_style &&
        !matches!(
            name.0,
            atom!("disc") |
                atom!("circle") |
                atom!("square") |
                atom!("disclosure-open") |
                atom!("disclosure-closed")
        )
    {
        return value.to_string();
    }
    match counter_style {
        CounterStyle::None | CounterStyle::String(_) => unreachable!("Invalid counter style"),
        CounterStyle::Name(name) => match name.0 {
            atom!("disc") => "\u{2022}",            /* "•" */
            atom!("circle") => "\u{25E6}",          /* "◦" */
            atom!("square") => "\u{25AA}",          /* "▪" */
            atom!("disclosure-open") => "\u{25BE}", /* "▾" */
            atom!("disclosure-closed") if is_ltr => "\u{25B8}", /* "▸" */
            atom!("disclosure-closed") => "\u{25C2}", /* "◂" */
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
            atom!("korean-hanja") |
            atom!("korean-hanja-informal") |
            atom!("korean-hanja-formal") |
            atom!("japanese-formal") |
            atom!("simp-chinese-informal") |
            atom!("simp-chinese-formal") |
            atom!("trad-chinese") |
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
    node: ServoLayoutNode<'_>,
    list_style_type: &ListStyleType,
    counter_value: i32,
    is_ltr: bool,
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
            atom!("japanese") |
            atom!("japanese-informal") |
            atom!("japanese-formal") |
            atom!("simp-chinese") |
            atom!("simp-chinese-informal") |
            atom!("simp-chinese-formal") |
            atom!("trad-chinese") |
            atom!("trad-chinese-informal") |
            atom!("trad-chinese-formal") |
            atom!("cjk-ideographic") => "\u{3001}", /* "、" */
            atom!("korean-hangul") |
            atom!("korean-hangul-formal") |
            atom!("korean-hanja") |
            atom!("korean-hanja-informal") |
            atom!("korean-hanja-formal") => ", ",
            atom!("ethiopic-numeric") => "/ ",
            atom!("nko-ordinal") => " - ",
            _ => ". ",
        },
        CounterStyle::Symbols { .. } => " ",
    };
    if let CounterStyle::Name(name) = &list_style_type.0 &&
        let Some(rule) = lookup_counter_style_rule(context, node, &name.0)
    {
        return Some(
            generate_custom_counter_representation_parts(
                context,
                node,
                &rule,
                counter_value,
                0,
                is_ltr,
            )
            .marker_text(suffix),
        );
    }
    Some(format!(
        "{}{}",
        generate_counter_representation(context, node, &list_style_type.0, counter_value, is_ltr),
        suffix
    ))
}
