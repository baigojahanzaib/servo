/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Computed types for the column properties.

use crate::values::computed::PositiveInteger;
use crate::values::generics::column::GenericColumnCount;
pub use crate::values::specified::column::{ColumnFill, ColumnSpan};

/// A computed type for `column-count` values.
pub type ColumnCount = GenericColumnCount<PositiveInteger>;

/// A computed value for the `column-rule-width` / `row-rule-width` list.
pub type GapRuleWidthList = crate::values::generics::gap_rule::GenericGapList<crate::values::computed::border::LineWidth, crate::values::computed::PositiveInteger>;

/// A computed value for the `column-rule-style` / `row-rule-style` list.
pub type GapRuleStyleList = crate::values::generics::gap_rule::GenericGapList<crate::values::computed::BorderStyle, crate::values::computed::PositiveInteger>;

/// A computed value for the `column-rule-color` / `row-rule-color` list.
pub type GapRuleColorList = crate::values::generics::gap_rule::GenericGapList<crate::values::computed::Color, crate::values::computed::PositiveInteger>;

/// A computed `<inset-value>` for gap-rule insets.
pub type GapRuleInsetValue = crate::values::generics::gap_rule::GenericGapRuleInsetValue<
    crate::values::computed::length::LengthPercentage,
>;

pub use crate::values::specified::column::{GapRuleBreak, GapRuleOverlap, GapRuleVisibilityItems};

/// Initial value helpers for the gap-rule list longhands.
pub fn initial_gap_rule_width_list() -> GapRuleWidthList {
    crate::values::generics::gap_rule::GenericGapList(
        vec![crate::values::generics::gap_rule::GenericGapListItem::Simple(
            app_units::Au::from_px(3),
        )]
        .into(),
    )
}

/// Initial `column-rule-style` / `row-rule-style`: a single `none`.
pub fn initial_gap_rule_style_list() -> GapRuleStyleList {
    crate::values::generics::gap_rule::GenericGapList(
        vec![crate::values::generics::gap_rule::GenericGapListItem::Simple(
            crate::values::computed::BorderStyle::None,
        )]
        .into(),
    )
}

/// Initial `column-rule-color` / `row-rule-color`: a single `currentcolor`.
pub fn initial_gap_rule_color_list() -> GapRuleColorList {
    crate::values::generics::gap_rule::GenericGapList(
        vec![crate::values::generics::gap_rule::GenericGapListItem::Simple(
            crate::values::computed::Color::currentcolor(),
        )]
        .into(),
    )
}
