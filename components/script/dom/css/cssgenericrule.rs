/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::RefCell;

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::reflect_dom_object;
use style::shared_lock::{SharedRwLockReadGuard, ToCssWithGuard};
use style::stylesheets::{CssRule as StyleCssRule, CssRuleType};

use super::cssgroupingrule::CSSGroupingRule;
use super::cssrule::{CSSRule, SpecificCSSRule};
use super::cssstylesheet::CSSStyleSheet;
use crate::dom::bindings::codegen::Bindings::CSSGenericRuleBinding::CSSGenericRuleMethods;
use crate::dom::bindings::root::DomRoot;
use crate::dom::bindings::str::DOMString;
use crate::dom::window::Window;

/// Generic CSSOM wrapper for stylo rule types without a dedicated DOM class.
/// Carries the rule type and eagerly serialized cssText; re-serializes on update.
#[dom_struct]
pub(crate) struct CSSGenericRule {
    css_rule: CSSRule,
    rule_type: std::cell::Cell<u16>,
    css_text: RefCell<DOMString>,
}

impl CSSGenericRule {
    fn new_inherited(
        parent_rule: Option<&CSSGroupingRule>,
        parent_stylesheet: &CSSStyleSheet,
        rule_type: u16,
        css_text: DOMString,
    ) -> CSSGenericRule {
        CSSGenericRule {
            css_rule: CSSRule::new_inherited(parent_rule, parent_stylesheet),
            rule_type: std::cell::Cell::new(rule_type),
            css_text: RefCell::new(css_text),
        }
    }

    #[cfg_attr(crown, expect(crown::unrooted_must_root))]
    pub(crate) fn new(
        cx: &mut JSContext,
        window: &Window,
        parent_rule: Option<&CSSGroupingRule>,
        parent_stylesheet: &CSSStyleSheet,
        rule: &StyleCssRule,
    ) -> DomRoot<CSSGenericRule> {
        let guard = parent_stylesheet.shared_lock().read();
        let css_text: DOMString = rule.to_css_string(&guard).to_string().into();
        let rule_type = rule.rule_type() as u16;
        reflect_dom_object(
            cx,
            Box::new(CSSGenericRule::new_inherited(
                parent_rule,
                parent_stylesheet,
                rule_type,
                css_text,
            )),
            window,
        )
    }

    pub(crate) fn update_generic(&self, style_rule: &StyleCssRule, guard: &SharedRwLockReadGuard) {
        let css_text: DOMString = style_rule.to_css_string(guard).to_string().into();
        self.rule_type.set(style_rule.rule_type() as u16);
        *self.css_text.borrow_mut() = css_text;
    }
}

impl SpecificCSSRule for CSSGenericRule {
    fn ty(&self) -> CssRuleType {
        match self.rule_type.get() {
            9 => CssRuleType::Margin,
            11 => CssRuleType::CounterStyle,
            13 => CssRuleType::Document,
            19 => CssRuleType::FontPaletteValues,
            21 => CssRuleType::Scope,
            23 => CssRuleType::PositionTry,
            25 => CssRuleType::CustomMedia,
            26 => CssRuleType::AppearanceBase,
            27 => CssRuleType::ViewTransition,
            // Degrades to 0 in the CSSOM type getter for unknown values.
            _ => CssRuleType::ViewTransition,
        }
    }

    fn get_css(&self) -> DOMString {
        self.css_text.borrow().clone()
    }
}

impl CSSGenericRuleMethods<crate::DomTypeHolder> for CSSGenericRule {}
