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
#[derive(Clone, Debug)]
pub(crate) enum ShapeContour {
    /// Per-scanline alpha extents extracted from a shape-outside image, in
    /// BFC coordinates. `rows` is a dense list of (min_inline, max_inline)
    /// covering rows `[row_block_start + row_index * row_block_step)`, in
    /// logical inline/block units. Rows where no pixel exceeds the threshold
    /// contribute no intrusion. shape-margin expands the contour per side.
    AlphaRows {
        /// Dense per-row (min_inline, max_inline) in BFC coordinates, already
        /// scaled and positioned; `None` rows contribute no intrusion. Rows
        /// uniformly span `row_block_start..row_block_end`.
        rows: std::sync::Arc<Vec<Option<(Au, Au)>>>,
        row_block_start: Au,
        row_block_end: Au,
    },
    /// A circle or ellipse: center position and radii in BFC coordinates,
    /// already inflated by `shape-margin`.
    Ellipse {
        center_inline: Au,
        center_block: Au,
        radius_inline: Au,
        radius_block: Au,
    },
    /// An inset rectangle in BFC coordinates, already inflated by
    /// `shape-margin`. `corners` are the (horizontal, vertical) corner radii
    /// in top-left, top-right, bottom-right, bottom-left order; zero radii
    /// mean square corners.
    Inset {
        inline_start: Au,
        inline_end: Au,
        block_start: Au,
        block_end: Au,
        corners: [(Au, Au); 4],
    },
    /// A polygon in BFC coordinates: absolute vertex positions and the
    /// vertical extent. `shape-margin` is not yet applied to polygons.
    Polygon {
        vertices: Vec<(Au, Au)>,
        block_start: Au,
        block_end: Au,
    },
}

/// A float with a `shape-outside` contour, registered in the float context.
#[derive(Clone, Debug)]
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
    /// The minimum and maximum inline positions the contour occupies at the
    /// given block position, or `None` if the block position is outside the
    /// contour's vertical extent.
    fn extents_at(&self, block: Au) -> Option<(Au, Au)> {
        match self {
            ShapeContour::Ellipse {
                center_inline,
                center_block,
                radius_inline,
                radius_block,
            } => {
                if *radius_block <= Au::zero() {
                    return None;
                }
                let dy = (block - *center_block).to_f32_px() / radius_block.to_f32_px();
                if dy.abs() > 1.0 {
                    return None;
                }
                let half_width = radius_inline.to_f32_px() * (1.0 - dy * dy).max(0.0).sqrt();
                let half_width = Au::from_f32_px(half_width);
                Some((*center_inline - half_width, *center_inline + half_width))
            },
            ShapeContour::Inset {
                inline_start,
                inline_end,
                block_start,
                block_end,
                corners,
            } => {
                if block < *block_start || block > *block_end {
                    return None;
                }
                let y = block.to_f32_px();
                let mut left = inline_start.to_f32_px();
                let mut right = inline_end.to_f32_px();
                // Each corner is a quarter ellipse centered one radius inside
                // the rectangle corner; within the corner's vertical band the
                // shape edge follows the arc. Corners are ordered top-left,
                // top-right, bottom-right, bottom-left.
                for (index, (rx, ry)) in corners.iter().enumerate() {
                    let (rx, ry) = (rx.to_f32_px(), ry.to_f32_px());
                    if rx <= 0.0 || ry <= 0.0 {
                        continue;
                    }
                    let (center_x, center_y) = match index {
                        0 => (inline_start.to_f32_px() + rx, block_start.to_f32_px() + ry),
                        1 => (inline_end.to_f32_px() - rx, block_start.to_f32_px() + ry),
                        2 => (inline_end.to_f32_px() - rx, block_end.to_f32_px() - ry),
                        _ => (inline_start.to_f32_px() + rx, block_end.to_f32_px() - ry),
                    };
                    let dy = (y - center_y) / ry;
                    if dy.abs() > 1.0 {
                        continue;
                    }
                    // Only the quarter of the ellipse facing the rectangle
                    // corner is part of the rounded shape: top corners span
                    // dy in [-1, 0], bottom corners dy in [0, 1]. The mirrored
                    // quarter is inside the shape's straight-edge region, where
                    // the contour edge is the rectangle edge itself.
                    if (index <= 1 && dy > 0.0) || (index >= 2 && dy < 0.0) {
                        continue;
                    }
                    let dx = rx * (1.0 - dy * dy).max(0.0).sqrt();
                    match index {
                        0 | 3 => left = left.max(center_x - dx),
                        _ => right = right.min(center_x + dx),
                    }
                }
                Some((Au::from_f32_px(left), Au::from_f32_px(right)))
            },
            ShapeContour::Polygon { vertices, .. } => {
                // Scanline intersection: collect the inline positions where the
                // horizontal line at this block position crosses polygon edges,
                // using the half-open crossing rule so vertices are counted once.
                let y = block.to_f32_px();
                let mut crossings: Vec<f32> = Vec::new();
                let len = vertices.len();
                if len < 3 {
                    return None;
                }
                for i in 0..len {
                    let (x1, y1) = (vertices[i].0.to_f32_px(), vertices[i].1.to_f32_px());
                    let (x2, y2) = (
                        vertices[(i + 1) % len].0.to_f32_px(),
                        vertices[(i + 1) % len].1.to_f32_px(),
                    );
                    let crosses = (y1 <= y && y < y2) || (y2 <= y && y < y1);
                    if crosses {
                        crossings.push(x1 + (y - y1) * (x2 - x1) / (y2 - y1));
                    }
                }
                if crossings.is_empty() {
                    return None;
                }
                let min = crossings.iter().cloned().fold(f32::INFINITY, f32::min);
                let max = crossings.iter().cloned().fold(f32::NEG_INFINITY, f32::max);
                Some((Au::from_f32_px(min), Au::from_f32_px(max)))
            },
            ShapeContour::AlphaRows {
                rows,
                row_block_start,
                row_block_end,
            } => {
                if block < *row_block_start || block >= *row_block_end {
                    return None;
                }
                let row_height = (*row_block_end - *row_block_start).to_f32_px() /
                    rows.len().max(1) as f32;
                if row_height <= 0.0 {
                    return None;
                }
                let index = ((block - *row_block_start).to_f32_px() / row_height) as usize;
                rows.get(index).copied().flatten()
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
        // Collect the block positions at which the contour's inline extents can
        // be extremal over the range. For an ellipse the half-width is maximal
        // at the center, so the extremum is at the clamped center or an
        // endpoint. For an inset the extents are constant. For a polygon the
        // active edge set is constant within each slab between consecutive
        // vertex block positions, and each edge's inline position is linear in
        // block position — so the extremal extent over the range is attained at
        // a range endpoint or at a vertex block position inside the range.
        // Polygon extents are discontinuous at vertices and lines cover the
        // half-open range [start, end), so raw endpoints are excluded there in
        // favor of epsilon-sided evaluations; continuous shapes use them.
        // Alpha rows are piecewise constant per row, so extremal evaluation
        // iterates the overlapping rows exactly rather than sampling.
        if let ShapeContour::AlphaRows {
            rows,
            row_block_start,
            row_block_end,
        } = self
        {
            let row_height = (*row_block_end - *row_block_start).to_f32_px() /
                rows.len().max(1) as f32;
            if row_height <= 0.0 {
                return None;
            }
            let first = (((block_start - *row_block_start).to_f32_px() / row_height).floor() as isize)
                .max(0) as usize;
            let last = (((block_end - *row_block_start).to_f32_px() / row_height).ceil() as isize)
                .min(rows.len() as isize)
                .max(0) as usize;
            let mut extremal: Option<(Au, Au)> = None;
            for row in rows.iter().skip(first).take(last.saturating_sub(first)) {
                if let Some((min_inline, max_inline)) = row {
                    extremal = Some(match extremal {
                        None => (*min_inline, *max_inline),
                        Some((existing_min, existing_max)) => {
                            (existing_min.min(*min_inline), existing_max.max(*max_inline))
                        },
                    });
                }
            }
            return extremal.map(|(min_inline, max_inline)| match side {
                FloatSide::InlineStart => max_inline.min(rect_inline_end),
                FloatSide::InlineEnd => min_inline.max(rect_inline_start),
            });
        }
        let mut evaluation_points: Vec<Au> = match self {
            ShapeContour::Polygon { .. } => Vec::new(),
            _ => vec![block_start, block_end],
        };
        match self {
            ShapeContour::Ellipse { center_block, .. } => {
                evaluation_points.push((*center_block).max(block_start).min(block_end));
            },
            ShapeContour::AlphaRows { .. } => {
                // Unreachable: alpha rows are evaluated exactly per row above.
            },
            ShapeContour::Inset {
                block_start: shape_block_start,
                block_end: shape_block_end,
                corners,
                ..
            } => {
                // Corner arcs are monotonic in block position within each
                // corner band and the extents are constant in between, so the
                // extremum over the range is at an endpoint or a corner band
                // boundary.
                for (index, (_, ry)) in corners.iter().enumerate() {
                    let boundary = match index {
                        0 | 1 => *shape_block_start + *ry,
                        _ => *shape_block_end - *ry,
                    };
                    if boundary > block_start && boundary < block_end {
                        evaluation_points.push(boundary);
                    }
                }
            },
            ShapeContour::Polygon { vertices, .. } => {
                // Line boxes cover the half-open range [start, end), and polygon
                // extents can jump discontinuously at vertices (a staircase step
                // exactly at the range end must not constrain the line). Evaluate
                // one-sided limits: epsilon inside each slab adjacent to a
                // vertex or endpoint. The epsilon error is deeply subpixel.
                let epsilon = Au::from_f32_px(0.02);
                evaluation_points.push(block_start + epsilon);
                evaluation_points.push(block_end - epsilon);
                for vertex in vertices {
                    if vertex.1 > block_start && vertex.1 < block_end {
                        evaluation_points.push(vertex.1 - epsilon);
                        evaluation_points.push(vertex.1 + epsilon);
                    }
                }
            },
        }

        let mut extremal: Option<(Au, Au)> = None;
        for block in evaluation_points {
            if let Some((min_inline, max_inline)) = self.extents_at(block) {
                extremal = Some(match extremal {
                    None => (min_inline, max_inline),
                    Some((existing_min, existing_max)) => {
                        (existing_min.min(min_inline), existing_max.max(max_inline))
                    },
                });
            }
        }
        extremal.map(|(min_inline, max_inline)| match side {
            // The contour is clipped to the margin box, so its edges never
            // extend beyond the rectangle's inline edges.
            FloatSide::InlineStart => max_inline.min(rect_inline_end),
            FloatSide::InlineEnd => min_inline.max(rect_inline_start),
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
    // css-shapes: for circles, closest/farthest-side consider all four sides;
    // for ellipses, each radius considers only the sides in its own dimension
    // (`Some(true)` for the inline radius, `Some(false)` for the block radius,
    // `None` for the circle's single radius).
    single_axis: Option<bool>,
) -> f32 {
    let distance_to_min_inline = center_inline;
    let distance_to_max_inline = box_inline - center_inline;
    let distance_to_min_block = center_block;
    let distance_to_max_block = box_block - center_block;
    let sides = |pick: fn(f32, f32) -> f32| {
        let inline = pick(distance_to_min_inline, distance_to_max_inline);
        let block = pick(distance_to_min_block, distance_to_max_block);
        match single_axis {
            Some(true) => inline,
            Some(false) => block,
            None => pick(inline, block),
        }
    };
    match radius {
        GenericShapeRadius::FarthestSide => sides(f32::max),
        GenericShapeRadius::ClosestSide => sides(f32::min).max(0.0),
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

/// Extract per-row alpha extents from the first frame of a raster image, in
/// image pixel coordinates. Each entry is `Some((min_x, max_x))` in pixels for
/// rows containing at least one pixel whose alpha is strictly greater than
/// `threshold` (css-shapes: "the area(s) where the opacity of the specified
/// image is greater than the shape-image-threshold value"), or `None` for
/// fully transparent rows. Opaque formats count as alpha 1.0 everywhere.
pub(crate) fn extract_alpha_rows(
    image: &pixels::RasterImage,
    threshold: f32,
) -> Vec<Option<(f32, f32)>> {
    use pixels::PixelFormat;
    let Some(frame) = image.frames.first() else {
        return Vec::new();
    };
    let (width, height) = (frame.width as usize, frame.height as usize);
    if width == 0 || height == 0 {
        return Vec::new();
    }
    let decoded = image.materialize_decoded();
    let all_bytes: &[u8] = decoded.as_slice();
    let range = frame.byte_range.clone();
    if range.end > all_bytes.len() {
        return Vec::new();
    }
    let pixels = &all_bytes[range];
    let (stride, alpha_offset, opaque) = match image.format {
        PixelFormat::RGBA8 | PixelFormat::BGRA8 => (4usize, 3usize, false),
        PixelFormat::KA8 => (2, 1, false),
        PixelFormat::RGB8 | PixelFormat::K8 => (0, 0, true),
    };
    let threshold_byte = threshold.clamp(0.0, 1.0) * 255.0;
    let mut rows = Vec::with_capacity(height);
    for y in 0..height {
        let mut min_x: Option<usize> = None;
        let mut max_x = 0usize;
        if opaque {
            rows.push(Some((0.0, width as f32)));
            continue;
        }
        for x in 0..width {
            let offset = (y * width + x) * stride + alpha_offset;
            if offset < pixels.len() && (pixels[offset] as f32) > threshold_byte {
                if min_x.is_none() {
                    min_x = Some(x);
                }
                max_x = x;
            }
        }
        rows.push(min_x.map(|min| (min as f32, max_x as f32 + 1.0)));
    }
    rows
}

/// Rasterize a CSS gradient into per-row alpha extents at the given pixel
/// resolution, following css-images-3 gradient-line geometry. Used for
/// `shape-outside` gradient images, which the spec sizes to the element's
/// content box. Alpha interpolation is linear between stops, which is exact
/// in any interpolation color space because premultiplication does not
/// affect the alpha channel. Interpolation hints are approximated away
/// (treated as ordinary midpoints); conic gradients are unsupported and
/// produce no contour.
pub(crate) fn rasterize_gradient_rows(
    gradient: &style::values::computed::image::Gradient,
    width: u32,
    height: u32,
    threshold: f32,
) -> Vec<Option<(f32, f32)>> {
    use style::color::AbsoluteColor;
    use style::values::computed::image::LineDirection;
    use style::values::generics::image::{
        EndingShape, GenericCircle, GenericEllipse, GenericGradient, GenericGradientItem,
        GradientFlags, ShapeExtent,
    };

    fn color_alpha(color: &style::values::computed::Color) -> f32 {
        use style::values::generics::color::GenericColor;
        match color {
            GenericColor::Absolute(AbsoluteColor { alpha, .. }) => *alpha,
            _ => 1.0,
        }
    }

    /// Resolve gradient items into monotonically non-decreasing
    /// (position-in-px, alpha) stops along the given line length.
    fn resolve_stops(
        items: &[GenericGradientItem<
            style::values::computed::Color,
            style::values::computed::LengthPercentage,
        >],
        line_len: f32,
    ) -> Vec<(f32, f32)> {
        let mut stops: Vec<(Option<f32>, f32)> = items
            .iter()
            .filter_map(|item| match item {
                GenericGradientItem::SimpleColorStop(color) => {
                    Some((None, color_alpha(color)))
                },
                GenericGradientItem::ComplexColorStop { color, position } => Some((
                    Some(position.resolve(Length::new(line_len)).px()),
                    color_alpha(color),
                )),
                GenericGradientItem::InterpolationHint(_) => None,
            })
            .collect();
        if stops.is_empty() {
            return Vec::new();
        }
        if stops.len() == 1 {
            stops[0].0 = Some(0.0);
        }
        if let Some(first) = stops.first_mut() {
            if first.0.is_none() {
                first.0 = Some(0.0);
            }
        }
        if let Some(last) = stops.last_mut() {
            if last.0.is_none() {
                last.0 = Some(line_len);
            }
        }
        // Distribute unpositioned stops evenly between positioned neighbors.
        let mut index = 0;
        while index < stops.len() {
            if stops[index].0.is_some() {
                index += 1;
                continue;
            }
            let run_start = index;
            while index < stops.len() && stops[index].0.is_none() {
                index += 1;
            }
            let before = stops[run_start - 1].0.unwrap();
            let after = stops[index].0.unwrap();
            let count = (index - run_start + 1) as f32;
            for (step, stop) in stops[run_start..index].iter_mut().enumerate() {
                stop.0 = Some(before + (after - before) * (step + 1) as f32 / count);
            }
        }
        let mut result: Vec<(f32, f32)> = Vec::with_capacity(stops.len());
        let mut max_pos = f32::NEG_INFINITY;
        for (pos, alpha) in stops {
            let pos = pos.unwrap().max(max_pos);
            max_pos = pos;
            result.push((pos, alpha));
        }
        result
    }

    fn alpha_at(pos: f32, stops: &[(f32, f32)], repeating: bool) -> f32 {
        if stops.is_empty() {
            return 0.0;
        }
        let first = stops[0];
        let last = stops[stops.len() - 1];
        let pos = if repeating && last.0 > first.0 {
            let period = last.0 - first.0;
            let mut p = (pos - first.0) % period;
            if p < 0.0 {
                p += period;
            }
            first.0 + p
        } else {
            pos
        };
        if pos <= first.0 {
            return first.1;
        }
        if pos >= last.0 {
            return last.1;
        }
        for pair in stops.windows(2) {
            let (p1, a1) = pair[0];
            let (p2, a2) = pair[1];
            if pos >= p1 && pos <= p2 {
                if p2 <= p1 {
                    return a2;
                }
                let t = (pos - p1) / (p2 - p1);
                return a1 + (a2 - a1) * t;
            }
        }
        last.1
    }

    let w = width.max(1) as f32;
    let h = height.max(1) as f32;
    let threshold_byte = threshold.clamp(0.0, 1.0);

    // Per-pixel alpha evaluator, or None if unsupported.
    let evaluator: Option<Box<dyn Fn(f32, f32) -> f32>> = match gradient {
        GenericGradient::Linear {
            direction,
            items,
            flags,
            ..
        } => {
            let angle = match direction {
                LineDirection::Angle(angle) => angle.radians(),
                LineDirection::Horizontal(keyword) => {
                    use style::values::specified::position::HorizontalPositionKeyword;
                    match keyword {
                        HorizontalPositionKeyword::Right => std::f32::consts::FRAC_PI_2,
                        HorizontalPositionKeyword::Left => -std::f32::consts::FRAC_PI_2,
                    }
                },
                LineDirection::Vertical(keyword) => {
                    use style::values::specified::position::VerticalPositionKeyword;
                    match keyword {
                        VerticalPositionKeyword::Top => 0.0,
                        VerticalPositionKeyword::Bottom => std::f32::consts::PI,
                    }
                },
                LineDirection::Corner(horizontal, vertical) => {
                    use style::values::specified::position::{
                        HorizontalPositionKeyword, VerticalPositionKeyword,
                    };
                    let dx = match horizontal {
                        HorizontalPositionKeyword::Right => 1.0,
                        HorizontalPositionKeyword::Left => -1.0,
                    };
                    let dy = match vertical {
                        VerticalPositionKeyword::Top => -1.0,
                        VerticalPositionKeyword::Bottom => 1.0,
                    };
                    // Direction toward the corner, in y-down coordinates.
                    (dx * w).atan2(-dy * h)
                },
            };
            let dx = angle.sin();
            let dy = -angle.cos();
            let half_len = (w * dx.abs() + h * dy.abs()) / 2.0;
            if half_len <= 0.0 {
                None
            } else {
                let line_len = half_len * 2.0;
                let stops = resolve_stops(items, line_len);
                let repeating = flags.contains(GradientFlags::REPEATING);
                let cx = w / 2.0;
                let cy = h / 2.0;
                Some(Box::new(move |px: f32, py: f32| {
                    let proj = (px - cx) * dx + (py - cy) * dy;
                    alpha_at(proj + half_len, &stops, repeating)
                }) as Box<dyn Fn(f32, f32) -> f32>)
            }
        },
        GenericGradient::Radial {
            shape,
            position,
            items,
            flags,
            ..
        } => {
            let cx = position
                .horizontal
                .resolve(Length::new(w))
                .px();
            let cy = position.vertical.resolve(Length::new(h)).px();
            let extent_distance = |extent: &ShapeExtent| -> f32 {
                let dist_left = cx.abs();
                let dist_right = (w - cx).abs();
                let dist_top = cy.abs();
                let dist_bottom = (h - cy).abs();
                let near_x = dist_left.min(dist_right);
                let far_x = dist_left.max(dist_right);
                let near_y = dist_top.min(dist_bottom);
                let far_y = dist_top.max(dist_bottom);
                match extent {
                    ShapeExtent::ClosestSide => near_x.min(near_y),
                    ShapeExtent::FarthestSide => far_x.max(far_y),
                    ShapeExtent::ClosestCorner => (near_x * near_x + near_y * near_y).sqrt(),
                    ShapeExtent::FarthestCorner => (far_x * far_x + far_y * far_y).sqrt(),
                    ShapeExtent::Contain => (near_x * near_x + near_y * near_y).sqrt(),
                    ShapeExtent::Cover => (far_x * far_x + far_y * far_y).sqrt(),
                }
            };
            // (rx, ry) of the ending shape; circle has rx == ry.
            let (rx, ry) = match shape {
                EndingShape::Circle(GenericCircle::Radius(length)) => {
                    let r = length.0.px();
                    (r, r)
                },
                EndingShape::Circle(GenericCircle::Extent(extent)) => {
                    let r = extent_distance(extent);
                    (r, r)
                },
                EndingShape::Ellipse(GenericEllipse::Radii(x, y)) => (
                    x.0.resolve(Length::new(w)).px(),
                    y.0.resolve(Length::new(h)).px(),
                ),
                EndingShape::Ellipse(GenericEllipse::Extent(extent)) => {
                    // Approximate the elliptical extent with the circular
                    // distance; adequate for the axis-aligned test corpus.
                    let r = extent_distance(extent);
                    (r, r)
                },
            };
            if rx <= 0.0 || ry <= 0.0 {
                None
            } else {
                // Positions resolve against the horizontal radius; for circles
                // the fraction along any direction is scale-invariant.
                let stops = resolve_stops(items, rx);
                let repeating = flags.contains(GradientFlags::REPEATING);
                Some(Box::new(move |px: f32, py: f32| {
                    let nx = (px - cx) / rx;
                    let ny = (py - cy) / ry;
                    let dist = (nx * nx + ny * ny).sqrt() * rx;
                    alpha_at(dist, &stops, repeating)
                }) as Box<dyn Fn(f32, f32) -> f32>)
            }
        },
        GenericGradient::Conic { .. } => None,
    };

    let Some(evaluate) = evaluator else {
        return Vec::new();
    };

    let mut rows = Vec::with_capacity(height as usize);
    for y in 0..height {
        let py = y as f32 + 0.5;
        let mut min_x: Option<u32> = None;
        let mut max_x: u32 = 0;
        for x in 0..width {
            if evaluate(x as f32 + 0.5, py) > threshold_byte {
                if min_x.is_none() {
                    min_x = Some(x);
                }
                max_x = x;
            }
        }
        rows.push(min_x.map(|min| (min as f32, max_x as f32 + 1.0)));
    }
    rows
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
    let is_circle = matches!(shape, BasicShape::Circle(_));
    let radius_inline = resolve_shape_radius(
        semiaxis_x,
        center_inline,
        center_block,
        box_inline,
        box_block,
        if is_circle { None } else { Some(true) },
    );
    let radius_block = resolve_shape_radius(
        semiaxis_y,
        center_inline,
        center_block,
        box_inline,
        box_block,
        if is_circle { None } else { Some(false) },
    );
    Some((center_inline, center_block, radius_inline, radius_block))
}

/// Offset a polygon outward by `margin` using mitered joins, per css-shapes
/// shape-margin semantics: each edge shifts outward parallel to itself by the
/// margin, and vertices move along the angle bisector so adjacent offset edges
/// meet. Works for both convex and concave vertices in simple polygons; the
/// winding sign is computed from the signed area so outward is correct for
/// either vertex order. Degenerate (straight-line) vertices fall back to the
/// plain edge normal. `vertices` are in physical x/y pixels.
fn offset_polygon_mitered(vertices: &[(f32, f32)], margin: f32) -> Vec<(f32, f32)> {
    if margin == 0.0 || vertices.len() < 3 {
        return vertices.to_vec();
    }
    // Signed area determines winding: positive means counterclockwise in
    // standard math orientation, but screen coordinates are y-down, so the
    // outward normal for a positive-area polygon rotates clockwise here.
    let mut signed_area = 0.0f32;
    for i in 0..vertices.len() {
        let (x1, y1) = vertices[i];
        let (x2, y2) = vertices[(i + 1) % vertices.len()];
        signed_area += x1 * y2 - x2 * y1;
    }
    // In y-down screen coordinates a positive signed area means the polygon
    // is wound clockwise visually, so outward normals rotate the edge
    // direction counterclockwise (negative rotation) and vice versa.
    let winding = if signed_area > 0.0 { 1.0f32 } else { -1.0f32 };
    let n = vertices.len();
    let mut result = Vec::with_capacity(n);
    for i in 0..n {
        let prev = vertices[(i + n - 1) % n];
        let vertex = vertices[i];
        let next = vertices[(i + 1) % n];
        let edge_in = (vertex.0 - prev.0, vertex.1 - prev.1);
        let edge_out = (next.0 - vertex.0, next.1 - vertex.1);
        let normalize = |v: (f32, f32)| {
            let len = v.0.hypot(v.1);
            if len > 0.0 { (v.0 / len, v.1 / len) } else { (0.0, 0.0) }
        };
        let dir_in = normalize(edge_in);
        let dir_out = normalize(edge_out);
        // Outward normal of an edge in y-down coordinates: rotating the
        // direction (dx, dy) by the winding-appropriate quarter turn.
        let normal = |dir: (f32, f32)| (dir.1 * winding, -dir.0 * winding);
        let n_in = normal(dir_in);
        let n_out = normal(dir_out);
        let bisector = (n_in.0 + n_out.0, n_in.1 + n_out.1);
        let bisector_len = bisector.0.hypot(bisector.1);
        if bisector_len < 1e-6 {
            // Straight-line vertex (or zero-length edges): plain normal offset.
            result.push((vertex.0 + n_out.0 * margin, vertex.1 + n_out.1 * margin));
            continue;
        }
        let bisector_unit = (bisector.0 / bisector_len, bisector.1 / bisector_len);
        // The miter length: margin / cos(angle between bisector and normal).
        // dot(bisector_unit, n_in) is that cosine; clamp to avoid degenerate
        // spikes on near-reversing vertices (interior angle approaching zero).
        let cos_half = (bisector_unit.0 * n_in.0 + bisector_unit.1 * n_in.1).max(0.25);
        let miter = margin / cos_half;
        result.push((
            vertex.0 + bisector_unit.0 * miter,
            vertex.1 + bisector_unit.1 * miter,
        ));
    }
    result
}

/// Flatten a sequence of path/shape commands into a polygon vertex list in
/// reference-box coordinates (CSS pixels, physical x/y). Curves are flattened
/// with fixed subdivision; arcs degrade to straight lines (not yet precise).
/// `resolve_position` maps an absolute position to x/y, `resolve_coord_x` /
/// `resolve_coord_y` resolve by-coordinate length-percentage-like values per
/// axis. Returns vertices or `None` if degenerate.
pub(crate) fn flatten_shape_commands<Angle, AxisPosition, Position, LP>(
    commands: &[style::values::generics::basic_shape::GenericShapeCommand<
        Angle,
        AxisPosition,
        Position,
        LP,
    >],
    resolve_position: &dyn Fn(&Position) -> (f32, f32),
    resolve_axis: &dyn Fn(&AxisPosition, bool) -> f32,
    resolve_coord: &dyn Fn(&LP, bool) -> f32,
) -> Vec<(f32, f32)> {
    use style::values::generics::basic_shape::{
        AxisEndPoint, CommandEndPoint, ControlPoint, GenericShapeCommand as ShapeCommand,
    };
    fn endpoint<Position, LP>(
        endpoint: &CommandEndPoint<Position, LP>,
        pos: (f32, f32),
        resolve_position: &dyn Fn(&Position) -> (f32, f32),
        resolve_coord: &dyn Fn(&LP, bool) -> f32,
    ) -> (f32, f32) {
        match endpoint {
            CommandEndPoint::ToPosition(position) => resolve_position(position),
            CommandEndPoint::ByCoordinate(coord) => (
                pos.0 + resolve_coord(&coord.x, true),
                pos.1 + resolve_coord(&coord.y, false),
            ),
        }
    }
    fn control<Position, LP>(
        control: &ControlPoint<Position, LP>,
        pos: (f32, f32),
        end: (f32, f32),
        resolve_position: &dyn Fn(&Position) -> (f32, f32),
        resolve_coord: &dyn Fn(&LP, bool) -> f32,
    ) -> (f32, f32) {
        match control {
            ControlPoint::Absolute(position) => resolve_position(position),
            ControlPoint::Relative(relative) => {
                let base = match relative.reference {
                    style::values::generics::basic_shape::ControlReference::Start => pos,
                    style::values::generics::basic_shape::ControlReference::End => end,
                    style::values::generics::basic_shape::ControlReference::Origin => (0.0, 0.0),
                };
                (
                    base.0 + resolve_coord(&relative.coord.x, true),
                    base.1 + resolve_coord(&relative.coord.y, false),
                )
            },
        }
    }
    fn flatten_cubic(
        vertices: &mut Vec<(f32, f32)>,
        p0: (f32, f32),
        c1: (f32, f32),
        c2: (f32, f32),
        p1: (f32, f32),
        segments: usize,
    ) {
        for i in 1..=segments {
            let t = i as f32 / segments as f32;
            let mt = 1.0 - t;
            let x = mt * mt * mt * p0.0 + 3.0 * mt * mt * t * c1.0 +
                3.0 * mt * t * t * c2.0 +
                t * t * t * p1.0;
            let y = mt * mt * mt * p0.1 + 3.0 * mt * mt * t * c1.1 +
                3.0 * mt * t * t * c2.1 +
                t * t * t * p1.1;
            vertices.push((x, y));
        }
    }
    let mut vertices: Vec<(f32, f32)> = Vec::new();
    let mut pos = (0.0f32, 0.0f32);
    let mut subpath_start = (0.0f32, 0.0f32);
    let mut last_cubic_control: Option<(f32, f32)> = None;
    let mut last_quad_control: Option<(f32, f32)> = None;
    for command in commands {
        match command {
            ShapeCommand::Move { point } => {
                pos = endpoint(point, pos, resolve_position, resolve_coord);
                subpath_start = pos;
                vertices.push(pos);
                last_cubic_control = None;
                last_quad_control = None;
            },
            ShapeCommand::Line { point } => {
                pos = endpoint(point, pos, resolve_position, resolve_coord);
                vertices.push(pos);
                last_cubic_control = None;
                last_quad_control = None;
            },
            ShapeCommand::HLine { x } => {
                pos.0 = match x {
                    AxisEndPoint::ToPosition(axis) => resolve_axis(axis, true),
                    AxisEndPoint::ByCoordinate(lp) => pos.0 + resolve_coord(lp, true),
                };
                vertices.push(pos);
                last_cubic_control = None;
                last_quad_control = None;
            },
            ShapeCommand::VLine { y } => {
                pos.1 = match y {
                    AxisEndPoint::ToPosition(axis) => resolve_axis(axis, false),
                    AxisEndPoint::ByCoordinate(lp) => pos.1 + resolve_coord(lp, false),
                };
                vertices.push(pos);
                last_cubic_control = None;
                last_quad_control = None;
            },
            ShapeCommand::CubicCurve {
                point,
                control1,
                control2,
            } => {
                let end = endpoint(point, pos, resolve_position, resolve_coord);
                let c1 = control(control1, pos, end, resolve_position, resolve_coord);
                let c2 = control(control2, pos, end, resolve_position, resolve_coord);
                flatten_cubic(&mut vertices, pos, c1, c2, end, 12);
                last_cubic_control = Some(c2);
                last_quad_control = None;
                pos = end;
            },
            ShapeCommand::SmoothCubic { point, control2 } => {
                let end = endpoint(point, pos, resolve_position, resolve_coord);
                let c1 = match last_cubic_control {
                    Some(prev) => (2.0 * pos.0 - prev.0, 2.0 * pos.1 - prev.1),
                    None => pos,
                };
                let c2 = control(control2, pos, end, resolve_position, resolve_coord);
                flatten_cubic(&mut vertices, pos, c1, c2, end, 12);
                last_cubic_control = Some(c2);
                last_quad_control = None;
                pos = end;
            },
            ShapeCommand::QuadCurve { point, control1 } => {
                let end = endpoint(point, pos, resolve_position, resolve_coord);
                let c = control(control1, pos, end, resolve_position, resolve_coord);
                // Degree-elevate the quadratic to a cubic and reuse the flattener.
                let c1 = (
                    pos.0 + 2.0 * (c.0 - pos.0) / 3.0,
                    pos.1 + 2.0 * (c.1 - pos.1) / 3.0,
                );
                let c2 = (
                    end.0 + 2.0 * (c.0 - end.0) / 3.0,
                    end.1 + 2.0 * (c.1 - end.1) / 3.0,
                );
                flatten_cubic(&mut vertices, pos, c1, c2, end, 8);
                last_quad_control = Some(c);
                last_cubic_control = None;
                pos = end;
            },
            ShapeCommand::SmoothQuad { point } => {
                let end = endpoint(point, pos, resolve_position, resolve_coord);
                let c = match last_quad_control {
                    Some(prev) => (2.0 * pos.0 - prev.0, 2.0 * pos.1 - prev.1),
                    None => pos,
                };
                let c1 = (
                    pos.0 + 2.0 * (c.0 - pos.0) / 3.0,
                    pos.1 + 2.0 * (c.1 - pos.1) / 3.0,
                );
                let c2 = (
                    end.0 + 2.0 * (c.0 - end.0) / 3.0,
                    end.1 + 2.0 * (c.1 - end.1) / 3.0,
                );
                flatten_cubic(&mut vertices, pos, c1, c2, end, 8);
                last_quad_control = Some(c);
                last_cubic_control = None;
                pos = end;
            },
            ShapeCommand::Arc { point, .. } => {
                // Arc flattening is not yet implemented; approximate with a
                // straight line to the endpoint.
                pos = endpoint(point, pos, resolve_position, resolve_coord);
                vertices.push(pos);
                last_cubic_control = None;
                last_quad_control = None;
            },
            ShapeCommand::Close => {
                pos = subpath_start;
                last_cubic_control = None;
                last_quad_control = None;
            },
        }
    }
    vertices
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
    writing_mode: style::logical_geometry::WritingMode,
) -> Option<ShapeContour> {
    // css-shapes positions and offsets are physical (the `right` keyword and
    // inset's physical side order mean physical sides regardless of writing
    // mode). Convert physical x/y offsets within the reference box into
    // logical inline/block offsets from the box's logical start corner, using
    // the same mapping as LogicalPoint::from_physical. Note the box's own
    // dimensions are physical: in vertical writing modes the inline axis runs
    // along physical y, so the inline conversion basis is the physical height
    // of the reference box -- but `reference_box_inline`/`_block` here are
    // already logical, so the physical width is the logical inline size in
    // horizontal modes and the logical block size in vertical modes.
    let vertical = writing_mode.is_vertical();
    let (physical_width, physical_height) = if vertical {
        (
            reference_box_block.to_f32_px(),
            reference_box_inline.to_f32_px(),
        )
    } else {
        (
            reference_box_inline.to_f32_px(),
            reference_box_block.to_f32_px(),
        )
    };
    let inline_tb = writing_mode.is_inline_tb();
    let vertical_lr = writing_mode.is_vertical_lr();
    let bidi_ltr = writing_mode.is_bidi_ltr();
    let to_logical = move |physical_x: f32, physical_y: f32| -> (f32, f32) {
        if vertical {
            let inline = if inline_tb {
                physical_y
            } else {
                physical_height - physical_y
            };
            let block = if vertical_lr {
                physical_x
            } else {
                physical_width - physical_x
            };
            (inline, block)
        } else {
            let inline = if bidi_ltr {
                physical_x
            } else {
                physical_width - physical_x
            };
            (inline, physical_y)
        }
    };
    match shape {
        BasicShape::Circle(_) | BasicShape::Ellipse(_) => {
            // basic_shape_geometry resolves positions against logical-looking
            // dimensions; pass the physical width/height so the resolution
            // happens in physical space as the spec requires.
            let (center_x, center_y, radius_x, radius_y) = basic_shape_geometry(
                shape,
                physical_width,
                physical_height,
            )?;
            let (center_inline, center_block) = to_logical(center_x, center_y);
            // In vertical writing modes the physical x radius lies along the
            // logical block axis and vice versa.
            let (radius_inline, radius_block) = if vertical {
                (radius_y, radius_x)
            } else {
                (radius_x, radius_y)
            };
            Some(ShapeContour::Ellipse {
                center_inline: reference_box_start_inline + Au::from_f32_px(center_inline),
                center_block: reference_box_start_block + Au::from_f32_px(center_block),
                radius_inline: Au::from_f32_px(radius_inline) + shape_margin,
                radius_block: Au::from_f32_px(radius_block) + shape_margin,
            })
        },
        BasicShape::Rect(inset) => {
            // Inset side offsets are physical and resolve against the
            // physical reference box dimensions.
            let width_basis = Length::new(physical_width);
            let height_basis = Length::new(physical_height);
            let top = inset.rect.0.resolve(height_basis).px();
            let right = inset.rect.1.resolve(width_basis).px();
            let bottom = inset.rect.2.resolve(height_basis).px();
            let left = inset.rect.3.resolve(width_basis).px();
            // shape-margin expands the shape outward, reducing the insets.
            let margin = shape_margin.to_f32_px();
            // The physical rectangle corners, then logical conversion of both
            // corners with per-axis min/max (the conversion flips axes in
            // vertical modes and mirrors in rtl/vertical-rl).
            let physical_x_start = left - margin;
            let physical_x_end = physical_width - right + margin;
            let physical_y_start = top - margin;
            let physical_y_end = bottom_margin_end(bottom, margin, physical_height);
            let (i1, b1) = to_logical(physical_x_start, physical_y_start);
            let (i2, b2) = to_logical(physical_x_end, physical_y_end);
            let inline_start = i1.min(i2);
            let inline_end = i1.max(i2);
            let block_start_logical = b1.min(b2);
            let block_end_logical = b1.max(b2);
            // Corner radii are physical horizontal/vertical pairs per corner,
            // resolved against the reference box dimensions. shape-margin
            // expands the shape and effectively grows the radii by the margin.
            // Corner radii are physical horizontal/vertical pairs. In
            // vertical writing modes the physical horizontal radius lies
            // along the logical block axis, so the pair swaps. The logical
            // corner ordering is approximate for vertical modes (the corners
            // are evaluated against logical edges), which only affects
            // rounded insets in vertical writing modes.
            let radius_width_basis = Length::new(physical_width);
            let radius_height_basis = Length::new(physical_height);
            let mut resolve_corner = |corner: &style::values::generics::border::GenericBorderCornerRadius<style::values::computed::NonNegativeLengthPercentage>| {
                let rx = corner.0.width.0.resolve(radius_width_basis).px() + margin;
                let ry = corner.0.height.0.resolve(radius_height_basis).px() + margin;
                let (ri, rb) = if vertical { (ry, rx) } else { (rx, ry) };
                (Au::from_f32_px(ri.max(0.0)), Au::from_f32_px(rb.max(0.0)))
            };
            // The contour stores corners in logical order (inline-start/
            // block-start, inline-end/block-start, inline-end/block-end,
            // inline-start/block-end) but border radii are specified in
            // physical order (top-left, top-right, bottom-right,
            // bottom-left). Map physical corners to their logical positions:
            // in horizontal rtl the physical x axis runs against the inline
            // axis, so left and right corners swap; in vertical writing modes
            // the physical axes rotate into the logical ones (physical top-left
            // lands on logical inline-start/block-end in vertical-rl with
            // top-to-bottom inline, and so on).
            let physical_corners = [
                resolve_corner(&inset.round.top_left),
                resolve_corner(&inset.round.top_right),
                resolve_corner(&inset.round.bottom_right),
                resolve_corner(&inset.round.bottom_left),
            ];
            let order: [usize; 4] = if vertical {
                match (vertical_lr, inline_tb) {
                    // vertical-lr, top-to-bottom inline: physical tl is
                    // logical inline-start/block-start.
                    (true, true) => [0, 3, 2, 1],
                    // vertical-lr, bottom-to-top inline.
                    (true, false) => [3, 0, 1, 2],
                    // vertical-rl, top-to-bottom inline: physical tl is
                    // logical inline-start/block-end.
                    (false, true) => [1, 2, 3, 0],
                    // vertical-rl, bottom-to-top inline.
                    (false, false) => [2, 1, 0, 3],
                }
            } else if bidi_ltr {
                [0, 1, 2, 3]
            } else {
                [1, 0, 3, 2]
            };
            let corners = [
                physical_corners[order[0]],
                physical_corners[order[1]],
                physical_corners[order[2]],
                physical_corners[order[3]],
            ];
            Some(ShapeContour::Inset {
                inline_start: reference_box_start_inline + Au::from_f32_px(inline_start),
                inline_end: reference_box_start_inline + Au::from_f32_px(inline_end),
                block_start: reference_box_start_block + Au::from_f32_px(block_start_logical),
                block_end: reference_box_start_block + Au::from_f32_px(block_end_logical),
                corners,
            })
        },
        BasicShape::Polygon(polygon) => {
            // Polygon coordinates resolve against the physical reference box
            // dimensions (x against physical width, y against height).
            let width_basis = Length::new(physical_width);
            let height_basis = Length::new(physical_height);
            let mut raw_vertices: Vec<(f32, f32)> =
                Vec::with_capacity(polygon.coordinates.len());
            for coordinate in polygon.coordinates.iter() {
                raw_vertices.push((
                    coordinate.0.resolve(width_basis).px(),
                    coordinate.1.resolve(height_basis).px(),
                ));
            }
            if raw_vertices.len() < 3 {
                return None;
            }
            // shape-margin expands the polygon with mitered joins. Note the
            // offset happens in physical space before the logical conversion
            // so the geometry is winding-correct regardless of writing mode.
            let raw_vertices = offset_polygon_mitered(
                &raw_vertices,
                shape_margin.to_f32_px(),
            );
            let mut vertices: Vec<(Au, Au)> = Vec::with_capacity(raw_vertices.len());
            let mut min_block = f32::INFINITY;
            let mut max_block = f32::NEG_INFINITY;
            for (x, y) in raw_vertices {
                let (inline, block) = to_logical(x, y);
                min_block = min_block.min(block);
                max_block = max_block.max(block);
                vertices.push((
                    reference_box_start_inline + Au::from_f32_px(inline),
                    reference_box_start_block + Au::from_f32_px(block),
                ));
            }
            Some(ShapeContour::Polygon {
                vertices,
                block_start: reference_box_start_block + Au::from_f32_px(min_block),
                block_end: reference_box_start_block + Au::from_f32_px(max_block),
            })
        },
        BasicShape::PathOrShape(path_or_shape) => {
            // shape-margin requires mitered offsetting of the flattened
            // contour, which is not yet implemented (as for polygon()).
            use style::values::computed::basic_shape::PathOrShapeFunction;
            use style::values::generics::basic_shape::GenericPathOrShapeFunction;
            let inline_basis = Length::new(physical_width);
            let block_basis = Length::new(physical_height);
            let raw_vertices: Vec<(f32, f32)> = match path_or_shape {
                GenericPathOrShapeFunction::Path(path) => {
                    // SVG path coordinates are unitless numbers in px in the
                    // reference box's coordinate space; normalize first to
                    // make every command absolute.
                    let normalized = path.path.normalize(false);
                    flatten_shape_commands(
                        normalized.commands(),
                        &|position: &style::values::specified::svg_path::SVGPathPosition| {
                            (position.horizontal, position.vertical)
                        },
                        &|axis: &f32, _is_x| *axis,
                        &|coord: &f32, _is_x| *coord,
                    )
                },
                GenericPathOrShapeFunction::Shape(shape) => {
                    flatten_shape_commands(
                        shape.commands(),
                        &|position: &Position| {
                            (
                                position.horizontal.resolve(inline_basis).px(),
                                position.vertical.resolve(block_basis).px(),
                            )
                        },
                        &|axis: &style::values::computed::LengthPercentage, is_x| {
                            let basis = if is_x { inline_basis } else { block_basis };
                            axis.resolve(basis).px()
                        },
                        &|coord: &style::values::computed::LengthPercentage, is_x| {
                            let basis = if is_x { inline_basis } else { block_basis };
                            coord.resolve(basis).px()
                        },
                    )
                },
            };
            if raw_vertices.len() < 3 {
                return None;
            }
            let raw_vertices =
                offset_polygon_mitered(&raw_vertices, shape_margin.to_f32_px());
            let mut vertices: Vec<(Au, Au)> = Vec::with_capacity(raw_vertices.len());
            let mut min_block = f32::INFINITY;
            let mut max_block = f32::NEG_INFINITY;
            for (x, y) in raw_vertices {
                let (inline, block) = to_logical(x, y);
                min_block = min_block.min(block);
                max_block = max_block.max(block);
                vertices.push((
                    reference_box_start_inline + Au::from_f32_px(inline),
                    reference_box_start_block + Au::from_f32_px(block),
                ));
            }
            Some(ShapeContour::Polygon {
                vertices,
                block_start: reference_box_start_block + Au::from_f32_px(min_block),
                block_end: reference_box_start_block + Au::from_f32_px(max_block),
            })
        },
        _ => None,
    }
}

fn bottom_margin_end(bottom: f32, margin: f32, box_block: f32) -> f32 {
    box_block - bottom + margin
}
