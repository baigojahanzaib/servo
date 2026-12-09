/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Specified types for the column properties.

use crate::derives::*;
use crate::values::generics::column::GenericColumnCount;
use crate::values::specified::PositiveInteger;

/// A specified type for `column-count` values.
pub type ColumnCount = GenericColumnCount<PositiveInteger>;

/// https://drafts.csswg.org/css-multicol/#propdef-column-fill
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    FromPrimitive,
    Hash,
    MallocSizeOf,
    Parse,
    PartialEq,
    Serialize,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
pub enum ColumnFill {
    Balance,
    Auto,
}

/// https://drafts.csswg.org/css-multicol/#propdef-column-span
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    FromPrimitive,
    Hash,
    MallocSizeOf,
    Parse,
    PartialEq,
    Serialize,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
pub enum ColumnSpan {
    None,
    All,
}

/// A specified value for the `column-rule-width` / `row-rule-width` list.
pub type GapRuleWidthList = crate::values::generics::gap_rule::GenericGapList<crate::values::specified::border::LineWidth, crate::values::specified::PositiveInteger>;

/// A specified value for the `column-rule-style` / `row-rule-style` list.
pub type GapRuleStyleList = crate::values::generics::gap_rule::GenericGapList<crate::values::specified::border::BorderStyle, crate::values::specified::PositiveInteger>;

/// A specified value for the `column-rule-color` / `row-rule-color` list.
pub type GapRuleColorList = crate::values::generics::gap_rule::GenericGapList<crate::values::specified::Color, crate::values::specified::PositiveInteger>;

/// The specified `<inset-value>` type for gap-rule insets.
pub type GapRuleInsetValue = crate::values::generics::gap_rule::GenericGapRuleInsetValue<
    crate::values::specified::length::LengthPercentage,
>;

/// Whether gap decorations are interrupted where items cross the gap
/// (`rule-break` and per-axis variants).
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    FromPrimitive,
    Hash,
    MallocSizeOf,
    Parse,
    PartialEq,
    Serialize,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
pub enum GapRuleBreak {
    None,
    Normal,
    Intersection,
}

/// Which decorations paint when both axes cross (`rule-overlap`).
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    FromPrimitive,
    Hash,
    MallocSizeOf,
    Parse,
    PartialEq,
    Serialize,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
pub enum GapRuleOverlap {
    RowOverColumn,
    ColumnOverRow,
}

/// Which segments of a decoration are painted relative to items
/// (`rule-visibility-items` and per-axis variants).
#[allow(missing_docs)]
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    FromPrimitive,
    Hash,
    MallocSizeOf,
    Parse,
    PartialEq,
    Serialize,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(u8)]
pub enum GapRuleVisibilityItems {
    All,
    Around,
    Between,
    Normal,
}
