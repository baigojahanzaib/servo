/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Generic types for the css-gaps-1 gap-decoration list values.
//!
//! The width/style/color longhands of gap rules are comma-separated lists
//! whose items are either single values or `repeat()` segments cycling
//! across the container's gaps.

use crate::derives::*;
use crate::parser::{Parse, ParserContext};
use cssparser::Parser;
use std::fmt::{self, Write};
use style_traits::{CssWriter, ParseError, ToCss};

/// The repeat count of a `repeat()` segment: either a positive integer or
/// the `auto` keyword (at most one auto-repeat per list).
#[derive(
    Clone,
    Debug,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(C, u8)]
pub enum GenericGapRepeatCount<I> {
    /// `auto`
    Auto,
    /// A positive integer repetition count.
    Count(I),
}

pub use self::GenericGapRepeatCount as GapRepeatCount;

/// One item of a gap-rule list: either a single value or a `repeat()`
/// segment expanding to a cycling sequence of values.
#[derive(
    Clone,
    Debug,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(C)]
pub enum GenericGapListItem<T, I> {
    /// A single value applying to one gap position.
    Simple(T),
    /// A `repeat(count, values)` segment.
    Repeat {
        /// How many times the sequence repeats (or `auto`).
        count: GenericGapRepeatCount<I>,
        /// The values cycled within each repetition.
        #[css(iterable)]
        values: crate::OwnedSlice<T>,
    },
}

pub use self::GenericGapListItem as GapListItem;

impl<T, I> ToCss for GenericGapListItem<T, I>
where
    T: ToCss,
    I: ToCss,
{
    fn to_css<W>(&self, dest: &mut CssWriter<W>) -> fmt::Result
    where
        W: fmt::Write,
    {
        match self {
            GenericGapListItem::Simple(value) => value.to_css(dest),
            GenericGapListItem::Repeat { count, values } => {
                dest.write_str("repeat(")?;
                count.to_css(dest)?;
                for value in values.iter() {
                    dest.write_str(", ")?;
                    value.to_css(dest)?;
                }
                dest.write_str(")")
            },
        }
    }
}

/// A comma-separated list of gap-rule values and repeat segments.
#[derive(
    Clone,
    Debug,
    Default,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[css(comma)]
#[repr(C)]
pub struct GenericGapList<T, I>(
    #[css(iterable)] pub crate::OwnedSlice<GenericGapListItem<T, I>>,
);

pub use self::GenericGapList as GapList;

impl<T, I> GenericGapList<T, I> {
    /// Whether the list contains an `auto` repeat segment.
    pub fn has_auto_repeat(&self) -> bool {
        self.0.iter().any(|item| {
            matches!(
                item,
                GenericGapListItem::Repeat {
                    count: GenericGapRepeatCount::Auto,
                    ..
                }
            )
        })
    }
}

/// The specified form of the repeat-count parameter.
pub type SpecifiedGapRepeatCount =
    GenericGapRepeatCount<crate::values::specified::PositiveInteger>;

impl<T> Parse for GenericGapList<T, crate::values::specified::PositiveInteger>
where
    T: Parse,
{
    fn parse(context: &ParserContext, input: &mut Parser) -> Result<Self, ParseError> {
        let mut items = Vec::new();
        let mut saw_auto = false;
        loop {
            let item = input.try_parse(|input| -> Result<_, ParseError> {
                if let Ok((count, values)) = input.try_parse(|input| {
                    input.expect_function_matching("repeat")?;
                    input.parse_nested_block(|input| {
                        let count = if input
                            .try_parse(|input| input.expect_ident_matching("auto"))
                            .is_ok()
                        {
                            GenericGapRepeatCount::Auto
                        } else {
                            GenericGapRepeatCount::Count(
                                crate::values::specified::PositiveInteger::parse(context, input)?,
                            )
                        };
                        input.expect_comma()?;
                        let mut values = Vec::new();
                        loop {
                            values.push(T::parse(context, input)?);
                            if input.try_parse(|input| input.expect_comma()).is_err() {
                                break;
                            }
                        }
                        Ok::<(GenericGapRepeatCount<_>, Vec<T>), ParseError>((count, values))
                    })
                }) {
                    let (count, values) = (count, values);
                    if values.is_empty() {
                        return Err(input.new_error_for_next_token());
                    }
                    if count == GenericGapRepeatCount::Auto {
                        if saw_auto {
                            return Err(input.new_error_for_next_token());
                        }
                        saw_auto = true;
                    }
                    Ok(GenericGapListItem::Repeat {
                        count,
                        values: values.into(),
                    })
                } else {
                    Ok(GenericGapListItem::Simple(T::parse(context, input)?))
                }
            })?;
            items.push(item);
            if input.try_parse(|input| input.expect_comma()).is_err() {
                break;
            }
        }
        if items.is_empty() {
            return Err(input.new_error_for_next_token());
        }
        Ok(GenericGapList(items.into()))
    }
}

/// The `<inset-value>` type for gap-rule insets: a length-percentage or the
/// `overlap-join` keyword extending the decoration into the junction.
#[allow(missing_docs)]
#[derive(
    Clone,
    Debug,
    MallocSizeOf,
    PartialEq,
    SpecifiedValueInfo,
    ToComputedValue,
    ToCss,
    ToResolvedValue,
    ToShmem,
    ToTyped,
)]
#[repr(C, u8)]
pub enum GenericGapRuleInsetValue<LP> {
    OverlapJoin,
    LengthPercentage(LP),
}


impl<LP> Parse for GenericGapRuleInsetValue<LP>
where
    LP: Parse,
{
    fn parse(context: &ParserContext, input: &mut Parser) -> Result<Self, ParseError> {
        if input
            .try_parse(|input| input.expect_ident_matching("overlap-join"))
            .is_ok()
        {
            return Ok(Self::OverlapJoin);
        }
        Ok(Self::LengthPercentage(LP::parse(context, input)?))
    }
}
