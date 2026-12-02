/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::LazyCell;

use app_units::Au;
use malloc_size_of_derive::MallocSizeOf;
use servo_base::id::ScrollTreeNodeId;
use style::values::computed::basic_shape::{BasicShape, ClipPath};
use style::values::computed::position::Position;
use style::values::computed::{Length, LengthPercentage};
use style::values::generics::basic_shape::{GenericShapeRadius, ShapeBox, ShapeGeometryBox};
use style::values::generics::position::GenericPositionOrAuto;
use webrender_api::BorderRadius;
use webrender_api::units::{LayoutPoint, LayoutRect, LayoutSideOffsets, LayoutSize};

use super::{BuilderForBoxFragment, compute_margin_box_radius};
use crate::fragment_tree::BoxFragmentWithStyle;
use crate::geom::PhysicalPoint;

/// An identifier for a clip used during StackingContextTree construction. This is a simple index in
/// a [`ClipStore`]s vector of clips.
#[derive(Clone, Copy, Debug, Eq, Hash, MallocSizeOf, PartialEq)]
pub(crate) struct ClipId(pub usize);

impl ClipId {
    /// Equivalent to [`ClipChainId::INVALID`]. This means "no clip."
    pub(crate) const INVALID: ClipId = ClipId(usize::MAX);
}

impl Default for ClipId {
    fn default() -> Self {
        Self::INVALID
    }
}

/// All the information needed to create a clip on a WebRender display list. These are created at
/// two times: during `StackingContextTree` creation and during WebRender display list construction.
/// Only the former are stored in a [`ClipStore`].
#[derive(Clone, MallocSizeOf)]
pub(crate) struct Clip {
    pub id: ClipId,
    pub radii: BorderRadius,
    pub rect: LayoutRect,
    pub parent_scroll_node_id: ScrollTreeNodeId,
    pub parent_clip_id: ClipId,
    /// Polygon clip data (contours of points in layout space, evenodd fill flag) when
    /// this clip is a `clip-path: polygon()` or `path()`. `rect` then holds the
    /// bounding box across all contours.
    #[ignore_malloc_size_of = "webrender layout types do not implement MallocSizeOf"]
    pub polygon: Option<(Vec<Vec<LayoutPoint>>, bool)>,
}

/// A simple vector of [`Clip`] that is built during `StackingContextTree` construction.
/// These are later turned into WebRender clips and clip chains during WebRender display
/// list construction.
#[derive(Clone, Default, MallocSizeOf)]
pub(crate) struct StackingContextTreeClipStore(pub Vec<Clip>);

impl StackingContextTreeClipStore {
    pub(super) fn get(&self, clip_id: ClipId) -> &Clip {
        &self.0[clip_id.0]
    }

    pub(crate) fn add(
        &mut self,
        radii: webrender_api::BorderRadius,
        rect: LayoutRect,
        parent_scroll_node_id: ScrollTreeNodeId,
        parent_clip_id: ClipId,
    ) -> ClipId {
        let id = ClipId(self.0.len());
        self.0.push(Clip {
            id,
            radii,
            rect,
            parent_scroll_node_id,
            parent_clip_id,
            polygon: None,
        });
        id
    }

    pub(crate) fn add_polygon(
        &mut self,
        points: Vec<Vec<LayoutPoint>>,
        evenodd: bool,
        bounding_rect: LayoutRect,
        parent_scroll_node_id: ScrollTreeNodeId,
        parent_clip_id: ClipId,
    ) -> ClipId {
        let id = ClipId(self.0.len());
        self.0.push(Clip {
            id,
            radii: webrender_api::BorderRadius::zero(),
            rect: bounding_rect,
            parent_scroll_node_id,
            parent_clip_id,
            polygon: Some((points, evenodd)),
        });
        id
    }

    pub(super) fn add_for_clip_path(
        &mut self,
        clip_path: &ClipPath,
        parent_scroll_node_id: ScrollTreeNodeId,
        parent_clip_chain_id: ClipId,
        box_fragment: &BoxFragmentWithStyle<'_>,
        containing_block_origin: PhysicalPoint<Au>,
    ) -> Option<ClipId> {
        let geometry_box = match clip_path {
            ClipPath::Shape(_, ShapeGeometryBox::ShapeBox(shape_box)) => *shape_box,
            ClipPath::Shape(_, ShapeGeometryBox::ElementDependent) => ShapeBox::BorderBox,
            ClipPath::Box(ShapeGeometryBox::ShapeBox(shape_box)) => *shape_box,
            ClipPath::Box(ShapeGeometryBox::ElementDependent) => ShapeBox::BorderBox,
            _ => return None,
        };
        let fragment_builder = BuilderForBoxFragment::new(box_fragment, containing_block_origin);
        let layout_rect = match geometry_box {
            ShapeBox::BorderBox => fragment_builder.border_rect,
            ShapeBox::ContentBox => *fragment_builder.content_rect(),
            ShapeBox::PaddingBox => *fragment_builder.padding_rect(),
            ShapeBox::MarginBox => *fragment_builder.margin_rect(),
        };
        if let ClipPath::Shape(shape, _) = clip_path {
            match &**shape {
                BasicShape::Circle(_) | BasicShape::Ellipse(_) | BasicShape::Rect(_) => self
                    .add_for_basic_shape(
                        shape,
                        layout_rect,
                        parent_scroll_node_id,
                        parent_clip_chain_id,
                    ),
                BasicShape::Polygon(polygon) => {
                    // Arbitrary polygon clipping is not yet implemented (it needs
                    // mask-based clips — see docs/audit/inc-97). One special case
                    // IS correct to handle with the rect machinery: a polygon whose
                    // bounding box has zero area can cover nothing, so it clips
                    // everything. This is not exotic — the zero-area polygon is a
                    // widespread visually-hidden accessibility pattern (used by
                    // ebay among others), and treating it as no-op renders hidden
                    // content visible.
                    let width_len = Length::new(layout_rect.width());
                    let height_len = Length::new(layout_rect.height());
                    let mut min_x = f32::INFINITY;
                    let mut min_y = f32::INFINITY;
                    let mut max_x = f32::NEG_INFINITY;
                    let mut max_y = f32::NEG_INFINITY;
                    for coord in polygon.coordinates.iter() {
                        let x = coord.0.resolve(width_len).px();
                        let y = coord.1.resolve(height_len).px();
                        min_x = min_x.min(x);
                        min_y = min_y.min(y);
                        max_x = max_x.max(x);
                        max_y = max_y.max(y);
                    }
                    if max_x - min_x <= 0.0 || max_y - min_y <= 0.0 {
                        Some(self.add(
                            webrender_api::BorderRadius::zero(),
                            LayoutRect::from_origin_and_size(layout_rect.min, LayoutSize::zero()),
                            parent_scroll_node_id,
                            parent_clip_chain_id,
                        ))
                    } else {
                        // General polygon clipping: webrender implements exact
                        // point-in-polygon clip masks natively (inc-103), so we emit
                        // the absolute polygon points and let the display-list
                        // conversion produce an image-mask clip.
                        let origin = layout_rect.min;
                        let points: Vec<LayoutPoint> = polygon
                            .coordinates
                            .iter()
                            .map(|coord| {
                                LayoutPoint::new(
                                    origin.x + coord.0.resolve(width_len).px(),
                                    origin.y + coord.1.resolve(height_len).px(),
                                )
                            })
                            .collect();
                        let bounding_rect = LayoutRect::from_origin_and_size(
                            LayoutPoint::new(origin.x + min_x, origin.y + min_y),
                            LayoutSize::new(max_x - min_x, max_y - min_y),
                        );
                        let evenodd = matches!(
                            polygon.fill,
                            style::values::generics::basic_shape::FillRule::Evenodd
                        );
                        Some(self.add_polygon(
                            vec![points],
                            evenodd,
                            bounding_rect,
                            parent_scroll_node_id,
                            parent_clip_chain_id,
                        ))
                    }
                },
                BasicShape::PathOrShape(path_or_shape) => {
                    // shape() is deferred (same machinery applies once its command
                    // resolution is plumbed); path() flattens to polygon contours.
                    use style::values::generics::basic_shape::GenericPathOrShapeFunction;
                    match path_or_shape {
                        GenericPathOrShapeFunction::Path(path) => {
                            match flatten_svg_path(path, layout_rect.min) {
                                Some((contours, evenodd, bounding_rect)) => Some(self.add_polygon(
                                    contours,
                                    evenodd,
                                    bounding_rect,
                                    parent_scroll_node_id,
                                    parent_clip_chain_id,
                                )),
                                None => None,
                            }
                        },
                        _ => None,
                    }
                },
            }
        } else {
            Some(self.add(
                match geometry_box {
                    ShapeBox::MarginBox => compute_margin_box_radius(
                        fragment_builder.border_radius(),
                        layout_rect.size(),
                        fragment_builder.fragment,
                    ),
                    _ => fragment_builder.border_radius(),
                },
                layout_rect,
                parent_scroll_node_id,
                parent_clip_chain_id,
            ))
        }
    }

    #[servo_tracing::instrument(name = "StackingContextClipStore::add_for_basic_shape", skip_all)]
    fn add_for_basic_shape(
        &mut self,
        shape: &BasicShape,
        layout_box: LayoutRect,
        parent_scroll_node_id: ScrollTreeNodeId,
        parent_clip_chain_id: ClipId,
    ) -> Option<ClipId> {
        match shape {
            BasicShape::Rect(rect) => {
                let box_height = Length::new(layout_box.height());
                let box_width = Length::new(layout_box.width());
                let insets = LayoutSideOffsets::new(
                    rect.rect.0.resolve(box_height).px(),
                    rect.rect.1.resolve(box_width).px(),
                    rect.rect.2.resolve(box_height).px(),
                    rect.rect.3.resolve(box_width).px(),
                );

                // `inner_rect()` will cause an assertion failure if the insets are larger than the
                // rectangle dimension.
                let shape_rect = if insets.left + insets.right >= layout_box.width() ||
                    insets.top + insets.bottom > layout_box.height()
                {
                    LayoutRect::from_origin_and_size(layout_box.min, LayoutSize::zero())
                } else {
                    layout_box.to_rect().inner_rect(insets).to_box2d()
                };

                let corner = |corner: &style::values::computed::BorderCornerRadius| {
                    LayoutSize::new(
                        corner.0.width.0.resolve(box_width).px(),
                        corner.0.height.0.resolve(box_height).px(),
                    )
                };
                let radii = webrender_api::BorderRadius {
                    top_left: corner(&rect.round.top_left),
                    top_right: corner(&rect.round.top_right),
                    bottom_left: corner(&rect.round.bottom_left),
                    bottom_right: corner(&rect.round.bottom_right),
                };
                Some(self.add(
                    radii,
                    shape_rect,
                    parent_scroll_node_id,
                    parent_clip_chain_id,
                ))
            },
            BasicShape::Circle(circle) => {
                let center = match &circle.position {
                    GenericPositionOrAuto::Position(position) => position.clone(),
                    GenericPositionOrAuto::Auto => Position::center(),
                };
                let anchor_x = center.horizontal.resolve(Length::new(layout_box.width()));
                let anchor_y = center.vertical.resolve(Length::new(layout_box.height()));
                let center = layout_box
                    .min
                    .add_size(&LayoutSize::new(anchor_x.px(), anchor_y.px()));

                let radius = compute_shape_radius_for_circle(
                    center,
                    &circle.radius,
                    layout_box.min,
                    layout_box.max,
                );
                let radius = LayoutSize::new(radius, radius);
                let radii = webrender_api::BorderRadius {
                    top_left: radius,
                    top_right: radius,
                    bottom_left: radius,
                    bottom_right: radius,
                };
                let start = center.add_size(&-radius);
                let rect = LayoutRect::from_origin_and_size(start, radius * 2.);
                Some(self.add(radii, rect, parent_scroll_node_id, parent_clip_chain_id))
            },
            BasicShape::Ellipse(ellipse) => {
                let center = match &ellipse.position {
                    GenericPositionOrAuto::Position(position) => position.clone(),
                    GenericPositionOrAuto::Auto => Position::center(),
                };
                let anchor_x = center.horizontal.resolve(Length::new(layout_box.width()));
                let anchor_y = center.vertical.resolve(Length::new(layout_box.height()));
                let center = layout_box
                    .min
                    .add_size(&LayoutSize::new(anchor_x.px(), anchor_y.px()));

                let radius = compute_shape_radius_for_ellipse(
                    center,
                    (&ellipse.semiaxis_x, &ellipse.semiaxis_y),
                    layout_box.min,
                    layout_box.max,
                );

                let radii = webrender_api::BorderRadius {
                    top_left: radius,
                    top_right: radius,
                    bottom_left: radius,
                    bottom_right: radius,
                };
                let start = center.add_size(&-radius);
                let rect = LayoutRect::from_origin_and_size(start, radius * 2.);
                Some(self.add(radii, rect, parent_scroll_node_id, parent_clip_chain_id))
            },
            _ => None,
        }
    }
}

fn compute_shape_radius_for_circle(
    center: LayoutPoint,
    radius: &GenericShapeRadius<LengthPercentage>,
    min_edge: LayoutPoint,
    max_edge: LayoutPoint,
) -> f32 {
    let distance_from_min_edge = (min_edge - center).abs();
    let distance_from_max_edge = (max_edge - center).abs();
    match radius {
        GenericShapeRadius::FarthestSide => {
            let x = distance_from_min_edge.x.max(distance_from_max_edge.x);
            let y = distance_from_min_edge.y.max(distance_from_max_edge.y);
            x.max(y)
        },
        GenericShapeRadius::ClosestSide => {
            let x = distance_from_min_edge.x.min(distance_from_max_edge.x);
            let y = distance_from_min_edge.y.min(distance_from_max_edge.y);
            x.min(y)
        },
        GenericShapeRadius::FarthestCorner => {
            let x = distance_from_min_edge.x.max(distance_from_max_edge.x);
            let y = distance_from_min_edge.y.max(distance_from_max_edge.y);
            x.hypot(y)
        },
        GenericShapeRadius::ClosestCorner => {
            let x = distance_from_min_edge.x.min(distance_from_max_edge.x);
            let y = distance_from_min_edge.y.min(distance_from_max_edge.y);
            x.hypot(y)
        },
        GenericShapeRadius::Length(length) => {
            // https://www.w3.org/TR/css-shapes/#direction-agnostic-size
            let size = max_edge - min_edge;
            let basis = size.x.hypot(size.y) / std::f32::consts::SQRT_2;
            length.0.resolve(Length::new(basis)).px()
        },
    }
}

fn compute_shape_radius_for_ellipse(
    center: LayoutPoint,
    radius: (
        &GenericShapeRadius<LengthPercentage>,
        &GenericShapeRadius<LengthPercentage>,
    ),
    min_edge: LayoutPoint,
    max_edge: LayoutPoint,
) -> LayoutSize {
    let distance_from_min_edge = (min_edge - center).abs();
    let distance_from_max_edge = (max_edge - center).abs();

    // FIXME: The logic for FarthestCorner and ClosestCorner matches other browsers,
    // but it incorrectly assumes that the ellipse's aspect ratio should be 1:1.
    // It's also not clear what to do when only one axis is set to a corner value,
    // see <https://github.com/w3c/csswg-drafts/issues/14010>.
    let farthest_corner = LazyCell::new(|| {
        let x = distance_from_min_edge.x.max(distance_from_max_edge.x);
        let y = distance_from_min_edge.y.max(distance_from_max_edge.y);
        x.hypot(y)
    });
    let closest_corner = LazyCell::new(|| {
        let x = distance_from_min_edge.x.min(distance_from_max_edge.x);
        let y = distance_from_min_edge.y.min(distance_from_max_edge.y);
        x.hypot(y)
    });

    let radius_x = match radius.0 {
        GenericShapeRadius::FarthestSide => distance_from_min_edge.x.max(distance_from_max_edge.x),
        GenericShapeRadius::ClosestSide => distance_from_min_edge.x.min(distance_from_max_edge.x),
        GenericShapeRadius::FarthestCorner => *farthest_corner,
        GenericShapeRadius::ClosestCorner => *closest_corner,
        GenericShapeRadius::Length(length) => {
            length.0.resolve(Length::new(max_edge.x - min_edge.x)).px()
        },
    };
    let radius_y = match radius.1 {
        GenericShapeRadius::FarthestSide => distance_from_min_edge.y.max(distance_from_max_edge.y),
        GenericShapeRadius::ClosestSide => distance_from_min_edge.y.min(distance_from_max_edge.y),
        GenericShapeRadius::FarthestCorner => *farthest_corner,
        GenericShapeRadius::ClosestCorner => *closest_corner,
        GenericShapeRadius::Length(length) => {
            length.0.resolve(Length::new(max_edge.y - min_edge.y)).px()
        },
    };
    LayoutSize::new(radius_x, radius_y)
}

/// Flatten a `clip-path: path()` into polygon contours in layout space (origin-offset).
/// Returns (contours, evenodd, bounding_rect) or None when the path is empty or
/// degenerate. Curve segments are flattened by uniform subdivision — adequate for
/// clip masks. Arc segments currently fall back to a straight line to their endpoint
/// (documented deviation; arcs in clip paths are rare — tool-exported paths use cubics).
fn flatten_svg_path(
    path: &style::values::generics::basic_shape::Path,
    origin: LayoutPoint,
) -> Option<(Vec<Vec<LayoutPoint>>, bool, LayoutRect)> {
    use style::values::generics::basic_shape::{
        CommandEndPoint, ControlPoint, FillRule, GenericShapeCommand,
    };

    let evenodd = matches!(path.fill, FillRule::Evenodd);
    let normalized = path.path.normalize(true);

    fn end_xy(point: &CommandEndPoint<
        style::values::specified::svg_path::SVGPathPosition,
        style::values::CSSFloat,
    >) -> Option<(f32, f32)> {
        match point {
            CommandEndPoint::ToPosition(pos) => {
                Some((pos.horizontal, pos.vertical))
            },
            _ => None,
        }
    }

    let mut contours: Vec<Vec<LayoutPoint>> = Vec::new();
    let mut current: Vec<LayoutPoint> = Vec::new();
    let mut pos = (0.0f32, 0.0f32);

    let push_point = |current: &mut Vec<LayoutPoint>, x: f32, y: f32| {
        current.push(LayoutPoint::new(origin.x + x, origin.y + y));
    };

    for command in normalized.commands() {
        match command {
            GenericShapeCommand::Move { point } => {
                if let Some((x, y)) = end_xy(point) {
                    if current.len() > 1 {
                        contours.push(std::mem::take(&mut current));
                    }
                    pos = (x, y);
                    push_point(&mut current, x, y);
                }
            },
            GenericShapeCommand::Line { point } => {
                if let Some((x, y)) = end_xy(point) {
                    pos = (x, y);
                    push_point(&mut current, x, y);
                }
            },
            GenericShapeCommand::CubicCurve {
                point,
                control1,
                control2,
            } => {
                if let (
                    Some((ex, ey)),
                    ControlPoint::Absolute(c1),
                    ControlPoint::Absolute(c2),
                ) = (end_xy(point), control1, control2)
                {
                    let (x0, y0) = pos;
                    let (c1x, c1y) = (c1.horizontal, c1.vertical);
                    let (c2x, c2y) = (c2.horizontal, c2.vertical);
                    const SEGMENTS: usize = 24;
                    for i in 1..=SEGMENTS {
                        let t = i as f32 / SEGMENTS as f32;
                        let mt = 1.0 - t;
                        let x = mt * mt * mt * x0 +
                            3.0 * mt * mt * t * c1x +
                            3.0 * mt * t * t * c2x +
                            t * t * t * ex;
                        let y = mt * mt * mt * y0 +
                            3.0 * mt * mt * t * c1y +
                            3.0 * mt * t * t * c2y +
                            t * t * t * ey;
                        push_point(&mut current, x, y);
                    }
                    pos = (ex, ey);
                }
            },
            GenericShapeCommand::QuadCurve { point, control1 } => {
                if let (Some((ex, ey)), ControlPoint::Absolute(c1)) = (end_xy(point), control1) {
                    let (x0, y0) = pos;
                    let (c1x, c1y) = (c1.horizontal, c1.vertical);
                    const SEGMENTS: usize = 16;
                    for i in 1..=SEGMENTS {
                        let t = i as f32 / SEGMENTS as f32;
                        let mt = 1.0 - t;
                        let x = mt * mt * x0 + 2.0 * mt * t * c1x + t * t * ex;
                        let y = mt * mt * y0 + 2.0 * mt * t * c1y + t * t * ey;
                        push_point(&mut current, x, y);
                    }
                    pos = (ex, ey);
                }
            },
            GenericShapeCommand::Arc {
                point,
                radii,
                arc_sweep,
                arc_size,
                rotate,
            } => {
                if let Some((ex, ey)) = end_xy(point) {
                    // SVG endpoint-to-center conversion (spec F.6.5), then flatten
                    // the elliptical sweep by uniform angular subdivision.
                    use style::values::generics::basic_shape::{ArcSize, ArcSweep};
                    let (x0, y0) = pos;
                    let mut rx = radii.rx.abs();
                    let mut ry = match radii.ry {
                        style::values::generics::Optional::Some(v) => v.abs(),
                        style::values::generics::Optional::None => rx,
                    };
                    let phi = rotate.to_radians();
                    let (cos_phi, sin_phi) = (phi.cos(), phi.sin());
                    let dx = (x0 - ex) / 2.0;
                    let dy = (y0 - ey) / 2.0;
                    let x1p = cos_phi * dx + sin_phi * dy;
                    let y1p = -sin_phi * dx + cos_phi * dy;
                    // Radius correction when too small.
                    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
                    if lambda > 1.0 {
                        let scale = lambda.sqrt();
                        rx *= scale;
                        ry *= scale;
                    }
                    let num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p;
                    let den = rx * rx * y1p * y1p + ry * ry * x1p * x1p;
                    let num = num.max(0.0);
                    let mut coef = if den > 0.0 { (num / den).sqrt() } else { 0.0 };
                    let large = matches!(arc_size, ArcSize::Large);
                    let sweep_cw = matches!(arc_sweep, ArcSweep::Cw);
                    if large == sweep_cw {
                        coef = -coef;
                    }
                    let cxp = coef * rx * y1p / ry;
                    let cyp = -coef * ry * x1p / rx;
                    let cx = cos_phi * cxp - sin_phi * cyp + (x0 + ex) / 2.0;
                    let cy = sin_phi * cxp + cos_phi * cyp + (y0 + ey) / 2.0;
                    // Start angle and sweep.
                    let ux = (x1p - cxp) / rx;
                    let uy = (y1p - cyp) / ry;
                    let vx = (-x1p - cxp) / rx;
                    let vy = (-y1p - cyp) / ry;
                    let start_angle = uy.atan2(ux);
                    let dot = ux * vx + uy * vy;
                    let len = ((ux * ux + uy * uy) * (vx * vx + vy * vy)).sqrt();
                    let mut sweep = if len > 0.0 {
                        let c = (dot / len).clamp(-1.0, 1.0);
                        let sign = if ux * vy - uy * vx < 0.0 { -1.0 } else { 1.0 };
                        sign * c.acos()
                    } else {
                        0.0
                    };
                    if !sweep_cw && sweep > 0.0 {
                        sweep -= std::f32::consts::TAU;
                    } else if sweep_cw && sweep < 0.0 {
                        sweep += std::f32::consts::TAU;
                    }
                    let segments = ((sweep.abs() / (std::f32::consts::PI / 12.0)).ceil() as usize).max(2);
                    for i in 1..=segments {
                        let t = start_angle + sweep * (i as f32 / segments as f32);
                        let x = cx + rx * t.cos() * cos_phi - ry * t.sin() * sin_phi;
                        let y = cy + rx * t.cos() * sin_phi + ry * t.sin() * cos_phi;
                        push_point(&mut current, x, y);
                    }
                    pos = (ex, ey);
                }
            },
            GenericShapeCommand::Close => {
                // The rasterizer closes contours via wraparound; nothing to emit.
                if current.len() > 1 {
                    contours.push(std::mem::take(&mut current));
                }
            },
            _ => {},
        }
    }
    if current.len() > 1 {
        contours.push(current);
    }
    if contours.is_empty() {
        return None;
    }

    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for contour in &contours {
        for point in contour {
            min_x = min_x.min(point.x);
            min_y = min_y.min(point.y);
            max_x = max_x.max(point.x);
            max_y = max_y.max(point.y);
        }
    }
    if max_x - min_x <= 0.0 || max_y - min_y <= 0.0 {
        return None;
    }
    let bounding_rect = LayoutRect::from_origin_and_size(
        LayoutPoint::new(min_x, min_y),
        LayoutSize::new(max_x - min_x, max_y - min_y),
    );
    Some((contours, evenodd, bounding_rect))
}
