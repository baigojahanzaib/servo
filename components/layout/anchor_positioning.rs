/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Experimental used-value resolution for CSS Anchor Positioning.
//!
//! This first geometry lane intentionally handles only already laid-out,
//! direct in-flow box fragments in the absolute's own containing block,
//! with an explicit fragment name or named position-anchor. It does not
//! establish general tree-scoped anchor lookup, out-of-flow dependency
//! ordering, fragmented anchors, or position-try behavior. Position-area is
//! supported for the same direct-sibling geometry subset.
//! Keep the feature preference disabled by default until those lanes and
//! computed-value invalidation are qualified.

use app_units::Au;
use style::Zero;
use style::logical_geometry::{LogicalAxis, PhysicalAxis, PhysicalSide, WritingMode};
use style::properties::ComputedValues;
use style::values::DashedIdent;
use style::values::computed::{Inset, Length, LengthPercentage, Margin, MaxSize, Size};
use style::values::computed::length_percentage::{CalcNode, ComputedLeaf};
use style::values::computed::position::AnchorSide;
use style::values::generics::NonNegative;
use style::values::generics::length::AnchorSizeKeyword;
use style::values::generics::position::{AnchorSideKeyword, GenericAnchorSide, TreeScoped};
use style::values::specified::align::AlignFlags;
use style::values::specified::position::{PositionAnchorKeyword, PositionArea, PositionAreaTrack, ScopedName};

use crate::cell::ArcRefCell;
use crate::fragment_tree::{Fragment, FragmentFlags, HoistedSharedFragment};
use crate::geom::{LogicalVec2, PhysicalPoint, PhysicalRect, PhysicalSize};
use crate::style_ext::ComputedValuesExt;

fn axis(side: PhysicalSide) -> PhysicalAxis {
    match side {
        PhysicalSide::Left | PhysicalSide::Right => PhysicalAxis::Horizontal,
        PhysicalSide::Top | PhysicalSide::Bottom => PhysicalAxis::Vertical,
    }
}

fn logical_axis(mode: WritingMode, inline: bool) -> PhysicalAxis {
    if mode.is_horizontal() == inline {
        PhysicalAxis::Horizontal
    } else {
        PhysicalAxis::Vertical
    }
}

fn start_side(mode: WritingMode, physical_axis: PhysicalAxis) -> PhysicalSide {
    let inline = mode.inline_start_physical_side();
    if axis(inline) == physical_axis {
        inline
    } else {
        mode.block_start_physical_side()
    }
}

fn is_low_side(side: PhysicalSide) -> bool {
    matches!(side, PhysicalSide::Left | PhysicalSide::Top)
}

/// Return the border-box dimension in the required physical axis.
/// The non-self logical keywords follow the containing block, not the
/// anchor element's own writing mode.
fn size_dimension(
    rect: PhysicalRect<Au>,
    property_axis: PhysicalAxis,
    keyword: AnchorSizeKeyword,
    containing_mode: WritingMode,
    self_mode: WritingMode,
) -> Length {
    use AnchorSizeKeyword::*;
    let physical_axis = match keyword {
        None => property_axis,
        Width => PhysicalAxis::Horizontal,
        Height => PhysicalAxis::Vertical,
        Block => logical_axis(containing_mode, false),
        Inline => logical_axis(containing_mode, true),
        SelfBlock => logical_axis(self_mode, false),
        SelfInline => logical_axis(self_mode, true),
    };
    let value = match physical_axis {
        PhysicalAxis::Horizontal => rect.size.width,
        PhysicalAxis::Vertical => rect.size.height,
    };
    Length::new(value.to_f32_px())
}

/// Extract origin and extent separately to avoid overflowing app-unit
/// arithmetic while converting edge distances to CSS lengths.
fn rect_axis(rect: PhysicalRect<Au>, physical_axis: PhysicalAxis) -> (f32, f32) {
    match physical_axis {
        PhysicalAxis::Horizontal => (rect.origin.x.to_f32_px(), rect.size.width.to_f32_px()),
        PhysicalAxis::Vertical => (rect.origin.y.to_f32_px(), rect.size.height.to_f32_px()),
    }
}

fn anchor_offset(
    anchor: PhysicalRect<Au>,
    containing_block: PhysicalRect<Au>,
    property_side: PhysicalSide,
    side: &AnchorSide,
    containing_mode: WritingMode,
    self_mode: WritingMode,
) -> Option<Length> {
    use AnchorSideKeyword::*;
    if !side.valid_for(property_side) {
        return None;
    }
    let physical_axis = axis(property_side);
    let (origin, extent) = rect_axis(anchor, physical_axis);
    let (cb_origin, cb_extent) = rect_axis(containing_block, physical_axis);
    let start = start_side(containing_mode, physical_axis);
    let self_start = start_side(self_mode, physical_axis);
    let fraction = match side {
        GenericAnchorSide::Percentage(value) => {
            if is_low_side(start) { value.0 } else { 1.0 - value.0 }
        },
        GenericAnchorSide::Keyword(Center) => 0.5,
        GenericAnchorSide::Keyword(keyword) => {
            let edge = match keyword {
                Inside => property_side,
                Outside => property_side.opposite_side(),
                Top => PhysicalSide::Top,
                Right => PhysicalSide::Right,
                Bottom => PhysicalSide::Bottom,
                Left => PhysicalSide::Left,
                Start => start,
                End => start.opposite_side(),
                SelfStart => self_start,
                SelfEnd => self_start.opposite_side(),
                Center => unreachable!("center was handled above"),
            };
            if is_low_side(edge) { 0.0 } else { 1.0 }
        },
    };
    let coordinate = origin + extent * fraction;
    let distance = if is_low_side(property_side) {
        coordinate - cb_origin
    } else {
        cb_origin + cb_extent - coordinate
    };
    Some(Length::new(distance))
}

/// The outer grid lines expand to include an anchor outside the original
/// block. Keep track extents non-negative, including zero-width tracks.
fn position_area_track(
    block_start: Au, block_end: Au, anchor_start: Au, anchor_end: Au,
    track: PositionAreaTrack,
) -> (Au, Au) {
    let outer_start = block_start.min(anchor_start);
    let outer_end = block_end.max(anchor_end);
    match track {
        PositionAreaTrack::Start => (outer_start, anchor_start),
        PositionAreaTrack::SpanStart => (outer_start, anchor_end),
        PositionAreaTrack::End => (anchor_end, outer_end),
        PositionAreaTrack::SpanEnd => (anchor_start, outer_end),
        PositionAreaTrack::Center => (anchor_start, anchor_end),
        PositionAreaTrack::SpanAll => (outer_start, outer_end),
    }
}

fn position_area_rect(
    block: PhysicalRect<Au>,
    anchor: PhysicalRect<Au>,
    area: PositionArea,
    cb_mode: WritingMode,
    self_mode: WritingMode,
) -> Option<(PhysicalRect<Au>, LogicalVec2<AlignFlags>)> {
    // Stylo canonicalizes the two tracks to horizontal and vertical,
    // resolving physical, logical, and self-relative syntax.
    let physical = area.to_physical(cb_mode, self_mode);
    let x = position_area_track(
        block.origin.x, block.max_x(), anchor.origin.x, anchor.max_x(), physical.first.track()?,
    );
    let y = position_area_track(
        block.origin.y, block.max_y(), anchor.origin.y, anchor.max_y(), physical.second.track()?,
    );
    let (inline, block_track) = if cb_mode.is_horizontal() {
        (physical.first, physical.second)
    } else {
        (physical.second, physical.first)
    };
    let alignment = LogicalVec2 {
        inline: inline.to_self_alignment(LogicalAxis::Inline, &cb_mode)?,
        block: block_track.to_self_alignment(LogicalAxis::Block, &cb_mode)?,
    };
    Some((
        PhysicalRect::new(PhysicalPoint::new(x.0, y.0), PhysicalSize::new(x.1 - x.0, y.1 - y.0)),
        alignment,
    ))
}

/// A name-specific scope restricts only its listed names; `all` restricts
/// every name. This is deliberately local to the supported sibling subset.
fn scopes_anchor_name(scope: &ScopedName, name: &DashedIdent) -> bool {
    scope.value.iter().any(|ident| ident.0 == name.0 || &*ident.0 == "all")
}

pub(crate) fn has_anchor_functions(style: &ComputedValues) -> bool {
    let p = style.get_position();
    let m = style.get_margin();
    !p.position_area.is_none() ||
        style.get_justify_self().0.value() == AlignFlags::ANCHOR_CENTER ||
        style.get_align_self().0.value() == AlignFlags::ANCHOR_CENTER ||
        [p.get_width(), p.get_height(), p.get_min_width(), p.get_min_height()]
        .iter()
        .any(|v| matches!(v, Size::AnchorSizeFunction(_) | Size::AnchorContainingCalcFunction(_))) ||
        [p.get_max_width(), p.get_max_height()]
            .iter()
            .any(|v| matches!(v, MaxSize::AnchorSizeFunction(_) | MaxSize::AnchorContainingCalcFunction(_))) ||
        [&p.top, &p.right, &p.bottom, &p.left]
            .iter()
            .any(|v| matches!(v, Inset::AnchorFunction(_) | Inset::AnchorSizeFunction(_) | Inset::AnchorContainingCalcFunction(_))) ||
        [&m.margin_top, &m.margin_right, &m.margin_bottom, &m.margin_left]
            .iter()
            .any(|v| matches!(v, Margin::AnchorSizeFunction(_) | Margin::AnchorContainingCalcFunction(_)))
}

pub(crate) struct ResolvedAbsoluteStyle {
    pub(crate) style: ComputedValues,
    pub(crate) containing_rect: PhysicalRect<Au>,
    pub(crate) area_alignment: Option<LogicalVec2<AlignFlags>>,
    /// Distance of the default anchor's center from the logical start of
    /// the containing block, for each explicitly anchor-centered axis.
    pub(crate) center: LogicalVec2<Option<Au>>,
    /// The resolved default-anchor rect and the innermost scroll container
    /// enclosing it (scrollport rect in containing-block coordinates plus
    /// the container's display list fragment id), for
    /// `position-visibility: anchors-visible` evaluation.
    pub(crate) anchor_visibility_info:
        Option<(PhysicalRect<Au>, Option<(PhysicalRect<Au>, u64)>, bool)>,

    /// Scroll offset of the anchor's nearest enclosing scroll container, for
    /// `position-visibility: no-overflow` evaluation. Boxes anchored inside a
    /// scroll container shift visually with its content while their containing
    /// block (typically outside the scroller) does not, so overflow evaluation
    /// must happen in scroll-adjusted coordinates. This uses the anchor's
    /// scroll container as the approximation of the box's own — exact for the
    /// dominant pattern of box and anchor sharing a scroll container.
    pub(crate) anchor_scroll_offset:
        Option<webrender_api::units::LayoutVector2D>,
}

/// Resolve the direct-sibling subset into a private style consumed only by
/// the absolute-axis solvers. Ordinary style values never allocate a copy.
pub(crate) fn resolve_absolute_style(
    style: &ComputedValues,
    containing_style: &ComputedValues,
    containing_rect: PhysicalRect<Au>,
    fragments: &[Fragment],
    _placeholder: &ArcRefCell<HoistedSharedFragment>,
    force_engagement: bool,
    scroll_offsets: &rustc_hash::FxHashMap<
        webrender_api::ExternalScrollId,
        webrender_api::units::LayoutVector2D,
    >,
    scroll_dependent_visibility_observed: &std::sync::atomic::AtomicBool,
) -> Option<ResolvedAbsoluteStyle> {
    if !has_anchor_functions(style) && !force_engagement {
        return None;
    }

    // Every child of the containing block — in-flow or already laid out
    // absolute — is present in this fragment list: the batch being laid out
    // is by construction the containing block's own batch, so the list is the
    // correct scan set regardless of where the target's placeholder sits in
    // the tree (targets nested inside static descendants hoist here too).
    let candidates = fragments;
    let mut resolver = Resolver {
        style,
        containing_mode: containing_style.writing_mode,
        containing_rect,
        candidates,
        anchor_capture: std::cell::Cell::new(None),
        default_anchor_failed: std::cell::Cell::new(false),
            default_anchor_hidden: std::cell::Cell::new(false),
        scroll_offsets,
    };
    let area_alignment = resolver.resolve_position_area().map(|defaults| {
        let explicit = |value: AlignFlags, default: AlignFlags| {
            if matches!(value.value(), AlignFlags::AUTO | AlignFlags::NORMAL) {
                default
            } else {
                value
            }
        };
        LogicalVec2 {
            inline: explicit(style.get_justify_self().0, defaults.inline),
            block: explicit(style.get_align_self().0, defaults.block),
        }
    });
    let mut resolved_style = resolver.resolve_style();
    // anchor-center resolution performs its own default-anchor lookups, so it
    // must run before visibility evaluation for `anchor-valid` to see them.
    let center = resolver.anchor_center(area_alignment);
    let capture = resolver.anchor_capture.get();
    // `position-visibility: anchors-visible` strong-hides the box when its
    // anchor is scrolled out of the nearest enclosing scroll container. The
    // anchor rect is in unscrolled fragment coordinates, so the visible
    // window is the scrollport translated by the live scroll offset. First
    // cut evaluates only scroll-container clipping, not viewport clipping.
    use style::properties::longhands::visibility::computed_value::T as VisibilityValue;
    use style::values::specified::position::PositionVisibility;
    let mut anchor_scroll_shift = None;
    // `no-overflow` evaluation is scroll-dependent whenever the anchor sits in
    // a scroll container, even without `anchors-visible` in the value list.
    if style
        .get_position()
        .position_visibility
        .contains(PositionVisibility::NO_OVERFLOW)
    {
        if let Some((_, scroll_info, _)) = capture {
            if let Some((_, fragment_id)) = scroll_info {
                scroll_dependent_visibility_observed
                    .store(true, std::sync::atomic::Ordering::Relaxed);
                anchor_scroll_shift = Some(
                    scroll_offsets
                        .iter()
                        .find(|(id, _)| id.0 == fragment_id)
                        .map(|(_, offset)| *offset)
                        .unwrap_or_default(),
                );
            }
        }
    }
    // `position-visibility: anchor-valid` strong-hides the box when it has no
    // valid default anchor at all — the lookup captured nothing.
    if style
        .get_position()
        .position_visibility
        .contains(PositionVisibility::ANCHOR_VALID) &&
        resolver.default_anchor_failed.get() &&
        resolved_style.get_inherited_box().visibility == VisibilityValue::Visible
    {
        resolved_style
            .mutate_inherited_box()
            .set_visibility(VisibilityValue::Hidden);
    }
    if style
        .get_position()
        .position_visibility
        .contains(PositionVisibility::ANCHOR_VISIBLE) &&
        resolved_style.get_inherited_box().visibility == VisibilityValue::Visible
    {
        if resolver.default_anchor_hidden.get() {
            resolved_style
                .mutate_inherited_box()
                .set_visibility(VisibilityValue::Hidden);
        } else if let Some((anchor_rect, scroll_info, anchor_css_hidden)) = capture {
            // An anchor whose own computed visibility is hidden is not
            // visible for `anchors-visible` regardless of scroll occlusion.
            let mut anchor_invisible = anchor_css_hidden;
            if let Some((scrollport, fragment_id)) = scroll_info {
            scroll_dependent_visibility_observed.store(true, std::sync::atomic::Ordering::Relaxed);
            let scroll_offset = scroll_offsets
                .iter()
                .find(|(id, _)| id.0 == fragment_id)
                .map(|(_, offset)| *offset)
                .unwrap_or_default();
            anchor_scroll_shift = Some(scroll_offset);
            let visible_window = scrollport.translate(crate::geom::PhysicalVec::new(
                Au::from_f32_px(scroll_offset.x),
                Au::from_f32_px(scroll_offset.y),
            ));
            // Zero-area (edge-touching) overlap is not visible either.
            let visibly_intersects = anchor_rect.min_x() < visible_window.max_x() &&
                anchor_rect.max_x() > visible_window.min_x() &&
                anchor_rect.min_y() < visible_window.max_y() &&
                anchor_rect.max_y() > visible_window.min_y();
            if !visibly_intersects {
                anchor_invisible = true;
            }
            }
            if anchor_invisible {
                resolved_style
                    .mutate_inherited_box()
                    .set_visibility(VisibilityValue::Hidden);
            }
        }
    }
    Some(ResolvedAbsoluteStyle {
        style: resolved_style,
        containing_rect: resolver.containing_rect,
        area_alignment,
        center,
        anchor_visibility_info: capture,
        anchor_scroll_offset: anchor_scroll_shift,
    })
}

enum AnchorScan {
    Found(PhysicalRect<Au>, bool),
    /// A matching but unsupported or anonymous box blocks older same-name boxes.
    Blocked,
    Skip,
}

fn match_anchor_source(source: &crate::fragment_tree::BoxFragment, name: &DashedIdent, scope: &style::rule_tree::CascadeLevel) -> AnchorScan {
    let style = source.style();
    let names = &style.get_box().anchor_name;
    if &names.scope != scope || !names.value.0.iter().any(|n| n == name) {
        return AnchorScan::Skip;
    }

    // A private scope on the source hides matching names from siblings.
    // Exact shadow-tree identity remains future work.
    if scopes_anchor_name(&style.get_box().anchor_scope, name) {
        return AnchorScan::Skip;
    }

    // A matching but unsupported source must not select an older
    // same-name box instead. In-flow, non-pseudo, non-reordered,
    // untransformed boxes are the supported geometry subset.
    let Some(tag) = source.base.tag else {
        return AnchorScan::Blocked;
    };
    // Flex and grid items are valid anchor sources: their fragment geometry
    // is final post-layout, and the children list iterates in tree order
    // regardless of visual reordering, so owner selection is unaffected.
    if tag.pseudo_element_chain.primary.is_some() ||
        tag.pseudo_element_chain.secondary.is_some() ||
        source.base.flags.intersects(FragmentFlags::IS_COLLAPSED) ||
        style.has_effective_transform_or_perspective(source.base.flags)
    {
        return AnchorScan::Blocked;
    }
    AnchorScan::Found(
        source.border_rect(),
        style.get_inherited_box().visibility !=
            style::properties::longhands::visibility::computed_value::T::Visible,
    )
}

struct AnchorUnion {
    owner: Option<crate::fragment_tree::Tag>,
    rect: Option<crate::geom::PhysicalRect<Au>>,
    scroll: Option<(crate::geom::PhysicalRect<Au>, u64)>,
    /// A strong-hidden subtree recorded this anchor name when its fragments
    /// were dropped: the anchor exists but is invisible.
    hidden: bool,
    /// The winning fragment's own computed visibility is hidden: the anchor
    /// resolves geometrically but is not visible for `anchors-visible`.
    css_hidden: bool,
}

/// If this fragment establishes a scroll container (overflow other than
/// visible or clip), return its scrollport rect translated into the scan's
/// accumulated coordinate space along with its display list fragment id.
fn scroll_container_context(
    box_fragment: &crate::fragment_tree::BoxFragment,
    offset: crate::geom::PhysicalVec<Au>,
) -> Option<(crate::geom::PhysicalRect<Au>, u64)> {
    use style::computed_values::overflow_x::T as ComputedOverflow;
    let style = box_fragment.style();
    let overflow = &style.get_box().overflow_x;
    let scrollable = match overflow {
        ComputedOverflow::Scroll | ComputedOverflow::Auto | ComputedOverflow::Hidden => true,
        _ => false,
    };
    if !scrollable {
        return None;
    }
    let tag = box_fragment.base.tag?;
    Some((
        box_fragment.padding_rect().translate(offset),
        tag.to_display_list_fragment_id(),
    ))
}

fn scan_anchor_candidates(
    fragments: &[Fragment],
    name: &DashedIdent,
    scope: &style::rule_tree::CascadeLevel,
    offset: crate::geom::PhysicalVec<Au>,
    union: &mut AnchorUnion,
    scroll: Option<(crate::geom::PhysicalRect<Au>, u64)>,
) -> bool {
    // Nested fragments are positioned relative to their parent's content
    // rect, so ancestor origins accumulate while descending. A fragmented
    // anchor (e.g. an inline box wrapping across lines) produces one
    // fragment per line; per spec the anchor rectangle is the union of all
    // of them, so scanning continues past the first match. When several
    // elements carry the same anchor name the last one in tree order wins
    // (reverse iteration establishes it first) — only its own fragments
    // union together.
    //
    // Returns true if a blocking (unsuitable) anchor source was found.
    let merge = |tag: Option<crate::fragment_tree::Tag>, rect: crate::geom::PhysicalRect<Au>, union: &mut AnchorUnion, scroll: Option<(crate::geom::PhysicalRect<Au>, u64)>, css_hidden: bool| {
        match union.owner {
            None => {
                union.owner = tag;
                union.rect = Some(match union.rect {
                    Some(existing) => existing.union(&rect),
                    None => rect,
                });
                union.scroll = scroll;
                union.css_hidden = css_hidden;
            },
            Some(owner) if Some(owner) == tag => {
                union.rect = Some(match union.rect {
                    Some(existing) => existing.union(&rect),
                    None => rect,
                });
            },
            _ => {},
        }
    };
    for fragment in fragments.iter().rev() {
        match fragment {
            Fragment::Box(box_fragment) | Fragment::Float(box_fragment) => {
                if let Some(hidden_names) = &box_fragment.hidden_anchor_names &&
                    hidden_names.iter().any(|hidden| hidden == name)
                {
                    union.hidden = true;
                }
                let child_offset = offset + box_fragment.content_rect().origin.to_vector();
                let child_scroll = match scroll_container_context(box_fragment, offset) {
                    Some(context) => Some(context),
                    None => scroll,
                };
                if scan_anchor_candidates(&box_fragment.children, name, scope, child_offset, union, child_scroll) {
                    return true;
                }
                match match_anchor_source(box_fragment, name, scope) {
                    AnchorScan::Found(rect, css_hidden) => {
                        merge(box_fragment.base.tag, rect.translate(offset), union, scroll, css_hidden);
                    },
                    AnchorScan::Blocked => return true,
                    AnchorScan::Skip => {},
                }
            },
            Fragment::Positioning(positioning) => {
                let child_offset = offset + positioning_fragment_content_origin(positioning);
                if scan_anchor_candidates(&positioning.children, name, scope, child_offset, union, scroll) {
                    return true;
                }
            },
            Fragment::LayoutRoot(layout_root) => {
                // Absolutely positioned boxes produce layout roots; anchors
                // nested inside them must be reachable, so descend like any
                // other box before matching the root itself.
                let inner = layout_root.inner_box_fragment();
                if let Some(hidden_names) = &inner.hidden_anchor_names &&
                    hidden_names.iter().any(|hidden| hidden == name)
                {
                    union.hidden = true;
                }
                let child_offset = offset + inner.content_rect().origin.to_vector();
                let child_scroll = match scroll_container_context(&inner, offset) {
                    Some(context) => Some(context),
                    None => scroll,
                };
                if scan_anchor_candidates(&inner.children, name, scope, child_offset, union, child_scroll) {
                    return true;
                }
                match match_anchor_source(&inner, name, scope) {
                    AnchorScan::Found(rect, css_hidden) => {
                        merge(inner.base.tag, rect.translate(offset), union, scroll, css_hidden);
                    },
                    AnchorScan::Blocked => return true,
                    AnchorScan::Skip => {},
                }
            },
            _ => {},
        }
    }
    false
}

fn positioning_fragment_content_origin(
    positioning: &crate::fragment_tree::PositioningFragment,
) -> crate::geom::PhysicalVec<Au> {
    positioning.base.rect().origin.to_vector()
}

struct Resolver<'a> {
    style: &'a ComputedValues,
    containing_mode: WritingMode,
    containing_rect: PhysicalRect<Au>,
    candidates: &'a [Fragment],
    anchor_capture: std::cell::Cell<
        Option<(
            crate::geom::PhysicalRect<Au>,
            Option<(crate::geom::PhysicalRect<Au>, u64)>,
            bool,
        )>,
    >,
    /// Set when the default anchor was referenced (implicitly or via
    /// position-area / anchor-center) but failed to resolve, for
    /// `position-visibility: anchor-valid` evaluation.
    default_anchor_failed: std::cell::Cell<bool>,
    /// Set when the default anchor resolved only to a name recorded on a
    /// strong-hidden subtree: the anchor exists but is invisible, for
    /// chained `position-visibility: anchor-visible` propagation.
    default_anchor_hidden: std::cell::Cell<bool>,
    scroll_offsets: &'a rustc_hash::FxHashMap<
        webrender_api::ExternalScrollId,
        webrender_api::units::LayoutVector2D,
    >,
}

impl Resolver<'_> {
    fn lookup(&self, explicit: Option<&TreeScoped<DashedIdent>>) -> Option<PhysicalRect<Au>> {
        let mut is_default_reference = false;
        let (name, scope) = if let Some(explicit) = explicit.filter(|name| !name.value.is_empty()) {
            (&explicit.value, &explicit.scope)
        } else {
            is_default_reference = true;
            let default = &self.style.get_position().position_anchor;
            let PositionAnchorKeyword::Ident(name) = &default.value else {
                // Implicit anchors (e.g. popover invokers) require DOM integration.
                self.default_anchor_failed.set(true);
                return None;
            };
            (name, &default.scope)
        };

        if scopes_anchor_name(&self.style.get_box().anchor_scope, name) {
            return None;
        }

        // Anchor boxes nested inside anonymous wrappers or inline formatting
        // contexts are not direct children of the containing block, so the
        // scan descends through box children. Reverse document order keeps
        // the last matching name winning, as before.
        let mut union = AnchorUnion { owner: None, rect: None, scroll: None, hidden: false, css_hidden: false };
        scan_anchor_candidates(self.candidates, name, scope, crate::geom::PhysicalVec::zero(), &mut union, None);
        if self.anchor_capture.get().is_none() {
            if let Some(rect) = union.rect {
                self.anchor_capture.set(Some((rect, union.scroll, union.css_hidden)));
            }
        }
        if is_default_reference && union.rect.is_none() {
            if union.hidden {
                self.default_anchor_hidden.set(true);
            } else {
                self.default_anchor_failed.set(true);
            }
        }
        // Positions resolve against the anchor's *visual* position: an anchor
        // inside a scroll container shifts with its content while the box's
        // containing block (typically outside the scroller) does not, so the
        // rect used for anchor()/anchor-size() resolution is translated by the
        // negative live scroll offset. The captured rect stays in unscrolled
        // coordinates — scroll-visibility evaluation translates the scrollport
        // instead. As with `position-visibility`, the anchor's scroll container
        // approximates the adjustment scope — exact for the dominant pattern
        // of box and anchor sharing a scroll container.
        union.rect.map(|rect| {
            if let Some((_, fragment_id)) = union.scroll {
                let offset = self
                    .scroll_offsets
                    .iter()
                    .find(|(id, _)| id.0 == fragment_id)
                    .map(|(_, offset)| *offset)
                    .unwrap_or_default();
                rect.translate(crate::geom::PhysicalVec::new(
                    Au::from_f32_px(-offset.x),
                    Au::from_f32_px(-offset.y),
                ))
            } else {
                rect
            }
        })
    }

    fn size(&self, name: &TreeScoped<DashedIdent>, keyword: AnchorSizeKeyword, property_axis: PhysicalAxis) -> Option<Length> {
        self.lookup(Some(name)).map(|rect| size_dimension(
            rect, property_axis, keyword, self.containing_mode, self.style.writing_mode,
        ))
    }

    fn offset(&self, name: &TreeScoped<DashedIdent>, side: &AnchorSide, property_side: PhysicalSide) -> Option<Length> {
        anchor_offset(
            self.lookup(Some(name))?, self.containing_rect, property_side, side,
            self.containing_mode, self.style.writing_mode,
        )
    }

    // The replacement callback descends into fallback calculations itself.
    // Ordinary percentages survive until the normal layout percentage basis
    // is known; the original calc clamping mode survives in Stylo.
    fn calc_node(&self, node: &CalcNode, property_axis: PhysicalAxis, inset: Option<PhysicalSide>) -> Result<Option<CalcNode>, ()> {
        match node {
            CalcNode::AnchorSize(f) => {
                if let Some(length) = self.size(&f.target_element, f.size, property_axis) {
                    return Ok(Some(CalcNode::Leaf(ComputedLeaf::Length(length))));
                }
                let mut fallback = f.fallback.as_ref().ok_or(())?.node.clone();
                fallback.map_node(|node| self.calc_node(node, property_axis, inset))?;
                Ok(Some(fallback))
            },
            CalcNode::Anchor(f) => {
                let side = inset.ok_or(())?;
                if let Some(length) = self.offset(&f.target_element, &AnchorSide::from(&f.side), side) {
                    return Ok(Some(CalcNode::Leaf(ComputedLeaf::Length(length))));
                }
                let mut fallback = f.fallback.as_ref().ok_or(())?.node.clone();
                fallback.map_node(|node| self.calc_node(node, property_axis, inset))?;
                Ok(Some(fallback))
            },
            _ => Ok(None),
        }
    }

    fn calc(&self, value: &LengthPercentage, property_axis: PhysicalAxis, inset: Option<PhysicalSide>) -> Result<LengthPercentage, ()> {
        value.map_layout_anchor_functions(|node| self.calc_node(node, property_axis, inset))
    }

    fn preferred_size(&self, value: &Size, property_axis: PhysicalAxis) -> Size {
        match value {
            Size::AnchorSizeFunction(f) => self.size(&f.target_element, f.size, property_axis)
                .map(|v| Size::LengthPercentage(NonNegative(LengthPercentage::new_length(v))))
                .or_else(|| f.fallback.as_ref().map(|v| self.preferred_size(v, property_axis)))
                .unwrap_or(Size::Auto),
            Size::AnchorContainingCalcFunction(v) => self.calc(&v.0, property_axis, None)
                .map(|v| Size::LengthPercentage(NonNegative(v)))
                .unwrap_or(Size::Auto),
            _ => value.clone(),
        }
    }

    fn maximum_size(&self, value: &MaxSize, property_axis: PhysicalAxis) -> MaxSize {
        match value {
            MaxSize::AnchorSizeFunction(f) => self.size(&f.target_element, f.size, property_axis)
                .map(|v| MaxSize::LengthPercentage(NonNegative(LengthPercentage::new_length(v))))
                .or_else(|| f.fallback.as_ref().map(|v| self.maximum_size(v, property_axis)))
                .unwrap_or(MaxSize::None),
            MaxSize::AnchorContainingCalcFunction(v) => self.calc(&v.0, property_axis, None)
                .map(|v| MaxSize::LengthPercentage(NonNegative(v)))
                .unwrap_or(MaxSize::None),
            _ => value.clone(),
        }
    }

    fn inset(&self, value: &Inset, side: PhysicalSide) -> Inset {
        match value {
            Inset::AnchorFunction(f) => self.offset(&f.target_element, &f.side, side)
                .map(|v| Inset::LengthPercentage(LengthPercentage::new_length(v)))
                .or_else(|| f.fallback.as_ref().map(|v| self.inset(v, side)))
                .unwrap_or(Inset::Auto),
            Inset::AnchorSizeFunction(f) => self.size(&f.target_element, f.size, axis(side))
                .map(|v| Inset::LengthPercentage(LengthPercentage::new_length(v)))
                .or_else(|| f.fallback.as_ref().map(|v| self.inset(v, side)))
                .unwrap_or(Inset::Auto),
            Inset::AnchorContainingCalcFunction(v) => self.calc(v, axis(side), Some(side))
                .map(Inset::LengthPercentage)
                .unwrap_or(Inset::Auto),
            _ => value.clone(),
        }
    }

    fn margin(&self, value: &Margin, side: PhysicalSide) -> Margin {
        let zero = || Margin::LengthPercentage(LengthPercentage::zero());
        match value {
            Margin::AnchorSizeFunction(f) => self.size(&f.target_element, f.size, axis(side))
                .map(|v| Margin::LengthPercentage(LengthPercentage::new_length(v)))
                .or_else(|| f.fallback.as_ref().map(|v| self.margin(v, side)))
                .unwrap_or_else(zero),
            Margin::AnchorContainingCalcFunction(v) => self.calc(v, axis(side), None)
                .map(Margin::LengthPercentage)
                .unwrap_or_else(|_| zero()),
            _ => value.clone(),
        }
    }

    fn resolve_position_area(&mut self) -> Option<LogicalVec2<AlignFlags>> {
        let area = self.style.get_position().position_area;
        if area.is_none() {
            return None;
        }
        let anchor = self.lookup(None)?;
        let (rect, alignment) = position_area_rect(
            self.containing_rect, anchor, area, self.containing_mode, self.style.writing_mode,
        )?;
        self.containing_rect = rect;
        Some(alignment)
    }

    fn anchor_center(&self, area_alignment: Option<LogicalVec2<AlignFlags>>) -> LogicalVec2<Option<Au>> {
        let inline = area_alignment.map_or(self.style.get_justify_self().0, |a| a.inline)
            .value() == AlignFlags::ANCHOR_CENTER;
        let block = area_alignment.map_or(self.style.get_align_self().0, |a| a.block)
            .value() == AlignFlags::ANCHOR_CENTER;
        if !inline && !block {
            return LogicalVec2::default();
        }
        let Some(anchor) = self.lookup(None) else {
            return LogicalVec2::default();
        };
        let center = |side| {
            anchor_offset(
                anchor,
                self.containing_rect,
                side,
                &AnchorSide::Keyword(AnchorSideKeyword::Center),
                self.containing_mode,
                self.style.writing_mode,
            )
            .map(|length| Au::from_f32_px(length.px()))
        };
        LogicalVec2 {
            inline: inline.then(|| center(self.containing_mode.inline_start_physical_side())).flatten(),
            block: block.then(|| center(self.containing_mode.block_start_physical_side())).flatten(),
        }
    }

    fn resolve_style(&self) -> ComputedValues {
        use PhysicalAxis::{Horizontal, Vertical};
        use PhysicalSide::{Bottom, Left, Right, Top};
        let mut resolved = (*self.style).clone();
        let original = self.style.get_position();
        let position = resolved.mutate_position();
        position.set_width(self.preferred_size(original.get_width(), Horizontal));
        position.set_height(self.preferred_size(original.get_height(), Vertical));
        position.set_min_width(self.preferred_size(original.get_min_width(), Horizontal));
        position.set_min_height(self.preferred_size(original.get_min_height(), Vertical));
        position.set_max_width(self.maximum_size(original.get_max_width(), Horizontal));
        position.set_max_height(self.maximum_size(original.get_max_height(), Vertical));
        position.set_top(self.inset(&original.top, Top));
        position.set_right(self.inset(&original.right, Right));
        position.set_bottom(self.inset(&original.bottom, Bottom));
        position.set_left(self.inset(&original.left, Left));

        let original = self.style.get_margin();
        let margin = resolved.mutate_margin();
        margin.set_margin_top(self.margin(&original.margin_top, Top));
        margin.set_margin_right(self.margin(&original.margin_right, Right));
        margin.set_margin_bottom(self.margin(&original.margin_bottom, Bottom));
        margin.set_margin_left(self.margin(&original.margin_left, Left));
        resolved
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::{PhysicalPoint, PhysicalSize};
    use style::values::computed::Percentage;

    fn rect(x: i32, y: i32, w: i32, h: i32) -> PhysicalRect<Au> {
        PhysicalRect::new(
            PhysicalPoint::new(Au::from_px(x), Au::from_px(y)),
            PhysicalSize::new(Au::from_px(w), Au::from_px(h)),
        )
    }

    #[test]
    fn position_area_tracks_include_anchor_edges_and_outside_extents() {
        let px = Au::from_px;
        let tracks = [
            (PositionAreaTrack::Start, (0, 80)),
            (PositionAreaTrack::SpanStart, (0, 180)),
            (PositionAreaTrack::End, (180, 400)),
            (PositionAreaTrack::SpanEnd, (80, 400)),
            (PositionAreaTrack::Center, (80, 180)),
            (PositionAreaTrack::SpanAll, (0, 400)),
        ];
        for (track, (start, end)) in tracks {
            assert_eq!(position_area_track(px(0), px(400), px(80), px(180), track), (px(start), px(end)));
        }
        assert_eq!(position_area_track(px(0), px(400), px(-30), px(70), PositionAreaTrack::Start), (px(-30), px(-30)));
        assert_eq!(position_area_track(px(0), px(400), px(380), px(470), PositionAreaTrack::End), (px(470), px(470)));
    }

    #[test]
    fn anchor_size_uses_property_containing_and_self_axes() {
        let a = rect(20, 30, 100, 40);
        let horizontal = WritingMode::empty();
        let vertical = WritingMode::VERTICAL;
        assert_eq!(size_dimension(a, PhysicalAxis::Horizontal, AnchorSizeKeyword::None, horizontal, vertical).px(), 100.0);
        assert_eq!(size_dimension(a, PhysicalAxis::Vertical, AnchorSizeKeyword::None, horizontal, vertical).px(), 40.0);
        assert_eq!(size_dimension(a, PhysicalAxis::Horizontal, AnchorSizeKeyword::Inline, vertical, horizontal).px(), 40.0);
        assert_eq!(size_dimension(a, PhysicalAxis::Horizontal, AnchorSizeKeyword::SelfInline, vertical, horizontal).px(), 100.0);
        assert_eq!(size_dimension(a, PhysicalAxis::Horizontal, AnchorSizeKeyword::Block, vertical, horizontal).px(), 100.0);
        assert_eq!(size_dimension(a, PhysicalAxis::Horizontal, AnchorSizeKeyword::SelfBlock, vertical, horizontal).px(), 40.0);
    }

    #[test]
    fn anchor_insets_use_padding_box_origin_and_reverse_end_distance() {
        let a = rect(20, 30, 100, 40);
        let cb = rect(-10, -5, 400, 300);
        let mode = WritingMode::empty();
        let resolve = |property, keyword| {
            anchor_offset(a, cb, property, &AnchorSide::Keyword(keyword), mode, mode).map(|v| v.px())
        };
        assert_eq!(resolve(PhysicalSide::Left, AnchorSideKeyword::Right), Some(130.0));
        assert_eq!(resolve(PhysicalSide::Right, AnchorSideKeyword::Left), Some(370.0));
        assert_eq!(resolve(PhysicalSide::Top, AnchorSideKeyword::Bottom), Some(75.0));
        assert_eq!(resolve(PhysicalSide::Bottom, AnchorSideKeyword::Top), Some(265.0));
        assert_eq!(resolve(PhysicalSide::Left, AnchorSideKeyword::Top), None);
        assert_eq!(resolve(PhysicalSide::Left, AnchorSideKeyword::Center), Some(80.0));
    }

    #[test]
    fn logical_and_percentage_sides_respect_reversed_and_orthogonal_axes() {
        let a = rect(20, 30, 100, 40);
        let cb = rect(0, 0, 400, 300);
        let rtl = WritingMode::RTL | WritingMode::INLINE_REVERSED;
        let vertical = WritingMode::VERTICAL;
        let resolve = |side, containing, own| {
            anchor_offset(a, cb, PhysicalSide::Left, &side, containing, own).unwrap().px()
        };
        assert_eq!(resolve(AnchorSide::Keyword(AnchorSideKeyword::Start), rtl, WritingMode::empty()), 120.0);
        assert_eq!(resolve(AnchorSide::Keyword(AnchorSideKeyword::SelfStart), rtl, WritingMode::empty()), 20.0);
        assert_eq!(resolve(AnchorSide::Percentage(Percentage(0.25)), rtl, WritingMode::empty()), 95.0);
        assert_eq!(resolve(AnchorSide::Keyword(AnchorSideKeyword::Start), vertical, WritingMode::empty()), 120.0);
    }
}
