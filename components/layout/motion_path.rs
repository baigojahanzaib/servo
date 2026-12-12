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
use style::values::computed::basic_shape::BasicShape;
use style::values::computed::motion::OffsetRotate;
use style::values::generics::basic_shape::GenericPathOrShapeFunction;
use style::values::generics::motion::{
    GenericOffsetPath, GenericOffsetPathFunction, RaySize,
};
use style::values::generics::position::GenericPositionOrAuto;
use style::values::computed::Length;
use webrender_api::units::LayoutTransform;

use crate::flow::shape_outside::flatten_shape_commands;
use crate::fragment_tree::BoxFragment;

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
            let GenericPathOrShapeFunction::Path(path) = path_or_shape else {
                return None;
            };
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
            Some((flatten_rounded_rect(left, top, right, bottom, tl, tr, br, bl), true))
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
    let mut arc = |cx: f32, cy: f32, rx: f32, ry: f32, start: f32, end: f32, vertices: &mut Vec<(f32,f32)>| {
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
    arc(right - tr.0, top + tr.1, tr.0, tr.1, -PI / 2.0, 0.0, &mut vertices);
    vertices.push((right, bottom - br.1));
    // br arc: center (right - br.0, bottom - br.1), from 0 to PI/2
    arc(right - br.0, bottom - br.1, br.0, br.1, 0.0, PI / 2.0, &mut vertices);
    vertices.push((left + bl.0, bottom));
    // bl arc: center (left + bl.0, bottom - bl.1), from PI/2 to PI
    arc(left + bl.0, bottom - bl.1, bl.0, bl.1, PI / 2.0, PI, &mut vertices);
    vertices.push((left, top + tl.1));
    // tl arc: center (left + tl.0, top + tl.1), from PI to 1.5PI
    arc(left + tl.0, top + tl.1, tl.0, tl.1, PI, 1.5 * PI, &mut vertices);
    vertices
}


/// Extract exact ellipse parameters for circle()/ellipse() shapes, or None.
fn ellipse_parameters(shape: &BasicShape, reference_width: f32, reference_height: f32) -> Option<(f32, f32, f32, f32)> {
    use style::values::generics::basic_shape::GenericShapeRadius;
    match shape {
        BasicShape::Circle(circle) => {
            let (cx, cy) = resolve_position(&circle.position, reference_width, reference_height);
            let radius = match &circle.radius {
                GenericShapeRadius::Length(lp) => lp.0.resolve(Length::new(reference_width)).px().max(0.0),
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
                GenericShapeRadius::Length(lp) => lp.0.resolve(Length::new(reference_width)).px().max(0.0),
                GenericShapeRadius::FarthestSide => cx.max(reference_width - cx),
                GenericShapeRadius::ClosestSide => cx.min(reference_width - cx).max(0.0),
                _ => return None,
            };
            let ry = match &ellipse.semiaxis_y {
                GenericShapeRadius::Length(lp) => lp.0.resolve(Length::new(reference_height)).px().max(0.0),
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
        GenericShapeRadius::Length(lp) => {
            Some(lp.0.resolve(Length::new(reference)).px().max(0.0))
        },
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
            let frac = if step > 0.0 { (target - walked) / step } else { 0.0 };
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
) -> Option<LayoutTransform> {
    let box_style = style.get_box();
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
                    origin.horizontal.to_used_value(Au::from_f32_px(width)).to_f32_px(),
                    origin.vertical.to_used_value(Au::from_f32_px(height)).to_f32_px(),
                )
            },
        };
        let _ = total;
        let translate_to_point = LayoutTransform::translation(point.0, point.1, 0.0);
        let rotate = LayoutTransform::rotation(0.0, 0.0, 1.0, EuclidAngle::radians(rotation));
        let unanchor = LayoutTransform::translation(-anchor_x, -anchor_y, 0.0);
        return Some(unanchor.then(&rotate).then(&translate_to_point));
    }

    let (mut vertices, closed) =
        flatten_offset_path(shape, reference_size.0, reference_size.1)?;
    if is_basic_shape {
        // Basic-shape coordinates resolve against the reference box (the
        // containing block); express them in the element's local frame.
        for vertex in &mut vertices {
            vertex.0 -= element_origin_in_reference.0;
            vertex.1 -= element_origin_in_reference.1;
        }
    }
    let total = path_total_length(&vertices, closed);
    if total <= 0.0 {
        return None;
    }

    // offset-distance: <length-percentage>, percentages of the total path length.
    let distance_len = box_style.offset_distance.resolve(Length::new(total));
    let (point, tangent) = point_at_distance(&vertices, closed, distance_len.px())?;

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
                origin.horizontal.to_used_value(Au::from_f32_px(width)).to_f32_px(),
                origin.vertical.to_used_value(Au::from_f32_px(height)).to_f32_px(),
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
        GenericOffsetPath::OffsetPath { .. }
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
            position.horizontal.resolve(Length::new(reference_width)).px() -
                element_origin_in_reference.0,
            position.vertical.resolve(Length::new(reference_height)).px() -
                element_origin_in_reference.1,
        ),
        GenericPositionOrAuto::Auto => match &box_style.offset_position {
            style::values::computed::motion::OffsetPosition::Position(position) => (
                position.horizontal.resolve(Length::new(reference_width)).px() -
                    element_origin_in_reference.0,
                position.vertical.resolve(Length::new(reference_height)).px() -
                    element_origin_in_reference.1,
            ),
            _ => (0.0, 0.0),
        },
    };

    // Direction: bearing clockwise from straight up, in screen coordinates.
    let bearing = ray.angle.radians();
    let dir = (bearing.sin(), -bearing.cos());

    // Ray length for percentage resolution: distance along the bearing to the
    // reference-box boundary (or corner projections for corner sizes).
    let length = ray_length(
        ray.size,
        (start_x + element_origin_in_reference.0, start_y + element_origin_in_reference.1),
        dir,
        reference_width,
        reference_height,
    );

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
                origin.horizontal.to_used_value(Au::from_f32_px(width)).to_f32_px(),
                origin.vertical.to_used_value(Au::from_f32_px(height)).to_f32_px(),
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
fn ray_length(
    size: RaySize,
    start: (f32, f32),
    dir: (f32, f32),
    width: f32,
    height: f32,
) -> f32 {
    // Parametric intersection of the ray with the four reference-box sides.
    let mut side_distances: Vec<f32> = Vec::new();
    if dir.0.abs() > 1e-6 {
        for x_edge in [0.0f32, width] {
            let t = (x_edge - start.0) / dir.0;
            let y = start.1 + dir.1 * t;
            if t > 0.0 && y >= -0.5 && y <= height + 0.5 {
                side_distances.push(t);
            }
        }
    }
    if dir.1.abs() > 1e-6 {
        for y_edge in [0.0f32, height] {
            let t = (y_edge - start.1) / dir.1;
            let x = start.0 + dir.0 * t;
            if t > 0.0 && x >= -0.5 && x <= width + 0.5 {
                side_distances.push(t);
            }
        }
    }
    side_distances.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    match size {
        RaySize::ClosestSide => side_distances.first().copied().unwrap_or(0.0),
        RaySize::FarthestSide | RaySize::Sides => {
            side_distances.last().copied().unwrap_or(0.0)
        },
        // Corner sizes measure along the ray to the point closest to the
        // nearest/farthest corner (the corner's projection onto the ray).
        RaySize::ClosestCorner | RaySize::FarthestCorner => {
            let corners = [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)];
            let mut projections: Vec<f32> = corners
                .iter()
                .map(|c| {
                    let rel = (c.0 - start.0, c.1 - start.1);
                    rel.0 * dir.0 + rel.1 * dir.1
                })
                .collect();
            projections.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            match size {
                RaySize::ClosestCorner => {
                    projections.iter().copied().find(|p| *p > 0.0).unwrap_or(0.0)
                },
                _ => projections.last().copied().unwrap_or(0.0),
            }
        },
    }
}
