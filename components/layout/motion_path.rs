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
use style::values::generics::motion::{GenericOffsetPath, GenericOffsetPathFunction};
use style::values::generics::position::GenericPositionOrAuto;
use style::values::computed::Length;
use webrender_api::units::LayoutTransform;

use crate::flow::shape_outside::flatten_shape_commands;
use crate::fragment_tree::BoxFragment;

/// Flatten the `path()` of a computed `offset-path` into a physical-space
/// polyline (px, relative to the element's normal position), returning the
/// vertices plus whether the path closes back to its start.
fn flatten_offset_path(shape: &BasicShape) -> Option<(Vec<(f32, f32)>, bool)> {
    let BasicShape::PathOrShape(path_or_shape) = shape else {
        return None;
    };
    let GenericPathOrShapeFunction::Path(path) = path_or_shape else {
        // shape() uses <length-percentage> coordinates resolved against the
        // reference box; deferred with the coord-box lane.
        return None;
    };
    let normalized = path.path.normalize(false);
    let closed = normalized
        .commands()
        .iter()
        .any(|command| matches!(command, style::values::generics::basic_shape::GenericShapeCommand::Close));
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
) -> Option<LayoutTransform> {
    let box_style = style.get_box();
    let shape = match &box_style.offset_path {
        GenericOffsetPath::OffsetPath { path, .. } => match &**path {
            GenericOffsetPathFunction::Shape(shape) => shape,
            _ => return None,
        },
        _ => return None,
    };
    let (vertices, closed) = flatten_offset_path(shape)?;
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
    Some(translate_to_point.then(&rotate).then(&unanchor))
}

/// Whether the style has a computable motion path — used to force transform
/// reference-frame creation even when the element has no transform of its own.
pub(crate) fn has_motion_path(style: &ComputedValues) -> bool {
    matches!(
        style.get_box().offset_path,
        GenericOffsetPath::OffsetPath { .. }
    )
}
