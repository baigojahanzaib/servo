/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Values for CSS Box Alignment properties
//!
//! https://drafts.csswg.org/css-align/

use crate::derives::*;
use crate::typed_om::ToTyped;
use crate::values::computed::{Context, ToComputedValue};
use crate::values::resolved::{Context as ResolvedContext, ToResolvedValue};
use crate::values::specified;
use std::fmt::{self, Write};
use style_traits::{CssWriter, ToCss};

pub use super::specified::{ItemPlacement, SelfAlignment};

/// The computed value shared by the `align-content` and `justify-content`
/// properties. This is representationally identical to the specified value,
/// but uses the canonical `flow-start`/`flow-end` computed serialization for
/// the legacy `flex-start`/`flex-end` aliases.
#[derive(
    Clone,
    Copy,
    Debug,
    Deserialize,
    Eq,
    MallocSizeOf,
    PartialEq,
    Serialize,
    ToShmem,
)]
#[repr(transparent)]
pub struct ContentDistribution(specified::ContentDistribution);

impl ContentDistribution {
    /// The initial value `normal`.
    #[inline]
    pub fn normal() -> Self {
        Self(specified::ContentDistribution::normal())
    }

    /// The primary alignment flags.
    #[inline]
    pub fn primary(self) -> specified::align::AlignFlags {
        self.0.primary()
    }

    /// Whether this value is a baseline position.
    #[inline]
    pub fn is_baseline_position(&self) -> bool {
        self.0.is_baseline_position()
    }
}

impl ToCss for ContentDistribution {
    fn to_css<W>(&self, dest: &mut CssWriter<W>) -> fmt::Result
    where
        W: Write,
    {
        self.primary().to_computed_css(dest)
    }
}

impl ToComputedValue for specified::ContentDistribution {
    type ComputedValue = ContentDistribution;

    #[inline]
    fn to_computed_value(&self, _context: &Context) -> ContentDistribution {
        use crate::values::specified::align::AlignFlags;
        let primary = self.primary();
        let value = match primary.value() {
            AlignFlags::FLOW_START => primary.with_value(AlignFlags::FLEX_START),
            AlignFlags::FLOW_END => primary.with_value(AlignFlags::FLEX_END),
            _ => primary,
        };
        ContentDistribution(specified::ContentDistribution::new(value))
    }

    #[inline]
    fn from_computed_value(computed: &ContentDistribution) -> Self {
        computed.0
    }
}

impl ToResolvedValue for ContentDistribution {
    type ResolvedValue = Self;

    #[inline]
    fn to_resolved_value(self, _context: &ResolvedContext) -> Self {
        self
    }

    #[inline]
    fn from_resolved_value(resolved: Self) -> Self {
        resolved
    }
}

impl ToTyped for ContentDistribution {}

/// The computed value for the `justify-items` property.
///
/// Need to carry around both the specified and computed value to handle the
/// special legacy keyword without destroying style sharing.
///
/// In particular, `justify-items` is a reset property, so we ought to be able
/// to share its computed representation across elements as long as they match
/// the same rules. Except that it's not true if the specified value for
/// `justify-items` is `legacy` and the computed value of the parent has the
/// `legacy` modifier.
///
/// So instead of computing `legacy` "normally" looking at get_parent_position(),
/// marking it as uncacheable, we carry the specified value around and handle
/// the special case in `StyleAdjuster` instead, only when the result of the
/// computation would vary.
///
/// Note that we also need to special-case this property in matching.rs, in
/// order to properly handle changes to the legacy keyword... This all kinda
/// sucks :(.
///
/// See the discussion in https://bugzil.la/1384542.
#[derive(Clone, Copy, Debug, Eq, MallocSizeOf, PartialEq, ToCss, ToResolvedValue, ToTyped)]
#[repr(C)]
#[typed(todo_derive_fields)]
pub struct ComputedJustifyItems {
    /// The specified value for the property. Can contain the bare `legacy`
    /// keyword.
    #[css(skip)]
    pub specified: specified::JustifyItems,
    /// The computed value for the property. Cannot contain the bare `legacy`
    /// keyword, but note that it could contain it in combination with other
    /// keywords like `left`, `right` or `center`.
    pub computed: specified::JustifyItems,
}

pub use self::ComputedJustifyItems as JustifyItems;

impl JustifyItems {
    /// Returns the `legacy` value.
    pub fn legacy() -> Self {
        Self {
            specified: specified::JustifyItems::legacy(),
            computed: specified::JustifyItems::normal(),
        }
    }
}

impl ToComputedValue for specified::JustifyItems {
    type ComputedValue = JustifyItems;

    /// <https://drafts.csswg.org/css-align/#valdef-justify-items-legacy>
    fn to_computed_value(&self, _context: &Context) -> JustifyItems {
        use crate::values::specified::align;
        let specified = *self;
        let computed = if (self.0).0 != align::AlignFlags::LEGACY {
            *self
        } else {
            // If the inherited value of `justify-items` includes the
            // `legacy` keyword, `legacy` computes to the inherited value, but
            // we assume it computes to `normal`, and handle that special-case
            // in StyleAdjuster.
            Self::normal()
        };

        JustifyItems {
            specified,
            computed,
        }
    }

    #[inline]
    fn from_computed_value(computed: &JustifyItems) -> Self {
        // When un-computing, the value that matters is the actually computed one.
        computed.computed
    }
}
