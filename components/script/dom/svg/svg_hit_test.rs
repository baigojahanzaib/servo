/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Shadow-geometry hit testing for inline SVG subtrees.
//!
//! Servo rasterizes an `<svg>` subtree as a single image, so inner shapes
//! have no layout boxes and ordinary hit testing can only ever return the
//! root `<svg>` element. This module re-evaluates hit tests inside the svg
//! viewport: it parses the same serialized XML that is rasterized (element
//! identity threaded through `id` attributes injected at serialization time),
//! evaluates fill/stroke geometry against the tested point, and applies the
//! pointer-events rules from <https://svgwg.org/svg2-draft/interact.html#PointerEventsProperty>
//! using the computed styles of the original DOM elements.

use tiny_skia_path::{Path, PathSegment, PathStroker, Point, Transform};

/// Convert a point in the svg viewport coordinate system into the local
/// coordinate system of a node with the given absolute transform, then test
/// fill and stroke containment. Returns `(in_fill, in_stroke)`.
pub(crate) fn hit_test_path(
    path_data: &Path,
    abs_transform: Transform,
    stroke_width: f32,
    point: Point,
) -> (bool, bool) {
    let Some(inverse) = abs_transform.invert() else {
        return (false, false);
    };
    let mut local = point;
    inverse.map_point(&mut local);
    let flattened = flatten_path(path_data);
    let in_fill = point_in_path(&flattened, (local.x, local.y), true);
    let in_fill_evenodd = point_in_path(&flattened, (local.x, local.y), false);
    let _ = in_fill_evenodd;
    // Stroke hit: within half the stroke width of the outline, approximated
    // by distance-to-segment over the flattened path.
    let half = stroke_width / 2.0 + 0.5;
    let in_stroke = distance_to_path(&flattened, (local.x, local.y)) <= half;
    (in_fill, in_stroke)
}

/// Flatten a path into polylines (move/line/close only), subdividing curves
/// at fixed resolution — adequate for hit testing at pixel scale.
fn flatten_path(path: &Path) -> Vec<Vec<(f32, f32)>> {
    let mut contours: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut current: Vec<(f32, f32)> = Vec::new();
    let mut pos = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);
    const STEPS: usize = 16;
    for segment in path.segments() {
        match segment {
            PathSegment::MoveTo(p) => {
                if !current.is_empty() {
                    contours.push(std::mem::take(&mut current));
                }
                pos = (p.x, p.y);
                start = pos;
                current.push(pos);
            },
            PathSegment::LineTo(p) => {
                pos = (p.x, p.y);
                current.push(pos);
            },
            PathSegment::QuadTo(c, p) => {
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * pos.0 + 2.0 * mt * t * c.x + t * t * p.x;
                    let y = mt * mt * pos.1 + 2.0 * mt * t * c.y + t * t * p.y;
                    current.push((x, y));
                }
                pos = (p.x, p.y);
            },
            PathSegment::CubicTo(c1, c2, p) => {
                for i in 1..=STEPS {
                    let t = i as f32 / STEPS as f32;
                    let mt = 1.0 - t;
                    let x = mt * mt * mt * pos.0 + 3.0 * mt * mt * t * c1.x +
                        3.0 * mt * t * t * c2.x +
                        t * t * t * p.x;
                    let y = mt * mt * mt * pos.1 + 3.0 * mt * mt * t * c1.y +
                        3.0 * mt * t * t * c2.y +
                        t * t * t * p.y;
                    current.push((x, y));
                }
                pos = (p.x, p.y);
            },
            PathSegment::Close => {
                current.push(start);
                pos = start;
            },
        }
    }
    if !current.is_empty() {
        contours.push(current);
    }
    contours
}

/// Ray-casting point-in-polygon over all contours; `winding` selects the
/// nonzero winding rule, otherwise even-odd.
fn point_in_path(contours: &[Vec<(f32, f32)>], point: (f32, f32), winding: bool) -> bool {
    let (px, py) = point;
    let mut winding_number = 0i32;
    let mut crossings = 0u32;
    for contour in contours {
        for edge in contour.windows(2) {
            let (x1, y1) = edge[0];
            let (x2, y2) = edge[1];
            if (y1 <= py) != (y2 <= py) {
                let x_cross = x1 + (py - y1) * (x2 - x1) / (y2 - y1);
                if x_cross > px {
                    crossings += 1;
                    if y2 > y1 {
                        winding_number += 1;
                    } else {
                        winding_number -= 1;
                    }
                }
            }
        }
    }
    if winding {
        winding_number != 0
    } else {
        crossings % 2 == 1
    }
}

/// Minimum distance from the point to any segment of the flattened path.
fn distance_to_path(contours: &[Vec<(f32, f32)>], point: (f32, f32)) -> f32 {
    let (px, py) = point;
    let mut best = f32::INFINITY;
    for contour in contours {
        for edge in contour.windows(2) {
            let (x1, y1) = edge[0];
            let (x2, y2) = edge[1];
            let dx = x2 - x1;
            let dy = y2 - y1;
            let len_sq = dx * dx + dy * dy;
            let t = if len_sq == 0.0 {
                0.0
            } else {
                (((px - x1) * dx + (py - y1) * dy) / len_sq).clamp(0.0, 1.0)
            };
            let cx = x1 + t * dx;
            let cy = y1 + t * dy;
            best = best.min(((px - cx).powi(2) + (py - cy).powi(2)).sqrt());
        }
    }
    best
}

/// Expand a stroke outline using tiny-skia's stroker and test containment —
/// more accurate than the distance approximation for joins/caps, used when
/// the stroke paint uses them. Falls back to the distance test when the
/// stroker fails.
pub(crate) fn stroke_hit_with_stroker(
    path_data: &Path,
    stroke: &tiny_skia_path::Stroke,
    abs_transform: Transform,
    point: Point,
) -> Option<bool> {
    let inverse = abs_transform.invert()?;
    let mut local = point;
    inverse.map_point(&mut local);
    let mut stroker = PathStroker::new();
    let scale = 1.0;
    let stroked = stroker.stroke(path_data, stroke, scale)?;
    let flattened = flatten_path(&stroked);
    Some(point_in_path(&flattened, (local.x, local.y), true))
}
