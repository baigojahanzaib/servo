/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Support for `shape-outside` contours in float layout.
//!
//! When a float has a non-`none` `shape-outside`, inline content wraps around the
//! shape contour rather than the float's rectangular margin box, so the constant
//! rectangular band bookkeeping cannot represent the intrusion: it varies with the
//! block position within the float. This module provides contour geometry plus the
//! per-block-range intrusion queries that line fitting consults in addition to the
//! rectangular bands.

use app_units::Au;
use euclid::num::Zero;
use style::values::computed::basic_shape::BasicShape;
use style::values::computed::position::Position;
use style::values::computed::Length;
use style::values::generics::basic_shape::GenericShapeRadius;
use style::values::generics::position::GenericPositionOrAuto;

use super::float::FloatSide;

/// A shape contour resolved into the coordinate space of the independent block
/// formatting context that floats are placed in. Currently only correct for
/// horizontal writing modes where the logical and physical axes coincide.
#[derive(Clone, Copy, Debug)]
pub(crate) enum ShapeContour {
    /// A circle or ellipse: center position and radii in BFC coordinates,
    /// already inflated by `shape-margin`.
    Ellipse {
        center_inline: Au,
        center_block: Au,
        radius_inline: Au,
        radius_block: Au,
    },
}

/// A float with a `shape-outside` contour, registered in the float context.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedFloat {
    /// The block start of the contour's influence, in BFC coordinates.
    pub block_start: Au,
    /// The block end of the contour's influence, in BFC coordinates.
    pub block_end: Au,
    /// Which side of the containing block the float is aligned to.
    pub side: FloatSide,
    /// The contour geometry in BFC coordinates.
    pub contour: ShapeContour,
    /// The block start of the float's rectangular margin box, in BFC coordinates.
    /// Other floats still place against the margin box per CSS 2.1, so the
    /// rectangle is needed for float-vs-float placement even though inline
    /// content wraps around the contour.
    pub rect_block_start: Au,
    /// The block end of the float's rectangular margin box, in BFC coordinates.
    pub rect_block_end: Au,
    /// The margin box inline-start edge position, measured from the BFC
    /// inline-start edge.
    pub rect_inline_start: Au,
    /// The margin box inline-end edge position, measured from the BFC
    /// inline-start edge.
    pub rect_inline_end: Au,
}

impl ShapeContour {
    /// The center inline position and half-width of the contour at the given
    /// block position, or `None` if the block position is outside the contour's
    /// vertical extent.
    fn center_and_half_width_at(&self, block: Au) -> Option<(Au, Au)> {
        match *self {
            ShapeContour::Ellipse {
                center_inline,
                center_block,
                radius_inline,
                radius_block,
            } => {
                if radius_block <= Au::zero() {
                    return None;
                }
                let dy = (block - center_block).to_f32_px() / radius_block.to_f32_px();
                if dy.abs() > 1.0 {
                    return None;
                }
                let half_width = radius_inline.to_f32_px() * (1.0 - dy * dy).max(0.0).sqrt();
                Some((center_inline, Au::from_f32_px(half_width)))
            },
        }
    }

    /// The extremal intrusion of the contour over the given block range. For an
    /// inline-start float this is the maximum inline position the contour reaches
    /// (measured from the BFC inline-start edge); line content must start after
    /// it. For an inline-end float this is the minimum inline position the
    /// contour reaches; line content must end before it. Returns `None` when the
    /// contour does not intersect the block range at all.
    pub(crate) fn intrusion_over_block_range(
        &self,
        block_start: Au,
        block_end: Au,
        side: FloatSide,
        rect_inline_start: Au,
        rect_inline_end: Au,
    ) -> Option<Au> {
        let center_block = match *self {
            ShapeContour::Ellipse { center_block, .. } => center_block,
        };
        // The ellipse half-width is maximal at the center block position, so the
        // extremal intrusion over the range happens either at the point in the
        // range closest to the center or at the range endpoints (when the range
        // partially overlaps the contour vertically).
        let mut max_half_width: Option<(Au, Au)> = None;
        let clamped_center = center_block.max(block_start).min(block_end);
        for block in [clamped_center, block_start, block_end] {
            if let Some(center_and_half_width) = self.center_and_half_width_at(block) {
                let replace = match max_half_width {
                    None => true,
                    Some(existing) => center_and_half_width.1 > existing.1,
                };
                if replace {
                    max_half_width = Some(center_and_half_width);
                }
            }
        }
        max_half_width.map(|(center_inline, half_width)| match side {
            // The contour is clipped to the margin box, so its edges never
            // extend beyond the rectangle's inline edges.
            FloatSide::InlineStart => (center_inline + half_width).min(rect_inline_end),
            FloatSide::InlineEnd => (center_inline - half_width).max(rect_inline_start),
        })
    }
}

/// Resolve a css-shapes shape radius against the reference box, mirroring the
/// conversion used for clip-path shape rendering.
fn resolve_shape_radius(
    radius: &GenericShapeRadius<style::values::computed::LengthPercentage>,
    center_inline: f32,
    center_block: f32,
    box_inline: f32,
    box_block: f32,
) -> f32 {
    let distance_to_min_inline = center_inline;
    let distance_to_max_inline = box_inline - center_inline;
    let distance_to_min_block = center_block;
    let distance_to_max_block = box_block - center_block;
    match radius {
        GenericShapeRadius::FarthestSide => distance_to_min_inline
            .max(distance_to_max_inline)
            .max(distance_to_min_block.max(distance_to_max_block)),
        GenericShapeRadius::ClosestSide => distance_to_min_inline
            .min(distance_to_max_inline)
            .min(distance_to_min_block.min(distance_to_max_block))
            .max(0.0),
        GenericShapeRadius::FarthestCorner => {
            let inline = distance_to_min_inline.max(distance_to_max_inline);
            let block = distance_to_min_block.max(distance_to_max_block);
            inline.hypot(block)
        },
        GenericShapeRadius::ClosestCorner => {
            let inline = distance_to_min_inline.min(distance_to_max_inline);
            let block = distance_to_min_block.min(distance_to_max_block);
            inline.hypot(block)
        },
        GenericShapeRadius::Length(length) => {
            // <https://www.w3.org/TR/css-shapes/#direction-agnostic-size>
            let basis = box_inline.hypot(box_block) / std::f32::consts::SQRT_2;
            length.0.resolve(Length::new(basis)).px()
        },
    }
}

/// Compute the geometry of a `circle()` or `ellipse()` basic shape in coordinates
/// relative to the reference box's own start corner. Returns
/// `(center_inline, center_block, radius_inline, radius_block)` in CSS pixels,
/// or `None` for shape types this module does not yet support.
fn basic_shape_geometry(
    shape: &BasicShape,
    box_inline: f32,
    box_block: f32,
) -> Option<(f32, f32, f32, f32)> {
    let (position, semiaxis_x, semiaxis_y) = match shape {
        BasicShape::Circle(circle) => (&circle.position, &circle.radius, &circle.radius),
        BasicShape::Ellipse(ellipse) => {
            (&ellipse.position, &ellipse.semiaxis_x, &ellipse.semiaxis_y)
        },
        _ => return None,
    };
    let position = match position {
        GenericPositionOrAuto::Position(position) => position.clone(),
        GenericPositionOrAuto::Auto => Position::center(),
    };
    let center_inline = position
        .horizontal
        .resolve(Length::new(box_inline))
        .px();
    let center_block = position.vertical.resolve(Length::new(box_block)).px();
    let radius_inline = resolve_shape_radius(
        semiaxis_x,
        center_inline,
        center_block,
        box_inline,
        box_block,
    );
    let radius_block = resolve_shape_radius(
        semiaxis_y,
        center_inline,
        center_block,
        box_inline,
        box_block,
    );
    Some((center_inline, center_block, radius_inline, radius_block))
}

/// Resolve a `shape-outside` basic shape into a [`ShapeContour`] in BFC
/// coordinates. `reference_box_start_inline`/`reference_box_start_block` are the
/// position of the reference box's start corner in BFC coordinates and
/// `reference_box_inline`/`reference_box_block` its dimensions. `shape_margin`
/// inflates the contour. Returns `None` for unsupported shape types.
pub(crate) fn resolve_contour(
    shape: &BasicShape,
    reference_box_start_inline: Au,
    reference_box_start_block: Au,
    reference_box_inline: Au,
    reference_box_block: Au,
    shape_margin: Au,
    inline_flipped: bool,
) -> Option<ShapeContour> {
    let (center_inline, center_block, radius_inline, radius_block) = basic_shape_geometry(
        shape,
        reference_box_inline.to_f32_px(),
        reference_box_block.to_f32_px(),
    )?;
    // css-shapes positions are physical (the `right` keyword means physical
    // right), so the resolved center is a physical-x offset from the reference
    // box's left edge. Logical inline coordinates run opposite to physical x
    // when the inline axis is flipped (rtl): the logical start corner is the
    // inline-start (physical right) edge, so a physical offset of `x` from the
    // box's left edge is a logical offset of `inline_size - x` from its start.
    let center_inline = if inline_flipped {
        reference_box_inline.to_f32_px() - center_inline
    } else {
        center_inline
    };
    Some(ShapeContour::Ellipse {
        center_inline: reference_box_start_inline + Au::from_f32_px(center_inline),
        center_block: reference_box_start_block + Au::from_f32_px(center_block),
        radius_inline: Au::from_f32_px(radius_inline) + shape_margin,
        radius_block: Au::from_f32_px(radius_block) + shape_margin,
    })
}
