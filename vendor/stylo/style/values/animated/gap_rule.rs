/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Animation implementation for the css-gaps-1 gap-rule list values and
//! inset values, following
//! <https://drafts.csswg.org/css-gaps-1/#interpolation-of-list-values>.

use super::{Animate, Context, Procedure, ToAnimatedValue, ToAnimatedZero};
use crate::values::computed::column::{
    GapRuleColorList, GapRuleInsetValue, GapRuleWidthList,
};
use crate::values::computed::length::LengthPercentage;
use crate::values::computed::PositiveInteger;
use crate::values::distance::{ComputeSquaredDistance, SquaredDistance};
use crate::values::generics::gap_rule::{
    GenericGapList, GenericGapListItem, GenericGapRepeatCount, GenericGapRuleInsetValue,
};
use app_units::Au;

fn discrete<T: Clone>(from: &T, to: &T, procedure: Procedure) -> Result<T, ()> {
    if let Procedure::Interpolate { progress } = procedure {
        Ok(if progress < 0.5 {
            from.clone()
        } else {
            to.clone()
        })
    } else {
        Ok(to.clone())
    }
}

fn gcd(mut a: usize, mut b: usize) -> usize {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a.max(1)
}

/// A gap-rule list decomposed for interpolation: the leading values before
/// the auto-repeater (integer repeaters expanded), the auto-repeater's
/// values if present, and the trailing values after it.
struct Segments<T> {
    leading: Vec<T>,
    auto_values: Option<Vec<T>>,
    trailing: Vec<T>,
}

fn segments<T: Clone>(list: &GenericGapList<T, PositiveInteger>) -> Segments<T> {
    let mut leading = Vec::new();
    let mut trailing = Vec::new();
    let mut auto_values = None;
    for item in list.0.iter() {
        let target = if auto_values.is_some() {
            &mut trailing
        } else {
            &mut leading
        };
        match item {
            GenericGapListItem::Simple(value) => target.push(value.clone()),
            GenericGapListItem::Repeat { count, values } => match count {
                GenericGapRepeatCount::Auto => {
                    auto_values = Some(values.iter().cloned().collect());
                },
                GenericGapRepeatCount::Count(count) => {
                    for _ in 0..count.0 {
                        target.extend(values.iter().cloned());
                    }
                },
            },
        }
    }
    Segments {
        leading,
        auto_values,
        trailing,
    }
}

fn animate_value_list<T, F>(
    from: &[T],
    to: &[T],
    procedure: Procedure,
    animate_item: &F,
) -> Result<Vec<T>, ()>
where
    T: Clone,
    F: Fn(&T, &T, Procedure) -> Result<T, ()>,
{
    if from.is_empty() || to.is_empty() {
        return Err(());
    }
    let len = from.len() * to.len() / gcd(from.len(), to.len());
    if len > 4096 {
        return Err(());
    }
    let mut result = Vec::with_capacity(len);
    for i in 0..len {
        result.push(animate_item(&from[i % from.len()], &to[i % to.len()], procedure)?);
    }
    Ok(result)
}

fn simple_list<T>(values: Vec<T>) -> GenericGapList<T, PositiveInteger> {
    GenericGapList(
        values
            .into_iter()
            .map(GenericGapListItem::Simple)
            .collect::<Vec<_>>()
            .into(),
    )
}

/// The css-gaps-1 list interpolation algorithm: expand integer repeaters,
/// interpolate as a repeatable list, and fall back to discrete animation
/// when auto-repeaters are not structurally aligned.
fn animate_gap_list<T, F>(
    from: &GenericGapList<T, PositiveInteger>,
    to: &GenericGapList<T, PositiveInteger>,
    procedure: Procedure,
    animate_item: F,
) -> Result<GenericGapList<T, PositiveInteger>, ()>
where
    T: Clone,
    F: Fn(&T, &T, Procedure) -> Result<T, ()>,
{
    // The expansion step of the css-gaps-1 interpolation algorithm must live
    // here, not only in ToAnimatedValue: servo's transition pipeline calls
    // Animate::animate directly on computed values.
    let from = &mut expanded_for_animation(from.clone());
    let to = &mut expanded_for_animation(to.clone());
    let from_segments = segments(from);
    let to_segments = segments(to);
    if from_segments.auto_values.is_some() || to_segments.auto_values.is_some() {
        let (from_auto, to_auto) = match (&from_segments.auto_values, &to_segments.auto_values) {
            (Some(from_auto), Some(to_auto)) => (from_auto, to_auto),
            _ => return discrete(from, to, procedure),
        };
        if from_segments.leading.len() != to_segments.leading.len() ||
            from_segments.trailing.len() != to_segments.trailing.len()
        {
            return discrete(from, to, procedure);
        }
        let mut items: Vec<GenericGapListItem<T, PositiveInteger>> = Vec::new();
        for (from_value, to_value) in
            from_segments.leading.iter().zip(to_segments.leading.iter())
        {
            items.push(GenericGapListItem::Simple(animate_item(
                from_value, to_value, procedure,
            )?));
        }
        let auto_values = animate_value_list(from_auto, to_auto, procedure, &animate_item)?;
        items.push(GenericGapListItem::Repeat {
            count: GenericGapRepeatCount::Auto,
            values: auto_values.into(),
        });
        for (from_value, to_value) in
            from_segments.trailing.iter().zip(to_segments.trailing.iter())
        {
            items.push(GenericGapListItem::Simple(animate_item(
                from_value, to_value, procedure,
            )?));
        }
        return Ok(GenericGapList(items.into()));
    }
    animate_value_list(&from_segments.leading, &to_segments.leading, procedure, &animate_item)
        .map(simple_list)
        .or_else(|_| discrete(from, to, procedure))
}

fn animate_width(from: &Au, to: &Au, procedure: Procedure) -> Result<Au, ()> {
    let (from_weight, to_weight) = procedure.weights();
    let px = from.to_f32_px() as f64 * from_weight + to.to_f32_px() as f64 * to_weight;
    // Widths snap as border widths: to whole pixels, with exact halves
    // rounding down, and negative widths are invalid.
    let px = px.max(0.0);
    let floor = px.floor();
    let snapped = if px - floor > 0.5 { floor + 1.0 } else { floor };
    Ok(Au::from_f32_px(snapped as f32))
}


/// Expand any integer repeaters in a list entering the animation pipeline,
/// per the expansion step of the css-gaps-1 interpolation algorithm. The
/// animated representation only carries simple values and auto-repeaters.
fn expanded_for_animation<T: Clone>(
    list: GenericGapList<T, PositiveInteger>,
) -> GenericGapList<T, PositiveInteger> {
    if !list.0.iter().any(|item| {
        matches!(
            item,
            GenericGapListItem::Repeat {
                count: GenericGapRepeatCount::Count(_),
                ..
            }
        )
    }) {
        return list;
    }
    let mut items = Vec::new();
    for item in list.0.iter() {
        match item {
            GenericGapListItem::Simple(value) => {
                items.push(GenericGapListItem::Simple(value.clone()));
            },
            GenericGapListItem::Repeat { count, values } => match count {
                GenericGapRepeatCount::Auto => {
                    items.push(item.clone());
                },
                GenericGapRepeatCount::Count(count) => {
                    for _ in 0..count.0 {
                        items.extend(values.iter().cloned().map(GenericGapListItem::Simple));
                    }
                },
            },
        }
    }
    GenericGapList(items.into())
}

impl Animate for GapRuleWidthList {
    fn animate(&self, other: &Self, procedure: Procedure) -> Result<Self, ()> {
        animate_gap_list(self, other, procedure, animate_width)
    }
}

impl ComputeSquaredDistance for GapRuleWidthList {
    fn compute_squared_distance(&self, _other: &Self) -> Result<SquaredDistance, ()> {
        Err(())
    }
}

impl ToAnimatedZero for GapRuleWidthList {
    fn to_animated_zero(&self) -> Result<Self, ()> {
        Err(())
    }
}

impl ToAnimatedValue for GapRuleWidthList {
    type AnimatedValue = Self;

    fn to_animated_value(self, _context: &Context) -> Self::AnimatedValue {
        expanded_for_animation(self)
    }

    fn from_animated_value(animated: Self::AnimatedValue) -> Self {
        animated
    }
}

impl Animate for GapRuleColorList {
    fn animate(&self, other: &Self, procedure: Procedure) -> Result<Self, ()> {
        animate_gap_list(self, other, procedure, |from, to, procedure| {
            from.animate(to, procedure)
        })
    }
}

impl ComputeSquaredDistance for GapRuleColorList {
    fn compute_squared_distance(&self, _other: &Self) -> Result<SquaredDistance, ()> {
        Err(())
    }
}

impl ToAnimatedZero for GapRuleColorList {
    fn to_animated_zero(&self) -> Result<Self, ()> {
        Err(())
    }
}

impl ToAnimatedValue for GapRuleColorList {
    type AnimatedValue = Self;

    fn to_animated_value(self, _context: &Context) -> Self::AnimatedValue {
        expanded_for_animation(self)
    }

    fn from_animated_value(animated: Self::AnimatedValue) -> Self {
        animated
    }
}

fn animate_inset(
    from: &GapRuleInsetValue,
    to: &GapRuleInsetValue,
    procedure: Procedure,
) -> Result<GapRuleInsetValue, ()> {
    match (from, to) {
        (
            GenericGapRuleInsetValue::LengthPercentage(from),
            GenericGapRuleInsetValue::LengthPercentage(to),
        ) => LengthPercentage::animate(from, to, procedure)
            .map(GenericGapRuleInsetValue::LengthPercentage),
        _ => discrete(from, to, procedure),
    }
}

impl Animate for GapRuleInsetValue {
    fn animate(&self, other: &Self, procedure: Procedure) -> Result<Self, ()> {
        animate_inset(self, other, procedure)
    }
}

impl ComputeSquaredDistance for GapRuleInsetValue {
    fn compute_squared_distance(&self, other: &Self) -> Result<SquaredDistance, ()> {
        match (self, other) {
            (
                GenericGapRuleInsetValue::LengthPercentage(from),
                GenericGapRuleInsetValue::LengthPercentage(to),
            ) => from.compute_squared_distance(to),
            _ => Err(()),
        }
    }
}

impl ToAnimatedZero for GapRuleInsetValue {
    fn to_animated_zero(&self) -> Result<Self, ()> {
        match self {
            GenericGapRuleInsetValue::LengthPercentage(length) => {
                Ok(GenericGapRuleInsetValue::LengthPercentage(
                    length.to_animated_zero()?,
                ))
            },
            _ => Err(()),
        }
    }
}

impl ToAnimatedValue for GapRuleInsetValue {
    type AnimatedValue = Self;

    fn to_animated_value(self, _context: &Context) -> Self::AnimatedValue {
        self
    }

    fn from_animated_value(animated: Self::AnimatedValue) -> Self {
        animated
    }
}
