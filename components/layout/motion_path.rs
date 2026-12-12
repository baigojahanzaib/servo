/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! CSS Motion Path (css-motion-1): resolve `offset-path`/`offset-distance`/
//! `offset-rotate`/`offset-anchor` into a transform applied after layout.
//! Lane 1 implements the `path()` basic-shape lane; `ray()`, `url()`,
//! `coord-box` geometry and `offset-position` are future work.

use app_units::Au;
use euclid::Angle as EuclidAngle;
use style::properties::ComputedValues;
use style::values::computed::Length;
use style::values::computed::basic_shape::BasicShape;
use style::values::computed::motion::OffsetRotate;
use style::values::generics::basic_shape::GenericPathOrShapeFunction;
use style::values::generics::motion::{GenericOffsetPath, GenericOffsetPathFunction, RaySize};
use style::values::generics::position::GenericPositionOrAuto;
use webrender_api::units::LayoutTransform;

use style::values::specified::motion::CoordBox;

use crate::flow::shape_outside::flatten_shape_commands;
use crate::fragment_tree::BoxFragment;
use crate::geom::PhysicalSides;

/// Flatten the `path()` of a computed `offset-path` into a physical-space
/// polyline (px, relative to the element's normal position), returning the
/// vertices plus whether the path closes back to its start.
fn flatten_offset_path(
    shape: &BasicShape,
    reference_width: f32,
    reference_height: f32,
) -> Option<(Vec<(f32, f32)>, bool)> {
    match shape {
        BasicShape::PathOrShape(path_or_shape) => {
            match path_or_shape {
                GenericPathOrShapeFunction::Path(path) => {
                    let normalized = path.path.normalize(false);
                    let closed = normalized.commands().iter().any(|command| {
                        matches!(
                            command,
                            style::values::generics::basic_shape::GenericShapeCommand::Close
                        )
                    });
                    let vertices = flatten_shape_commands(
                        normalized.commands(),
                        &|position: &style::values::specified::svg_path::SVGPathPosition| {
                            (position.horizontal, position.vertical)
                        },
                        &|axis: &f32, _is_x| *axis,
                        &|coord: &f32, _is_x| *coord,
                    );
                    if vertices.len() < 2 {
                        return None;
                    }
                    Some((vertices, closed))
                },
                GenericPathOrShapeFunction::Shape(shape) => {
                    // shape() commands carry CSS length-percentages resolving
                    // against the reference box, unlike path()'s unitless
                    // user units.
                    let width_len = Length::new(reference_width);
                    let height_len = Length::new(reference_height);
                    let closed = shape.commands().iter().any(|command| {
                        matches!(
                            command,
                            style::values::generics::basic_shape::GenericShapeCommand::Close
                        )
                    });
                    let vertices = flatten_shape_commands(
                        shape.commands(),
                        &|position: &style::values::computed::Position| {
                            (
                                position.horizontal.resolve(width_len).px(),
                                position.vertical.resolve(height_len).px(),
                            )
                        },
                        &|axis: &style::values::computed::LengthPercentage, is_x| {
                            axis.resolve(if is_x { width_len } else { height_len }).px()
                        },
                        &|coord: &style::values::computed::LengthPercentage, is_x| {
                            coord
                                .resolve(if is_x { width_len } else { height_len })
                                .px()
                        },
                    );
                    if vertices.len() < 2 {
                        return None;
                    }
                    Some((vertices, closed))
                },
            }
        },
        BasicShape::Polygon(polygon) => {
            let width_len = Length::new(reference_width);
            let height_len = Length::new(reference_height);
            let vertices: Vec<(f32, f32)> = polygon
                .coordinates
                .iter()
                .map(|coord| {
                    (
                        coord.0.resolve(width_len).px(),
                        coord.1.resolve(height_len).px(),
                    )
                })
                .collect();
            if vertices.len() < 3 {
                return None;
            }
            Some((vertices, true))
        },
        BasicShape::Circle(circle) => {
            let (cx, cy) = resolve_position(&circle.position, reference_width, reference_height);
            let radius = resolve_shape_radius(
                &circle.radius,
                cx,
                reference_width,
                cy.min(reference_height - cy).max(cy),
                0.0,
                false,
            );
            // For circles closest/farthest-side consider all four sides.
            let radius = match &circle.radius {
                style::values::generics::basic_shape::GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_width)).px().max(0.0)
                },
                style::values::generics::basic_shape::GenericShapeRadius::FarthestSide => cx
                    .max(reference_width - cx)
                    .max(cy)
                    .max(reference_height - cy),
                style::values::generics::basic_shape::GenericShapeRadius::ClosestSide => cx
                    .min(reference_width - cx)
                    .min(cy)
                    .min(reference_height - cy)
                    .max(0.0),
                _ => radius?,
            };
            Some((sample_ellipse(cx, cy, radius, radius), true))
        },
        BasicShape::Ellipse(ellipse) => {
            let (cx, cy) = resolve_position(&ellipse.position, reference_width, reference_height);
            // Per-dimension sides only (the shape-outside radius rule).
            let rx = match &ellipse.semiaxis_x {
                style::values::generics::basic_shape::GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_width)).px().max(0.0)
                },
                style::values::generics::basic_shape::GenericShapeRadius::FarthestSide => {
                    cx.max(reference_width - cx)
                },
                style::values::generics::basic_shape::GenericShapeRadius::ClosestSide => {
                    cx.min(reference_width - cx).max(0.0)
                },
                _ => return None,
            };
            let ry = match &ellipse.semiaxis_y {
                style::values::generics::basic_shape::GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_height)).px().max(0.0)
                },
                style::values::generics::basic_shape::GenericShapeRadius::FarthestSide => {
                    cy.max(reference_height - cy)
                },
                style::values::generics::basic_shape::GenericShapeRadius::ClosestSide => {
                    cy.min(reference_height - cy).max(0.0)
                },
                _ => return None,
            };
            Some((sample_ellipse(cx, cy, rx, ry), true))
        },
        BasicShape::Rect(rect) => {
            let width_len = Length::new(reference_width);
            let height_len = Length::new(reference_height);
            let top = rect.rect.0.resolve(height_len).px();
            let right = reference_width - rect.rect.1.resolve(width_len).px();
            let bottom = reference_height - rect.rect.2.resolve(height_len).px();
            let left = rect.rect.3.resolve(width_len).px();
            if right - left <= 0.0 || bottom - top <= 0.0 {
                return None;
            }
            // Corner radii percentages resolve against the rectangle's own
            // dimensions, per the border-radius model css-shapes references.
            let rect_width_len = Length::new(right - left);
            let rect_height_len = Length::new(bottom - top);
            let corner = |corner: &style::values::computed::BorderCornerRadius| {
                (
                    corner.0.width.0.resolve(rect_width_len).px(),
                    corner.0.height.0.resolve(rect_height_len).px(),
                )
            };
            let tl = corner(&rect.round.top_left);
            let tr = corner(&rect.round.top_right);
            let br = corner(&rect.round.bottom_right);
            let bl = corner(&rect.round.bottom_left);
            Some((
                flatten_rounded_rect(left, top, right, bottom, tl, tr, br, bl),
                true,
            ))
        },
        _ => None,
    }
}

/// Flatten a rounded-rect perimeter into a closed clockwise polyline starting
/// at the top-left corner, per css-motion-1's initial-point rule for rect-like
/// shapes. Corners are quarter ellipses sampled densely enough that tangent
/// error stays subpixel.
fn flatten_rounded_rect(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    tl: (f32, f32),
    tr: (f32, f32),
    br: (f32, f32),
    bl: (f32, f32),
) -> Vec<(f32, f32)> {
    const CORNER_SEGMENTS: usize = 24;
    let mut vertices = Vec::new();
    // Corner arcs, clockwise. Each arc is parameterized by the quarter of the
    // ellipse facing outward from the rect corner.
    let mut arc = |cx: f32,
                   cy: f32,
                   rx: f32,
                   ry: f32,
                   start: f32,
                   end: f32,
                   vertices: &mut Vec<(f32, f32)>| {
        if rx <= 0.0 || ry <= 0.0 {
            vertices.push((cx, cy));
            return;
        }
        for i in 0..=CORNER_SEGMENTS {
            let t = start + (end - start) * (i as f32) / (CORNER_SEGMENTS as f32);
            vertices.push((cx + rx * t.cos(), cy + ry * t.sin()));
        }
    };
    use std::f32::consts::PI;
    // Start at the top-left corner arc (center inset by radii), then clockwise.
    vertices.push((left + tl.0.max(0.0).min(0.0), top));
    vertices.pop();
    // top-left arc: from angle PI..PI/2 going clockwise means decreasing angle
    // in standard orientation but y-down flips it; use direct construction:
    // arc from (left, top + tl.1) up to (left + tl.0, top) — i.e. angles PI to 1.5PI
    // hmm — simpler: construct perimeter as sequence of edges + arcs explicitly.
    vertices.clear();
    // Begin at top edge after tl corner radius, walk clockwise:
    // top edge, tr arc, right edge, br arc, bottom edge, bl arc, left edge, tl arc.
    vertices.push((left + tl.0, top));
    vertices.push((right - tr.0, top));
    // tr arc: center (right - tr.0, top + tr.1), from angle -PI/2 to 0
    arc(
        right - tr.0,
        top + tr.1,
        tr.0,
        tr.1,
        -PI / 2.0,
        0.0,
        &mut vertices,
    );
    vertices.push((right, bottom - br.1));
    // br arc: center (right - br.0, bottom - br.1), from 0 to PI/2
    arc(
        right - br.0,
        bottom - br.1,
        br.0,
        br.1,
        0.0,
        PI / 2.0,
        &mut vertices,
    );
    vertices.push((left + bl.0, bottom));
    // bl arc: center (left + bl.0, bottom - bl.1), from PI/2 to PI
    arc(
        left + bl.0,
        bottom - bl.1,
        bl.0,
        bl.1,
        PI / 2.0,
        PI,
        &mut vertices,
    );
    vertices.push((left, top + tl.1));
    // tl arc: center (left + tl.0, top + tl.1), from PI to 1.5PI
    arc(
        left + tl.0,
        top + tl.1,
        tl.0,
        tl.1,
        PI,
        1.5 * PI,
        &mut vertices,
    );
    vertices
}

/// Extract exact ellipse parameters for circle()/ellipse() shapes, or None.
fn ellipse_parameters(
    shape: &BasicShape,
    reference_width: f32,
    reference_height: f32,
) -> Option<(f32, f32, f32, f32)> {
    use style::values::generics::basic_shape::GenericShapeRadius;
    match shape {
        BasicShape::Circle(circle) => {
            let (cx, cy) = resolve_position(&circle.position, reference_width, reference_height);
            let radius = match &circle.radius {
                GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_width)).px().max(0.0)
                },
                GenericShapeRadius::FarthestSide => cx
                    .max(reference_width - cx)
                    .max(cy)
                    .max(reference_height - cy),
                GenericShapeRadius::ClosestSide => cx
                    .min(reference_width - cx)
                    .min(cy)
                    .min(reference_height - cy)
                    .max(0.0),
                _ => return None,
            };
            Some((cx, cy, radius, radius))
        },
        BasicShape::Ellipse(ellipse) => {
            let (cx, cy) = resolve_position(&ellipse.position, reference_width, reference_height);
            let rx = match &ellipse.semiaxis_x {
                GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_width)).px().max(0.0)
                },
                GenericShapeRadius::FarthestSide => cx.max(reference_width - cx),
                GenericShapeRadius::ClosestSide => cx.min(reference_width - cx).max(0.0),
                _ => return None,
            };
            let ry = match &ellipse.semiaxis_y {
                GenericShapeRadius::Length(lp) => {
                    lp.0.resolve(Length::new(reference_height)).px().max(0.0)
                },
                GenericShapeRadius::FarthestSide => cy.max(reference_height - cy),
                GenericShapeRadius::ClosestSide => cy.min(reference_height - cy).max(0.0),
                _ => return None,
            };
            Some((cx, cy, rx, ry))
        },
        _ => None,
    }
}

/// Resolve a position against the reference box; `auto` centers.
fn resolve_position(
    position: &GenericPositionOrAuto<style::values::computed::Position>,
    width: f32,
    height: f32,
) -> (f32, f32) {
    use style::values::computed::Position;
    match position {
        GenericPositionOrAuto::Position(position) => (
            position.horizontal.resolve(Length::new(width)).px(),
            position.vertical.resolve(Length::new(height)).px(),
        ),
        GenericPositionOrAuto::Auto => {
            let center = Position::center();
            (
                center.horizontal.resolve(Length::new(width)).px(),
                center.vertical.resolve(Length::new(height)).px(),
            )
        },
    }
}

/// css-shapes radius resolution: lengths resolve against the reference box
/// diagonal-normalized basis; closest/farthest-side consider all four sides
/// for circles and the own-axis sides per dimension for ellipse radii.
fn resolve_shape_radius(
    radius: &style::values::generics::basic_shape::GenericShapeRadius<
        style::values::computed::LengthPercentage,
    >,
    center: f32,
    reference: f32,
    cross_min: f32,
    cross_max: f32,
    per_axis: bool,
) -> Option<f32> {
    use style::values::generics::basic_shape::GenericShapeRadius;
    match radius {
        GenericShapeRadius::Length(lp) => Some(lp.0.resolve(Length::new(reference)).px().max(0.0)),
        GenericShapeRadius::FarthestSide => {
            let own = center.max(reference - center);
            if per_axis {
                Some(own)
            } else {
                Some(own.max(cross_min).max(cross_max))
            }
        },
        GenericShapeRadius::ClosestSide => {
            let own = center.min(reference - center);
            if per_axis {
                Some(own.max(0.0))
            } else {
                Some(own.min(cross_min).min(cross_max).max(0.0))
            }
        },
        _ => None,
    }
}

/// Sample an ellipse perimeter as a dense closed polyline, starting at the
/// rightmost point (3 o'clock) and proceeding clockwise, per css-motion-1's
/// initial-point rule for circle/ellipse paths.
fn sample_ellipse(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    const SEGMENTS: usize = 256;
    (0..SEGMENTS)
        .map(|i| {
            let theta = (i as f32) / (SEGMENTS as f32) * std::f32::consts::TAU;
            (cx + rx * theta.cos(), cy + ry * theta.sin())
        })
        .collect()
}

/// Walk a polyline to `distance` px along it, returning the point and the
/// tangent angle in radians (0 = positive x axis, positive clockwise in
/// screen coordinates, matching CSS rotation direction).
fn point_at_distance(
    vertices: &[(f32, f32)],
    closed: bool,
    distance: f32,
) -> Option<((f32, f32), f32)> {
    let mut segments: Vec<((f32, f32), (f32, f32))> = Vec::new();
    for pair in vertices.windows(2) {
        segments.push((pair[0], pair[1]));
    }
    if closed {
        if let (Some(&last), Some(&first)) = (vertices.last(), vertices.first()) {
            if (last.0 - first.0).abs() > 0.01 || (last.1 - first.1).abs() > 0.01 {
                segments.push((last, first));
            }
        }
    }
    let total: f32 = segments
        .iter()
        .map(|(a, b)| ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt())
        .sum();
    if total <= 0.0 {
        return None;
    }
    // Closed paths wrap; open paths clamp to the endpoint.
    let mut remaining = if closed {
        distance.rem_euclid(total)
    } else {
        distance.clamp(0.0, total)
    };
    for (a, b) in &segments {
        let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt();
        if len <= 0.0 {
            continue;
        }
        if remaining <= len {
            let t = remaining / len;
            let point = (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1));
            let angle = (b.1 - a.1).atan2(b.0 - a.0);
            return Some((point, angle));
        }
        remaining -= len;
    }
    let (a, b) = segments.last()?;
    let angle = (b.1 - a.1).atan2(b.0 - a.0);
    Some((*b, angle))
}

/// Walk a circle/ellipse perimeter by exact arc length using fine numerical
/// integration, returning the point and the exact analytic tangent angle.
/// Starts at the rightmost point (3 o'clock), clockwise.
fn ellipse_point_at_distance(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    distance: f32,
) -> ((f32, f32), f32, f32) {
    const STEPS: usize = 8192;
    let dtheta = std::f32::consts::TAU / STEPS as f32;
    // Arc-length element: sqrt((rx sin t)^2 + (ry cos t)^2) dt.
    let speed = |t: f32| (rx * rx * t.sin() * t.sin() + ry * ry * t.cos() * t.cos()).sqrt();
    let mut total = 0.0f32;
    for i in 0..STEPS {
        let t = (i as f32 + 0.5) * dtheta;
        total += speed(t) * dtheta;
    }
    let target = distance.rem_euclid(total);
    let mut walked = 0.0f32;
    let mut theta = 0.0f32;
    for i in 0..STEPS {
        let t = (i as f32 + 0.5) * dtheta;
        let step = speed(t) * dtheta;
        if walked + step >= target {
            // Linear interpolation within the final step.
            let frac = if step > 0.0 {
                (target - walked) / step
            } else {
                0.0
            };
            theta = (i as f32 + frac) * dtheta;
            break;
        }
        walked += step;
        theta = ((i + 1) as f32) * dtheta;
    }
    let point = (cx + rx * theta.cos(), cy + ry * theta.sin());
    // Exact tangent direction of the clockwise parameterization.
    let tangent = (ry * theta.cos()).atan2(-rx * theta.sin());
    (point, tangent, total)
}

/// The total length of the flattened path, for resolving percentage
/// `offset-distance` values.
fn path_total_length(vertices: &[(f32, f32)], closed: bool) -> f32 {
    let mut total = 0.0f32;
    for pair in vertices.windows(2) {
        total += ((pair[1].0 - pair[0].0).powi(2) + (pair[1].1 - pair[0].1).powi(2)).sqrt();
    }
    if closed {
        if let (Some(&last), Some(&first)) = (vertices.last(), vertices.first()) {
            total += ((first.0 - last.0).powi(2) + (first.1 - last.1).powi(2)).sqrt();
        }
    }
    total
}

/// Compute the motion-path transform for a fragment, or None when the element
/// has no effective `offset-path`. The transform positions the element's
/// anchor point at the offset distance along the path and rotates it per
/// `offset-rotate`; it composes outside the element's own transforms, per
/// css-motion-1.
///
/// Lane-1 scope: `path()` only, `offset-position: normal` (the initial value —
/// the element's normal layout position is the path origin), default/absolute
/// anchor resolution against the border box.
pub(crate) fn motion_transform(
    style: &ComputedValues,
    fragment: &BoxFragment,
    reference_size: (f32, f32),
    element_origin_in_reference: (f32, f32),
    reference_insets: (PhysicalSides<Au>, PhysicalSides<Au>, [(Au, Au); 4]),
) -> Option<LayoutTransform> {
    let box_style = style.get_box();
    // css-motion-1: `<coord-box>` selects which edges of the containing block
    // the reference rectangle follows. The containing block rectangle passed
    // in is the content-box rectangle; padding-box expands it outward by the
    // padding widths and border-box further by the border widths. The SVG box
    // keywords degenerate to the border box for non-SVG elements. Expanding
    // the rectangle moves its origin outward, so the element's origin within
    // the reference frame shifts by the same top/left expansion.
    let coord_box = match &box_style.offset_path {
        GenericOffsetPath::OffsetPath { coord_box, .. } => *coord_box,
        GenericOffsetPath::CoordBox(coord_box) => *coord_box,
        _ => CoordBox::BorderBox,
    };
    let (padding, border, radii) = reference_insets;
    let expand = |sides: &PhysicalSides<Au>| {
        (
            sides.left.to_f32_px(),
            sides.top.to_f32_px(),
            (sides.left + sides.right).to_f32_px(),
            (sides.top + sides.bottom).to_f32_px(),
        )
    };
    let (pad_l, pad_t, pad_w, pad_h) = expand(&padding);
    let (bord_l, bord_t, bord_w, bord_h) = expand(&border);
    let (off_l, off_t, add_w, add_h) = match coord_box {
        CoordBox::ContentBox => (0.0, 0.0, 0.0, 0.0),
        CoordBox::PaddingBox => (pad_l, pad_t, pad_w, pad_h),
        _ => (
            pad_l + bord_l,
            pad_t + bord_t,
            pad_w + bord_w,
            pad_h + bord_h,
        ),
    };
    let reference_size = (reference_size.0 + add_w, reference_size.1 + add_h);
    let element_origin_in_reference = (
        element_origin_in_reference.0 + off_l,
        element_origin_in_reference.1 + off_t,
    );
    let (reference_width, reference_height) = reference_size;
    if let GenericOffsetPath::OffsetPath { path, .. } = &box_style.offset_path {
        if let GenericOffsetPathFunction::Ray(ray) = &**path {
            return ray_transform(
                style,
                fragment,
                ray,
                reference_size,
                element_origin_in_reference,
            );
        }
    }
    // A standalone `<coord-box>` offset-path is the perimeter of the reference
    // rectangle itself: a closed clockwise path starting at the top-left
    // corner. Corner radii of the containing block are not yet plumbed, so the
    // perimeter uses square corners.
    if let GenericOffsetPath::CoordBox(_) = &box_style.offset_path {
        // Corner radii follow the reference box edges: the border radii are
        // defined on the border box, and per css-backgrounds corner shaping
        // the inner boxes shrink each radius by the intervening widths,
        // floored at zero.
        let adjust = |r: (Au, Au), dw: f32, dh: f32| {
            (
                (r.0.to_f32_px() - dw).max(0.0),
                (r.1.to_f32_px() - dh).max(0.0),
            )
        };
        let shrink: (f32, f32) = match coord_box {
            CoordBox::ContentBox => (
                (border.left + border.right).to_f32_px() +
                    (padding.left + padding.right).to_f32_px(),
                (border.top + border.bottom).to_f32_px() +
                    (padding.top + padding.bottom).to_f32_px(),
            ),
            CoordBox::PaddingBox => (
                (border.left + border.right).to_f32_px(),
                (border.top + border.bottom).to_f32_px(),
            ),
            _ => (0.0, 0.0),
        };
        // Radii shrink per side, not per axis pair: use the corner-adjacent
        // side widths. For the common symmetric cases this distinction is
        // immaterial; use per-axis total shrinkage as the approximation.
        let radius = |r: (Au, Au)| adjust(r, shrink.0, shrink.1);
        let pieces = rounded_rect_pieces(
            0.0,
            0.0,
            reference_width,
            reference_height,
            radius(radii[0]),
            radius(radii[1]),
            radius(radii[2]),
            radius(radii[3]),
        );
        let total: f32 = pieces.iter().map(rr_piece_length).sum();
        let distance_len = box_style.offset_distance.resolve(Length::new(total));
        if let Some((mut point, tangent)) =
            rounded_rect_point_at_distance(&pieces, distance_len.px())
        {
            point.0 -= element_origin_in_reference.0;
            point.1 -= element_origin_in_reference.1;
            return Some(compose_motion_transform(style, fragment, point, tangent));
        }
        return None;
    }

    let shape = match &box_style.offset_path {
        GenericOffsetPath::OffsetPath { path, .. } => match &**path {
            GenericOffsetPathFunction::Shape(shape) => shape,
            _ => return None,
        },
        _ => return None,
    };
    let is_basic_shape = !matches!(shape, BasicShape::PathOrShape(_));

    // Circles and ellipses get exact arc-length walking with analytic
    // tangents — polyline discretization error breaks exact reftest rotation.
    if let Some((cx, cy, rx, ry)) = ellipse_parameters(shape, reference_size.0, reference_size.1) {
        let total_probe = ellipse_point_at_distance(cx, cy, rx, ry, 0.0).2;
        let distance_len = box_style.offset_distance.resolve(Length::new(total_probe));
        let (mut point, tangent, total) =
            ellipse_point_at_distance(cx, cy, rx, ry, distance_len.px());
        point.0 -= element_origin_in_reference.0;
        point.1 -= element_origin_in_reference.1;
        let OffsetRotate { auto, angle } = box_style.offset_rotate;
        let rotation = if auto {
            tangent + angle.radians()
        } else {
            angle.radians()
        };
        let border_rect = fragment.border_rect();
        let width = border_rect.size.width.to_f32_px();
        let height = border_rect.size.height.to_f32_px();
        let (anchor_x, anchor_y) = match &box_style.offset_anchor {
            GenericPositionOrAuto::Position(position) => (
                position.horizontal.resolve(Length::new(width)).px(),
                position.vertical.resolve(Length::new(height)).px(),
            ),
            GenericPositionOrAuto::Auto => {
                let origin = &box_style.transform_origin;
                (
                    origin
                        .horizontal
                        .to_used_value(Au::from_f32_px(width))
                        .to_f32_px(),
                    origin
                        .vertical
                        .to_used_value(Au::from_f32_px(height))
                        .to_f32_px(),
                )
            },
        };
        let _ = total;
        let translate_to_point = LayoutTransform::translation(point.0, point.1, 0.0);
        let rotate = LayoutTransform::rotation(0.0, 0.0, 1.0, EuclidAngle::radians(rotation));
        let unanchor = LayoutTransform::translation(-anchor_x, -anchor_y, 0.0);
        return Some(unanchor.then(&rotate).then(&translate_to_point));
    }

    if let Some((pieces, total)) = rect_pieces_for_shape(shape, reference_size) {
        let distance_len = box_style.offset_distance.resolve(Length::new(total));
        if let Some((mut point, tangent)) =
            rounded_rect_point_at_distance(&pieces, distance_len.px())
        {
            point.0 -= element_origin_in_reference.0;
            point.1 -= element_origin_in_reference.1;
            return Some(compose_motion_transform(style, fragment, point, tangent));
        }
        return None;
    }

    let (mut vertices, closed) = flatten_offset_path(shape, reference_size.0, reference_size.1)?;
    if is_basic_shape {
        // Basic-shape coordinates resolve against the reference box (the
        // containing block); express them in the element's local frame.
        for vertex in &mut vertices {
            vertex.0 -= element_origin_in_reference.0;
            vertex.1 -= element_origin_in_reference.1;
        }
    }
    let total = path_total_length(&vertices, closed);

    // offset-distance: <length-percentage>, percentages of the total path length.
    let distance_len = box_style.offset_distance.resolve(Length::new(total));
    // Zero-length paths still position the element at the initial point, with
    // no tangent contribution to rotation.
    let (point, tangent) = if total <= 0.0 {
        (*vertices.first()?, 0.0)
    } else {
        point_at_distance(&vertices, closed, distance_len.px())?
    };

    // offset-rotate: `auto` follows the tangent; a fixed angle is added.
    let OffsetRotate { auto, angle } = box_style.offset_rotate;
    let rotation = if auto {
        tangent + angle.radians()
    } else {
        angle.radians()
    };

    // offset-anchor: the point of the element placed at the path position.
    // `auto` uses the transform origin per css-motion-1.
    let border_rect = fragment.border_rect();
    let width = border_rect.size.width.to_f32_px();
    let height = border_rect.size.height.to_f32_px();
    let (anchor_x, anchor_y) = match &box_style.offset_anchor {
        GenericPositionOrAuto::Position(position) => (
            position.horizontal.resolve(Length::new(width)).px(),
            position.vertical.resolve(Length::new(height)).px(),
        ),
        GenericPositionOrAuto::Auto => {
            let origin = &box_style.transform_origin;
            (
                origin
                    .horizontal
                    .to_used_value(Au::from_f32_px(width))
                    .to_f32_px(),
                origin
                    .vertical
                    .to_used_value(Au::from_f32_px(height))
                    .to_f32_px(),
            )
        },
    };

    // Compose: T(point) · R(rotation) · T(-anchor). The element's own
    // transform chain is applied by the caller inside this one.
    let translate_to_point = LayoutTransform::translation(point.0, point.1, 0.0);
    let rotate = LayoutTransform::rotation(0.0, 0.0, 1.0, EuclidAngle::radians(rotation));
    let unanchor = LayoutTransform::translation(-anchor_x, -anchor_y, 0.0);
    // Points flow v -> (v - anchor) -> rotate -> + point. In euclid's chaining
    // convention the first-applied transform starts the chain.
    Some(unanchor.then(&rotate).then(&translate_to_point))
}

/// Whether the style has a computable motion path — used to force transform
/// reference-frame creation even when the element has no transform of its own.
pub(crate) fn has_motion_path(style: &ComputedValues) -> bool {
    matches!(
        style.get_box().offset_path,
        GenericOffsetPath::OffsetPath { .. } | GenericOffsetPath::CoordBox(_)
    )
}

/// Implement `ray()` motion: a straight path from the ray origin along the
/// bearing angle (0deg = up, clockwise positive per css-motion-1). The ray
/// length for percentage distances comes from the size keyword measured
/// against the reference box.
fn ray_transform(
    style: &ComputedValues,
    fragment: &BoxFragment,
    ray: &style::values::computed::motion::RayFunction,
    reference_size: (f32, f32),
    element_origin_in_reference: (f32, f32),
) -> Option<LayoutTransform> {
    let box_style = style.get_box();
    let (reference_width, reference_height) = reference_size;

    // Ray origin: the `at <position>` part resolved against the reference box,
    // in the element's local frame. Auto defaults to the element's own
    // position (the zero vector in local coordinates).
    // When the ray carries no explicit `at <position>`, its origin is the
    // element's offset-position resolved against the reference box; auto or
    // normal fall back to the element's own position.
    let (start_x, start_y) = match &ray.position {
        GenericPositionOrAuto::Position(position) => (
            position
                .horizontal
                .resolve(Length::new(reference_width))
                .px()
                - element_origin_in_reference.0,
            position
                .vertical
                .resolve(Length::new(reference_height))
                .px()
                - element_origin_in_reference.1,
        ),
        GenericPositionOrAuto::Auto => match &box_style.offset_position {
            style::values::computed::motion::OffsetPosition::Position(position) => (
                position
                    .horizontal
                    .resolve(Length::new(reference_width))
                    .px()
                    - element_origin_in_reference.0,
                position
                    .vertical
                    .resolve(Length::new(reference_height))
                    .px()
                    - element_origin_in_reference.1,
            ),
            // css-motion-1: with offset-position: normal, the ray starts at
            // the center of its reference box; auto uses the element's own
            // position instead.
            style::values::computed::motion::OffsetPosition::Normal => (
                reference_width / 2.0 - element_origin_in_reference.0,
                reference_height / 2.0 - element_origin_in_reference.1,
            ),
            _ => (0.0, 0.0),
        },
    };

    // Direction: bearing clockwise from straight up, in screen coordinates.
    let bearing = ray.angle.radians();
    let dir = (bearing.sin(), -bearing.cos());

    // Ray length for percentage resolution: distance along the bearing to the
    // reference-box boundary (or corner projections for corner sizes).
    let mut length = ray_length(
        ray.size,
        (
            start_x + element_origin_in_reference.0,
            start_y + element_origin_in_reference.1,
        ),
        dir,
        reference_width,
        reference_height,
    );

    // `contain` reduces the path length by half the width or half the height
    // of the element's border box, whichever is larger, floored at zero — so
    // the element stays within the containing block at offset-distance: 100%.
    if ray.contain {
        let border_size = fragment.border_rect().size;
        let reduction = (border_size.width.to_f32_px() / 2.0)
            .max(border_size.height.to_f32_px() / 2.0);
        length = (length - reduction).max(0.0);
    }

    let distance_len = box_style.offset_distance.resolve(Length::new(length));
    let distance = distance_len.px().max(0.0);
    let point = (start_x + dir.0 * distance, start_y + dir.1 * distance);

    // The tangent is uniform along the ray: bearing converted to a standard
    // clockwise-from-x-axis screen rotation.
    let tangent = bearing - std::f32::consts::FRAC_PI_2;
    let OffsetRotate { auto, angle } = box_style.offset_rotate;
    let rotation = if auto {
        tangent + angle.radians()
    } else {
        angle.radians()
    };

    let border_rect = fragment.border_rect();
    let width = border_rect.size.width.to_f32_px();
    let height = border_rect.size.height.to_f32_px();
    let (anchor_x, anchor_y) = match &box_style.offset_anchor {
        GenericPositionOrAuto::Position(position) => (
            position.horizontal.resolve(Length::new(width)).px(),
            position.vertical.resolve(Length::new(height)).px(),
        ),
        GenericPositionOrAuto::Auto => {
            let origin = &box_style.transform_origin;
            (
                origin
                    .horizontal
                    .to_used_value(Au::from_f32_px(width))
                    .to_f32_px(),
                origin
                    .vertical
                    .to_used_value(Au::from_f32_px(height))
                    .to_f32_px(),
            )
        },
    };

    let translate_to_point = LayoutTransform::translation(point.0, point.1, 0.0);
    let rotate = LayoutTransform::rotation(0.0, 0.0, 1.0, EuclidAngle::radians(rotation));
    let unanchor = LayoutTransform::translation(-anchor_x, -anchor_y, 0.0);
    Some(unanchor.then(&rotate).then(&translate_to_point))
}

/// Distance along the bearing direction to the reference-box boundary for the
/// side sizes; corner sizes measure to the projected corner distance.
fn ray_length(size: RaySize, start: (f32, f32), dir: (f32, f32), width: f32, height: f32) -> f32 {
    // Side sizes measure the perpendicular distance from the initial position
    // to the containing block sides, and corner sizes the euclidean distance
    // to the corners — verified numerically against ray-003/005/007's
    // references. `sides` is the exception: the distance along the ray
    // direction to the boundary intersection.
    let side_distances = [
        start.0.abs(),
        (width - start.0).abs(),
        start.1.abs(),
        (height - start.1).abs(),
    ];
    match size {
        RaySize::ClosestSide => side_distances.iter().copied().fold(f32::INFINITY, f32::min),
        RaySize::FarthestSide => side_distances
            .iter()
            .copied()
            .fold(f32::NEG_INFINITY, f32::max),
        RaySize::ClosestCorner | RaySize::FarthestCorner => {
            let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
            let distances = corners
                .iter()
                .map(|c| ((c.0 - start.0).powi(2) + (c.1 - start.1).powi(2)).sqrt());
            match size {
                RaySize::ClosestCorner => distances.fold(f32::INFINITY, f32::min),
                _ => distances.fold(f32::NEG_INFINITY, f32::max),
            }
        },
        RaySize::Sides => {
            // Forward intersection of the ray with the reference-box boundary.
            let mut exits: Vec<f32> = Vec::new();
            if dir.0.abs() > 1e-6 {
                for x_edge in [0.0f32, width] {
                    let t = (x_edge - start.0) / dir.0;
                    let y = start.1 + dir.1 * t;
                    if t > 0.0 && y >= -0.5 && y <= height + 0.5 {
                        exits.push(t);
                    }
                }
            }
            if dir.1.abs() > 1e-6 {
                for y_edge in [0.0f32, height] {
                    let t = (y_edge - start.1) / dir.1;
                    let x = start.0 + dir.0 * t;
                    if t > 0.0 && x >= -0.5 && x <= width + 0.5 {
                        exits.push(t);
                    }
                }
            }
            exits
                .iter()
                .copied()
                .fold(f32::INFINITY, |acc, t| acc.min(t))
                .max(0.0)
                .min(f32::INFINITY)
                .finite_or_zero()
        },
    }
}

trait FiniteOrZero {
    fn finite_or_zero(self) -> f32;
}
impl FiniteOrZero for f32 {
    fn finite_or_zero(self) -> f32 {
        if self.is_finite() { self } else { 0.0 }
    }
}

/// Compose the final motion transform from a path position, tangent angle
/// and the element's anchor box — the shared tail of every path kind.
fn compose_motion_transform(
    style: &ComputedValues,
    fragment: &BoxFragment,
    point: (f32, f32),
    tangent: f32,
) -> LayoutTransform {
    let box_style = style.get_box();
    let OffsetRotate { auto, angle } = box_style.offset_rotate;
    let rotation = if auto {
        tangent + angle.radians()
    } else {
        angle.radians()
    };
    let border_rect = fragment.border_rect();
    let width = border_rect.size.width.to_f32_px();
    let height = border_rect.size.height.to_f32_px();
    let (anchor_x, anchor_y) = match &box_style.offset_anchor {
        GenericPositionOrAuto::Position(position) => (
            position.horizontal.resolve(Length::new(width)).px(),
            position.vertical.resolve(Length::new(height)).px(),
        ),
        GenericPositionOrAuto::Auto => {
            let origin = &box_style.transform_origin;
            (
                origin
                    .horizontal
                    .to_used_value(Au::from_f32_px(width))
                    .to_f32_px(),
                origin
                    .vertical
                    .to_used_value(Au::from_f32_px(height))
                    .to_f32_px(),
            )
        },
    };
    let translate_to_point = LayoutTransform::translation(point.0, point.1, 0.0);
    let rotate = LayoutTransform::rotation(0.0, 0.0, 1.0, EuclidAngle::radians(rotation));
    let unanchor = LayoutTransform::translation(-anchor_x, -anchor_y, 0.0);
    unanchor.then(&rotate).then(&translate_to_point)
}

/// A perimeter piece of a rounded rectangle: a straight edge or a quarter
/// elliptical corner arc. Arcs are parameterized by angle and walked
/// exactly — polyline discretization tangents break exact reftest rotation.
enum RRPiece {
    Line((f32, f32), (f32, f32)),
    Arc {
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        a0: f32,
        a1: f32,
    },
}

fn arc_length_to(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, theta: f32) -> f32 {
    let _ = (cx, cy);
    const STEPS: usize = 512;
    if (theta - a0).abs() < 1e-9 {
        return 0.0;
    }
    let dt = (theta - a0) / STEPS as f32;
    let speed = |t: f32| (rx * rx * t.sin() * t.sin() + ry * ry * t.cos() * t.cos()).sqrt();
    let mut total = 0.0;
    for i in 0..STEPS {
        total += speed(a0 + (i as f32 + 0.5) * dt) * dt;
    }
    total.abs()
}

fn rr_piece_length(piece: &RRPiece) -> f32 {
    match piece {
        RRPiece::Line(a, b) => ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt(),
        RRPiece::Arc {
            cx,
            cy,
            rx,
            ry,
            a0,
            a1,
        } => arc_length_to(*cx, *cy, *rx, *ry, *a0, *a1),
    }
}

/// Evaluate a piece at arc length `dist` into it, returning the point and the
/// exact analytic tangent direction of travel.
fn rr_piece_eval(piece: &RRPiece, dist: f32) -> ((f32, f32), f32) {
    match piece {
        RRPiece::Line(a, b) => {
            let len = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1e-9);
            let t = (dist / len).clamp(0.0, 1.0);
            (
                (a.0 + t * (b.0 - a.0), a.1 + t * (b.1 - a.1)),
                (b.1 - a.1).atan2(b.0 - a.0),
            )
        },
        RRPiece::Arc {
            cx,
            cy,
            rx,
            ry,
            a0,
            a1,
        } => {
            // Corner arcs all sweep forward in angle and are monotonic:
            // invert the arc length by bisection on the angle.
            let total = arc_length_to(*cx, *cy, *rx, *ry, *a0, *a1);
            let target = dist.clamp(0.0, total);
            let (mut lo, mut hi) = (*a0, *a1);
            for _ in 0..48 {
                let mid = (lo + hi) / 2.0;
                if arc_length_to(*cx, *cy, *rx, *ry, *a0, mid) < target {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let theta = (lo + hi) / 2.0;
            let point = (cx + rx * theta.cos(), cy + ry * theta.sin());
            let tangent = (ry * theta.cos()).atan2(-rx * theta.sin());
            (point, tangent)
        },
    }
}

/// Build the clockwise perimeter pieces of a rounded rect starting at the
/// top edge after the top-left corner radius (css-motion-1 initial point).
fn rounded_rect_pieces(
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
    tl: (f32, f32),
    tr: (f32, f32),
    br: (f32, f32),
    bl: (f32, f32),
) -> Vec<RRPiece> {
    use std::f32::consts::PI;
    let mut pieces = Vec::new();
    let corner = |cx: f32, cy: f32, r: (f32, f32), a0: f32, a1: f32, pieces: &mut Vec<RRPiece>| {
        if r.0 > 0.01 && r.1 > 0.01 {
            pieces.push(RRPiece::Arc {
                cx,
                cy,
                rx: r.0,
                ry: r.1,
                a0,
                a1,
            });
        }
    };
    // top edge
    pieces.push(RRPiece::Line((left + tl.0, top), (right - tr.0, top)));
    // tr arc: center (right - tr.0, top + tr.1), angles -PI/2..0
    corner(right - tr.0, top + tr.1, tr, -PI / 2.0, 0.0, &mut pieces);
    // right edge
    pieces.push(RRPiece::Line(
        (right, top + if tr.1 > 0.01 { tr.1 } else { 0.0 }),
        (right, bottom - if br.1 > 0.01 { br.1 } else { 0.0 }),
    ));
    // br arc
    corner(right - br.0, bottom - br.1, br, 0.0, PI / 2.0, &mut pieces);
    // bottom edge
    pieces.push(RRPiece::Line((right - br.0, bottom), (left + bl.0, bottom)));
    // bl arc
    corner(left + bl.0, bottom - bl.1, bl, PI / 2.0, PI, &mut pieces);
    // left edge
    pieces.push(RRPiece::Line((left, bottom - bl.1), (left, top + tl.1)));
    // tl arc
    corner(left + tl.0, top + tl.1, tl, PI, 1.5 * PI, &mut pieces);
    pieces
}

/// Walk the closed rounded-rect perimeter at `distance`, wrapping.
fn rounded_rect_point_at_distance(pieces: &[RRPiece], distance: f32) -> Option<((f32, f32), f32)> {
    let total: f32 = pieces.iter().map(rr_piece_length).sum();
    if total <= 0.0 {
        return None;
    }
    let mut remaining = distance.rem_euclid(total);
    for piece in pieces {
        let len = rr_piece_length(piece);
        if len <= 0.0 {
            continue;
        }
        if remaining <= len {
            return Some(rr_piece_eval(piece, remaining));
        }
        remaining -= len;
    }
    pieces
        .last()
        .map(|piece| rr_piece_eval(piece, rr_piece_length(piece)))
}

/// Resolve rect-like shapes (rect/inset/xywh all canonicalize to Rect) into
/// exact perimeter pieces. Returns the pieces and total perimeter length.
fn rect_pieces_for_shape(
    shape: &BasicShape,
    reference_size: (f32, f32),
) -> Option<(Vec<RRPiece>, f32)> {
    let BasicShape::Rect(rect) = shape else {
        return None;
    };
    let (reference_width, reference_height) = reference_size;
    let width_len = Length::new(reference_width);
    let height_len = Length::new(reference_height);
    let top = rect.rect.0.resolve(height_len).px();
    let right = reference_width - rect.rect.1.resolve(width_len).px();
    let bottom = reference_height - rect.rect.2.resolve(height_len).px();
    let left = rect.rect.3.resolve(width_len).px();
    if right - left <= 0.0 || bottom - top <= 0.0 {
        return None;
    }
    // Corner radii percentages resolve against the reference-box dimensions —
    // verified numerically against rect-002's reference (tangent exact to
    // 0.001deg). Note this differs from the shape-outside border-radius model.
    let corner = |corner: &style::values::computed::BorderCornerRadius| {
        (
            corner.0.width.0.resolve(width_len).px(),
            corner.0.height.0.resolve(height_len).px(),
        )
    };
    let (mut tl, mut tr, mut br, mut bl) = (
        corner(&rect.round.top_left),
        corner(&rect.round.top_right),
        corner(&rect.round.bottom_right),
        corner(&rect.round.bottom_left),
    );
    // Border-radius overlap rule: when adjacent corner radii overflow an
    // edge, all radii scale down uniformly per css-backgrounds.
    let rect_w = (right - left).max(0.001);
    let rect_h = (bottom - top).max(0.001);
    let scale = [
        rect_w / (tl.0 + tr.0).max(0.001),
        rect_h / (tr.1 + br.1).max(0.001),
        rect_w / (br.0 + bl.0).max(0.001),
        rect_h / (bl.1 + tl.1).max(0.001),
    ]
    .iter()
    .copied()
    .fold(1.0f32, |acc, s| acc.min(s.min(1.0)));
    if scale < 1.0 {
        for r in [&mut tl, &mut tr, &mut br, &mut bl] {
            r.0 *= scale;
            r.1 *= scale;
        }
    }
    let pieces = rounded_rect_pieces(left, top, right, bottom, tl, tr, br, bl);
    let total: f32 = pieces.iter().map(rr_piece_length).sum();
    if total <= 0.0 {
        return None;
    }
    Some((pieces, total))
}
