/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;
use std::fmt::Debug;
use std::sync::LazyLock;

use accesskit::{Action, Affine, AriaCurrent, AutoComplete, HasPopup, Invalid, Live, NodeId, Orientation, Role, SortDirection, TextPosition, TextSelection, Toggled};
use app_units::Au;
use bitflags::bitflags;
use euclid::Rect;
use fonts::FontMetricsType;
use icu_segmenter::{GraphemeClusterSegmenter, WordSegmenter};
use layout_api::{
    ARIA_ROLE_TO_ACCESSKIT_ROLE, AccessibilityDamage, AccessibilityDocumentSelection,
    AccessibilityDocumentSelectionEndpoint, BoxAreaType, Layout, LayoutElement, LayoutNode,
    LayoutNodeType, NodeRenderingType, SUPPORTED_ARIA_ROLES,
};
use log::trace;
use num_traits::ToPrimitive;
use paint_api::display_list::{ReferenceFrameNodeInfo, ScrollTree, SpatialTreeNodeInfo};
use rustc_hash::{FxHashMap, FxHashSet};
use script::layout_dom::{ServoLayoutElement, ServoLayoutNode};
use servo_arc::Arc as ServoArc;
use servo_base::id::ScrollTreeNodeId;
use servo_base::print_tree::PrintTree;
use servo_base::text::{AssumeUnder4GB, RangeAny, Utf32CodeUnits};
use servo_config::pref;
use servo_geometry::FastLayoutTransform;
use style::Zero;
use style::counter_style::CounterStyle;
use style::computed_values::overflow_x::T as ComputedOverflow;
use style::computed_values::position::T as ComputedPosition;
use style::dom::{NodeInfo, OpaqueNode};
use style::properties::ComputedValues;
use style::selector_parser::PseudoElement;
use style::values::computed::{BaselineShift, Content, ContentItem, Image, TextDecorationLine};
use style::values::generics::font::LineHeight;

use style::values::computed::font::SingleFontFamily;
use style::values::generics::box_::BaselineShiftKeyword;
use style::values::specified::TextAlignLast;
use style::values::specified::text::{TextAlignKeyword, TextDecorationStyle};
use style_traits::{CSSPixel, ToCss};
use stylo_atoms::atom;
use web_atoms::{LocalName, local_name, ns};
use webrender_api::ReferenceFrameKind;
use webrender_api::units::LayoutVector2D;

use super::accessibility_tree::{AccessibilityTree, AccessibilityUpdate, TreeChange};
use crate::ArcRefCell;
use crate::accessibility::AccessibilityContext;
use crate::cell::WeakRefCell;
use crate::dom::NodeExt;
use crate::fragment_tree::{Fragment, FragmentFlags, Tag};
use crate::style_ext::ComputedValuesExt;
use crate::query::{
    BoxAreaInclusion, process_box_area_request,
    process_generated_text_character_geometry_request,
    process_generated_text_sequence_character_geometry_request,
    process_text_character_geometry_request,
};

/// Convert a rectangle as layout reports it into the one [`accesskit`] wants.
fn au_rect_to_accesskit_rect(rect: Rect<Au, CSSPixel>) -> accesskit::Rect {
    accesskit::Rect::new(
        rect.min_x().to_f64_px(),
        rect.min_y().to_f64_px(),
        rect.max_x().to_f64_px(),
        rect.max_y().to_f64_px(),
    )
}

/// Compute the logical insertion-point rectangle for an empty editable host.
///
/// Empty hosts have no DOM text node from which layout can derive text fragment geometry,
/// so the synthetic empty editable text run uses the host content-box start edge and the
/// host's font line height. This matches AccessKit's empty-text-run geometry contract:
/// the run bounds are already the zero-width caret rectangle, while its character metrics
/// are explicitly empty.
fn empty_editable_insertion_bounds(
    dom_node: &ServoLayoutNode<'_>,
    context: &AccessibilityContext,
) -> Option<accesskit::Rect> {
    let dom_element = dom_node.as_element()?;
    let data = dom_element.element_data();
    let style = data.styles.primary();
    let font = style.get_font();
    let font_context = context.layout_thread.font_context();
    let font_group = font_context.font_group_with_size(
        ServoArc::new(font.clone()),
        font.font_size.computed_size().into(),
    );
    let font_metrics = font_group
        .first(font_context)
        .map(|font| font.metrics(FontMetricsType::Horizontal).clone())
        .unwrap_or_default();
    let mut line_height = match font.line_height {
        LineHeight::Normal => font_metrics.line_height,
        LineHeight::Number(number) => (font.font_size.computed_size() * number.0).into(),
        LineHeight::Length(length) => length.0.into(),
    };
    if line_height <= Au::zero() {
        line_height = font.font_size.computed_size().into();
    }

    let content_rect = process_box_area_request(
        context.layout_thread,
        context.stacking_context_tree,
        *dom_node,
        BoxAreaType::Content,
        BoxAreaInclusion::Inlines,
    )?;
    let min_x = content_rect.min_x().to_f64_px();
    let max_x = content_rect.max_x().to_f64_px();
    let min_y = content_rect.min_y().to_f64_px();
    let max_y = content_rect.max_y().to_f64_px();
    let line_height = line_height.to_f64_px();

    let mut text_align_keyword = style.get_text_align();
    text_align_keyword = match style.get_text_align_last() {
        TextAlignLast::Auto if text_align_keyword == &TextAlignKeyword::Justify => {
            &TextAlignKeyword::Start
        },
        TextAlignLast::Auto => text_align_keyword,
        TextAlignLast::Start => &TextAlignKeyword::Start,
        TextAlignLast::End => &TextAlignKeyword::End,
        TextAlignLast::Left => &TextAlignKeyword::Left,
        TextAlignLast::Right => &TextAlignKeyword::Right,
        TextAlignLast::Center => &TextAlignKeyword::Center,
        TextAlignLast::Justify => &TextAlignKeyword::Justify,
    };
    enum EmptyLineAlign {
        Start,
        Center,
        End,
    }
    let align = match text_align_keyword {
        TextAlignKeyword::Start | TextAlignKeyword::Justify => EmptyLineAlign::Start,
        TextAlignKeyword::Center | TextAlignKeyword::MozCenter => EmptyLineAlign::Center,
        TextAlignKeyword::End => EmptyLineAlign::End,
        TextAlignKeyword::Left | TextAlignKeyword::MozLeft => {
            if style.writing_mode.line_left_is_inline_start() {
                EmptyLineAlign::Start
            } else {
                EmptyLineAlign::End
            }
        },
        TextAlignKeyword::Right | TextAlignKeyword::MozRight => {
            if style.writing_mode.line_left_is_inline_start() {
                EmptyLineAlign::End
            } else {
                EmptyLineAlign::Start
            }
        },
    };

    let inline_size = if style.writing_mode.is_vertical() {
        content_rect.size.height
    } else {
        content_rect.size.width
    };
    let text_indent = style
        .get_inherited_text()
        .text_indent
        .length
        .to_used_value(inline_size);
    let inline_offset = match align {
        EmptyLineAlign::Start => text_indent,
        EmptyLineAlign::End => inline_size.max(text_indent),
        EmptyLineAlign::Center => (inline_size + text_indent)
            .scale_by(0.5)
            .max(text_indent),
    }
    .to_f64_px();

    if style.writing_mode.is_vertical() {
        let y = if style.writing_mode.is_inline_tb() {
            min_y + inline_offset
        } else {
            max_y - inline_offset
        };
        let (x0, x1) = if style.writing_mode.is_vertical_lr() {
            (min_x, min_x + line_height)
        } else {
            (max_x - line_height, max_x)
        };
        Some(accesskit::Rect::new(x0, y, x1, y))
    } else {
        let x = if style.writing_mode.is_bidi_ltr() {
            min_x + inline_offset
        } else {
            max_x - inline_offset
        };
        Some(accesskit::Rect::new(x, min_y, x, min_y + line_height))
    }
}

fn accesskit_simple_color(value: &str) -> Option<accesskit::Color> {
    let hex = value.strip_prefix('#')?;
    if hex.len() != 6 {
        return None;
    }
    let channel = |range: std::ops::Range<usize>| u8::from_str_radix(hex.get(range)?, 16).ok();
    Some(accesskit::Color {
        red: channel(0..2)?,
        green: channel(2..4)?,
        blue: channel(4..6)?,
        alpha: 255,
    })
}

fn accesskit_color(color: style::color::AbsoluteColor) -> accesskit::Color {
    let color = color.into_srgb_legacy();
    let components = *color.raw_components();
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    accesskit::Color {
        red: channel(components[0]),
        green: channel(components[1]),
        blue: channel(components[2]),
        alpha: channel(components[3]),
    }
}

fn accesskit_text_decoration(
    style: TextDecorationStyle,
    color: style::color::AbsoluteColor,
) -> accesskit::TextDecoration {
    let style = match style {
        TextDecorationStyle::Dotted => accesskit::TextDecorationStyle::Dotted,
        TextDecorationStyle::Dashed => accesskit::TextDecorationStyle::Dashed,
        TextDecorationStyle::Double => accesskit::TextDecorationStyle::Double,
        TextDecorationStyle::Wavy => accesskit::TextDecorationStyle::Wavy,
        TextDecorationStyle::None | TextDecorationStyle::Solid => {
            accesskit::TextDecorationStyle::Solid
        },
    };
    accesskit::TextDecoration {
        style,
        color: accesskit_color(color),
    }
}

fn utf32_offset_to_grapheme_index(text: &str, offset: Utf32CodeUnits) -> usize {
    let byte_offset = offset
        .to_utf8_code_units_in(AssumeUnder4GB, text)
        .0 as usize;
    let mut grapheme_index = 0;
    for boundary in GraphemeClusterSegmenter::new().segment_str(text) {
        if boundary > byte_offset {
            break;
        }
        if boundary != 0 {
            grapheme_index += 1;
        }
    }
    grapheme_index
}

fn scroll_offset_to_affine(layout_vector: LayoutVector2D) -> Affine {
    Affine::translate((
        -layout_vector.x.to_f64().unwrap_or(0.),
        -layout_vector.y.to_f64().unwrap_or(0.),
    ))
}

fn affine_for_fast_layout_transform(transform: FastLayoutTransform) -> Option<Affine> {
    match transform {
        FastLayoutTransform::Offset(offset) => Some(Affine::translate((
            offset.x as f64,
            offset.y as f64,
        ))),
        FastLayoutTransform::Transform { transform, .. } => {
            // Accessibility transforms apply to content in the element-local z=0 plane.
            // Even when a CSS transform is three-dimensional, its projection of that
            // plane is exactly affine if the homogeneous w coordinate does not depend
            // on x or y. Purely z-dependent perspective terms only scale w uniformly,
            // so divide the affine coefficients by that constant denominator.
            if transform.m14 != 0.0 || transform.m24 != 0.0 || transform.m44 <= 0.0 {
                return None;
            }
            let w = transform.m44 as f64;
            Some(Affine::new([
                transform.m11 as f64 / w,
                transform.m12 as f64 / w,
                transform.m21 as f64 / w,
                transform.m22 as f64 / w,
                transform.m41 as f64 / w,
                transform.m42 as f64 / w,
            ]))
        },
    }
}

#[derive(Clone, Copy, Default)]
struct OwnedSpatialTransforms {
    css_transform: Option<Affine>,
    sticky_transform: Option<Affine>,
    sticky_owner_fragment_id: Option<u64>,
}

fn adjusted_reference_frame_transform(info: &ReferenceFrameNodeInfo) -> FastLayoutTransform {
    // Spatial-tree transforms are local to their parent spatial node. The frame origin
    // compensation converts the element-local transform-origin matrix into the
    // untransformed document coordinate space used for accessibility bounds.
    let offset = info.frame_origin_for_query.to_vector();
    info.transform
        .pre_translate(-offset)
        .then_translate(offset)
}

fn affine_for_reference_frame(
    scroll_tree: &ScrollTree,
    spatial_tree_node_id: ScrollTreeNodeId,
    info: &ReferenceFrameNodeInfo,
) -> Option<Affine> {
    if !matches!(info.kind, ReferenceFrameKind::Transform { .. }) {
        return None;
    }

    let mut transform = adjusted_reference_frame_transform(info);

    // Parent perspective is not an element-owned transform, so it has no accessibility
    // node of its own. Fold spatially enclosing perspective frames into the outermost
    // transformed element they affect. Stop at an enclosing element transform: that
    // outer element already received the perspective fold, and folding it again here
    // would double-apply it through AccessKit ancestor composition.
    let mut ancestor_id = scroll_tree.get_node(spatial_tree_node_id).parent;
    while let Some(node_id) = ancestor_id {
        let node = scroll_tree.get_node(node_id);
        match &node.info {
            SpatialTreeNodeInfo::ReferenceFrame(parent_info)
                if matches!(parent_info.kind, ReferenceFrameKind::Transform { .. }) =>
            {
                break;
            },
            SpatialTreeNodeInfo::ReferenceFrame(parent_info)
                if matches!(parent_info.kind, ReferenceFrameKind::Perspective { .. }) =>
            {
                transform = transform.then(&adjusted_reference_frame_transform(parent_info));
            },
            _ => {},
        }
        ancestor_id = node.parent;
    }

    affine_for_fast_layout_transform(transform)
}

fn local_sticky_transform(
    scroll_tree: &ScrollTree,
    spatial_tree_node_id: ScrollTreeNodeId,
) -> Option<Affine> {
    let scroll_tree_node = scroll_tree.get_node(spatial_tree_node_id);
    if !matches!(scroll_tree_node.info, SpatialTreeNodeInfo::Sticky(_)) {
        return None;
    }
    let parent = scroll_tree_node.parent?;
    let offset = scroll_tree.cumulative_sticky_offsets(spatial_tree_node_id) -
        scroll_tree.cumulative_sticky_offsets(parent);
    Some(Affine::translate((offset.x as f64, offset.y as f64)))
}

fn spatial_transforms_for_dom_node(
    dom_node: &ServoLayoutNode<'_>,
    context: &AccessibilityContext,
) -> OwnedSpatialTransforms {
    let mut result = OwnedSpatialTransforms::default();
    let fragments = dom_node.fragments_for_pseudo(None);
    let Some(fragment) = fragments.first() else {
        return result;
    };
    let Some(spatial_tree_node_id) = fragment.spatial_tree_node() else {
        return result;
    };
    let scroll_tree = &context.stacking_context_tree.paint_info.scroll_tree;
    let scroll_tree_node = scroll_tree.get_node(spatial_tree_node_id);

    // A descendant fragment can share these spatial nodes. Only use them when this
    // element's own box has the style that created them.
    let Some(box_fragment) = fragment.retrieve_box_fragment() else {
        return result;
    };
    let style = box_fragment.style();
    let has_transform = style.has_effective_transform(box_fragment.base.flags);
    let is_sticky = style.get_box().position == ComputedPosition::Sticky;
    let owner_fragment_id = box_fragment
        .base
        .tag
        .map(|tag| tag.to_display_list_fragment_id());

    match &scroll_tree_node.info {
        SpatialTreeNodeInfo::ReferenceFrame(info) if has_transform => {
            result.css_transform =
                affine_for_reference_frame(scroll_tree, spatial_tree_node_id, info);
            if is_sticky &&
                owner_fragment_id.is_some() &&
                let Some(parent) = scroll_tree_node.parent &&
                let SpatialTreeNodeInfo::Sticky(sticky_info) =
                    &scroll_tree.get_node(parent).info &&
                sticky_info.owner_fragment_id == owner_fragment_id
            {
                result.sticky_owner_fragment_id = owner_fragment_id;
                result.sticky_transform = local_sticky_transform(scroll_tree, parent);
            }
        },
        SpatialTreeNodeInfo::Sticky(info)
            if is_sticky &&
                owner_fragment_id.is_some() &&
                info.owner_fragment_id == owner_fragment_id =>
        {
            result.sticky_owner_fragment_id = owner_fragment_id;
            result.sticky_transform =
                local_sticky_transform(scroll_tree, spatial_tree_node_id);
            if has_transform &&
                let Some(parent) = scroll_tree_node.parent &&
                let SpatialTreeNodeInfo::ReferenceFrame(info) =
                    &scroll_tree.get_node(parent).info
            {
                result.css_transform = affine_for_reference_frame(scroll_tree, parent, info);
            }
        },
        _ => {},
    }
    result
}

fn split_aria_idrefs(value: Option<&str>) -> Vec<String> {
    value
        .map(|ids| ids.split_whitespace().map(str::to_owned).collect())
        .unwrap_or_default()
}

fn single_aria_idref(value: Option<&str>) -> Option<String> {
    let value = value?.trim();
    (!value.is_empty() && !value.chars().any(|character| character.is_whitespace()))
        .then(|| value.to_owned())
}

fn collect_table_rows<'dom>(
    node: ServoLayoutNode<'dom>,
    rows: &mut Vec<ServoLayoutNode<'dom>>,
) {
    for child in node.dom_children() {
        if child
            .as_html_element()
            .is_some_and(|element| element.local_name() == &local_name!("tr"))
        {
            rows.push(child);
        } else {
            collect_table_rows(child, rows);
        }
    }
}


/// Parse an HTML table span attribute, defaulting missing or invalid values to
/// one as the table model does.
fn native_table_span(element: &ServoLayoutElement<'_>, name: &LocalName) -> usize {
    element
        .attribute_as_str(&ns!(), name)
        .and_then(|value| value.trim().parse::<usize>().ok())
        .unwrap_or(1)
}

/// Compute a simple HTML table grid: rows in tree order, cells advancing past
/// columns occupied by earlier row spans. This intentionally does not implement
/// every malformed-table edge case, but handles ordinary rowspan/colspan grids
/// instead of withholding all metadata for span-using tables.
fn native_table_geometry<'dom>(
    table_node: ServoLayoutNode<'dom>,
) -> (Vec<(OpaqueNode, usize, usize)>, usize, usize) {
    let mut rows = Vec::new();
    collect_table_rows(table_node, &mut rows);
    let mut cell_positions = Vec::new();
    // (exclusive end row, start column, exclusive end column)
    let mut spanning_cells: Vec<(usize, usize, usize)> = Vec::new();
    let mut column_count = 0;
    let mut row_count = rows.len();

    for (row_index, row) in rows.iter().enumerate() {
        let mut column = 0;
        for child in row.dom_children() {
            let Some(element) = child.as_html_element() else {
                continue;
            };
            if !matches!(
                element.local_name(),
                &local_name!("td") | &local_name!("th")
            ) {
                continue;
            }

            while spanning_cells.iter().any(|(end_row, start_column, end_column)| {
                *end_row > row_index && column >= *start_column && column < *end_column
            }) {
                column += 1;
            }

            let parsed_rowspan = native_table_span(&element, &local_name!("rowspan"));
            // A zero rowspan spans all remaining rows in the table.
            let rowspan = if parsed_rowspan == 0 {
                rows.len().saturating_sub(row_index).max(1)
            } else {
                parsed_rowspan
            };
            let colspan = native_table_span(&element, &local_name!("colspan")).max(1);
            cell_positions.push((child.opaque(), row_index, column));
            if rowspan > 1 {
                spanning_cells.push((row_index + rowspan, column, column + colspan));
                row_count = row_count.max(row_index + rowspan);
            }
            column += colspan;
            column_count = column_count.max(column);
        }

        if let Some(occupied_end) = spanning_cells
            .iter()
            .filter(|(end_row, _, _)| *end_row > row_index)
            .map(|(_, _, end_column)| *end_column)
            .max()
        {
            column_count = column_count.max(occupied_end);
        }
    }

    (cell_positions, row_count, column_count)
}

/// Infer native table dimensions in tree order, including ordinary
/// rowspan/colspan placement.
fn native_table_counts(dom_element: &ServoLayoutElement<'_>) -> Option<(usize, usize)> {
    if dom_element.local_name() != &local_name!("table") {
        return None;
    }
    let (_, row_count, column_count) = native_table_geometry(dom_element.as_node());
    (column_count > 0).then(|| (row_count, column_count))
}

/// Infer native table cell indexes in tree order, including ordinary
/// rowspan/colspan placement.
#[expect(unsafe_code)]
fn native_table_cell_indexes(dom_element: &ServoLayoutElement<'_>) -> Option<(usize, usize)> {
    if !matches!(
        dom_element.local_name(),
        &local_name!("td") | &local_name!("th")
    ) {
        return None;
    }

    let cell_node = dom_element.as_node();
    let cell_opaque = cell_node.opaque();
    let mut table_node = None;
    let mut ancestor = unsafe { cell_node.dangerous_flat_tree_parent() };
    while let Some(node) = ancestor {
        if node
            .as_html_element()
            .is_some_and(|element| element.local_name() == &local_name!("table"))
        {
            table_node = Some(node);
            break;
        }
        ancestor = unsafe { node.dangerous_flat_tree_parent() };
    }
    let table_node = table_node?;

    let (cell_positions, _, _) = native_table_geometry(table_node);
    cell_positions
        .into_iter()
        .find(|(opaque, _, _)| *opaque == cell_opaque)
        .map(|(_, row_index, column_index)| (row_index, column_index))
}

pub(super) type RadioGroupKey = (Option<String>, Option<OpaqueNode>, OpaqueNode);

struct GeneratedTextContent {
    text: String,
    bounds: Option<accesskit::Rect>,
    character_geometry: Option<crate::query::TextCharacterGeometry>,
    is_image: bool,
}

fn text_for_generated_text_fragment(
    text_fragment: &crate::fragment_tree::TextFragment,
) -> Option<String> {
    let range_in_text_run = text_fragment.run_data.map_dom_range_to_transformed_range(
        RangeAny::new(
            Some(text_fragment.character_range_in_dom_node.start),
            Some(text_fragment.character_range_in_dom_node.end),
        ),
    );
    let start_in_ifc = text_fragment.run_data.character_range_in_ifc_text.start;
    let string = text_fragment.run_data.text_content.get()?;
    let start =
        (range_in_text_run.start + start_in_ifc).to_utf8_code_units_in(AssumeUnder4GB, string);
    let end =
        (range_in_text_run.end + start_in_ifc).to_utf8_code_units_in(AssumeUnder4GB, string);
    Some(string[start.0 as usize..end.0 as usize].to_owned())
}

fn collect_generated_fragment_text(fragment: &Fragment, text: &mut String) {
    if let Fragment::Text(text_fragment) = fragment &&
        let Some(fragment_text) = text_for_generated_text_fragment(text_fragment)
    {
        text.push_str(&fragment_text);
    }
    if let Some(children) = fragment.children() {
        for child in children.iter() {
            collect_generated_fragment_text(child, text);
        }
    }
}

struct GeneratedContentStyle {
    alternative_text: Option<String>,
    contains_image: bool,
    contains_textual_content: bool,
}

fn generated_content_style_from_style(
    style: &ComputedValues,
    dom_node: &ServoLayoutNode<'_>,
) -> Option<GeneratedContentStyle> {
    let Content::Items(items) = &style.get_counters().content else {
        return None;
    };
    let visual_items = &items.items[..items.alt_start];
    let contains_image = visual_items
        .iter()
        .any(|item| matches!(item, ContentItem::Image(_)));
    let contains_textual_content = visual_items.iter().any(|item| {
        match item {
            ContentItem::String(string) => !string.trim().is_empty(),
            ContentItem::Attr(..) |
            ContentItem::Counter(..) |
            ContentItem::Counters(..) |
            ContentItem::OpenQuote |
            ContentItem::CloseQuote => true,
            ContentItem::NoOpenQuote | ContentItem::NoCloseQuote | ContentItem::Image(_) => false,
        }
    });
    let alternative_text = (items.alt_start < items.items.len()).then(|| {
        items.items[items.alt_start..]
            .iter()
            .filter_map(|item| match item {
                ContentItem::String(string) => Some(string.to_string()),
                ContentItem::Attr(name, fallback) => {
                    let attribute_value = dom_node.as_element().and_then(|element| {
                        element
                            .attribute_as_str(
                                &ns!(),
                                &web_atoms::LocalName::from(name.0.as_ref() as &str),
                            )
                            .map(str::to_owned)
                    });
                    attribute_value.or_else(|| fallback.as_ref().map(|value| value.to_string()))
                },
                _ => None,
            })
            .collect::<Vec<_>>()
            .concat()
    });
    Some(GeneratedContentStyle {
        alternative_text,
        contains_image,
        contains_textual_content,
    })
}

fn generated_content_style(
    fragment: &Fragment,
    dom_node: &ServoLayoutNode<'_>,
) -> Option<GeneratedContentStyle> {
    match fragment {
        Fragment::Box(box_fragment) | Fragment::Float(box_fragment) => {
            generated_content_style_from_style(&box_fragment.style(), dom_node)
        },
        Fragment::Positioning(positioning_fragment) => {
            generated_content_style_from_style(&positioning_fragment.style.borrow(), dom_node)
        },
        Fragment::Text(text_fragment) => {
            generated_content_style_from_style(&text_fragment.style(), dom_node)
        },
        Fragment::Image(image_fragment) => {
            generated_content_style_from_style(&image_fragment.style.borrow(), dom_node)
        },
        Fragment::LayoutRoot(_) |
        Fragment::AbsoluteOrFixedPositionedPlaceholder(_) |
        Fragment::IFrame(_) => None,
    }
}

fn generated_single_content(
    text: String,
    bounds: Option<Rect<Au, CSSPixel>>,
    character_geometry: Option<crate::query::TextCharacterGeometry>,
    is_image: bool,
) -> Vec<GeneratedTextContent> {
    vec![GeneratedTextContent {
        text,
        bounds: bounds.map(au_rect_to_accesskit_rect),
        character_geometry,
        is_image,
    }]
}

struct GeneratedContentSequenceBuilder<'a> {
    context: &'a AccessibilityContext<'a>,
    parts: Vec<GeneratedTextContent>,
    pending_text: String,
    pending_bounds: Option<Rect<Au, CSSPixel>>,
}

impl GeneratedContentSequenceBuilder<'_> {
    fn add_bounds(&mut self, fragment: &Fragment) {
        let Some(rect) = fragment.cumulative_box_area_rect(
            BoxAreaType::Border,
            self.context.layout_thread.into(),
        ) else {
            return;
        };
        self.pending_bounds = Some(match self.pending_bounds {
            Some(existing) => existing.union(&rect),
            None => rect,
        });
    }

    fn flush_pending_text(&mut self) {
        if self.pending_text.is_empty() {
            self.pending_bounds = None;
            return;
        }
        self.parts.push(GeneratedTextContent {
            text: std::mem::take(&mut self.pending_text),
            bounds: self.pending_bounds.take().map(au_rect_to_accesskit_rect),
            // Mixed generated content is split at image boundaries. The per-fragment
            // geometry concatenation used for a single generated text node cannot yet
            // represent those split subranges, so leave exact geometry unexposed here.
            character_geometry: None,
            is_image: false,
        });
    }

    fn push_image(&mut self, fragment: &Fragment) {
        self.flush_pending_text();
        let bounds = fragment
            .cumulative_box_area_rect(BoxAreaType::Border, self.context.layout_thread.into())
            .map(au_rect_to_accesskit_rect);
        self.parts.push(GeneratedTextContent {
            text: String::new(),
            bounds,
            character_geometry: None,
            is_image: true,
        });
    }

    fn collect_fragment(&mut self, fragment: &Fragment) {
        match fragment {
            Fragment::Text(text_fragment) => {
                if let Some(fragment_text) = text_for_generated_text_fragment(text_fragment) {
                    self.pending_text.push_str(&fragment_text);
                    self.add_bounds(fragment);
                }
            },
            Fragment::Image(_) => self.push_image(fragment),
            _ => {
                if let Some(children) = fragment.children() {
                    for child in children.iter() {
                        self.collect_fragment(child);
                    }
                }
            },
        }
    }

    fn finish(mut self) -> Vec<GeneratedTextContent> {
        self.flush_pending_text();
        self.parts
    }
}

fn generated_fragments_for_pseudo(
    dom_node: &ServoLayoutNode<'_>,
    pseudo: PseudoElement,
    context: &AccessibilityContext,
) -> Vec<Fragment> {
    let fragments = dom_node.fragments_for_pseudo(Some(pseudo));
    if !fragments.is_empty() {
        return fragments;
    }

    // `display: contents` pseudo-elements have no layout box of their own, so their
    // generated fragments are spliced directly into the surrounding formatting context
    // instead of being stored on a pseudo-element `LayoutBoxBase`. Collect those leaf
    // fragments by their pseudo-element tag. Check layout data before constructing the
    // pseudo node: querying style for a pseudo-element that was never generated can
    // panic for an unstyled element.
    if !dom_node.pseudo_layout_box_is_display_contents(pseudo) {
        return Vec::new();
    }
    let Some(pseudo_node) = dom_node.with_pseudo(pseudo) else {
        return Vec::new();
    };
    let tag = Tag::from(pseudo_node);
    let mut fragments = Vec::new();
    let fragment_tree = context.layout_thread.fragment_tree.borrow();
    let Some(fragment_tree) = fragment_tree.as_ref() else {
        return Vec::new();
    };
    fragment_tree.find(|fragment, _, _| {
        if matches!(fragment, Fragment::Text(_) | Fragment::Image(_)) &&
            fragment.tag() == Some(tag)
        {
            fragments.push(fragment.clone());
        }
        None::<()>
    });
    fragments
}

fn union_optional_accesskit_rect(
    bounds: &mut Option<accesskit::Rect>,
    rect: accesskit::Rect,
) {
    *bounds = Some(match bounds.take() {
        Some(existing) => existing.union(rect),
        None => rect,
    });
}

fn union_generated_fragment_bounds(
    dom_node: &ServoLayoutNode<'_>,
    context: &AccessibilityContext,
    bounds: &mut Option<accesskit::Rect>,
) {
    if dom_node.as_element().is_none() {
        return;
    }
    for pseudo in [PseudoElement::Marker, PseudoElement::Before, PseudoElement::After] {
        for fragment in generated_fragments_for_pseudo(dom_node, pseudo, context) {
            if let Some(rect) = fragment
                .cumulative_box_area_rect(BoxAreaType::Border, context.layout_thread.into())
                .map(au_rect_to_accesskit_rect)
            {
                union_optional_accesskit_rect(bounds, rect);
            }
        }
    }
}

fn union_rendered_descendant_bounds_in_subtree(
    dom_node: &ServoLayoutNode<'_>,
    context: &AccessibilityContext,
    bounds: &mut Option<accesskit::Rect>,
) {
    union_generated_fragment_bounds(dom_node, context, bounds);

    let mut pending: Vec<_> = dom_node.flat_tree_children().collect();
    while let Some(node) = pending.pop() {
        // A nested display-contents element delegates its geometry to its children. The
        // iterative walk visits those children itself, so querying it here would only
        // duplicate the same subtree repeatedly.
        if !matches!(node.rendering_type(), NodeRenderingType::DelegatesRendering) &&
            let Some(rect) = process_box_area_request(
                context.layout_thread,
                context.stacking_context_tree,
                node,
                BoxAreaType::Border,
                BoxAreaInclusion::Inlines,
            )
            .map(au_rect_to_accesskit_rect)
        {
            union_optional_accesskit_rect(bounds, rect);
        }
        union_generated_fragment_bounds(&node, context, bounds);
        pending.extend(node.flat_tree_children());
    }
}

fn generated_content_for_pseudo(
    dom_node: &ServoLayoutNode<'_>,
    pseudo: PseudoElement,
    context: &AccessibilityContext,
) -> Vec<GeneratedTextContent> {
    let fragments = generated_fragments_for_pseudo(dom_node, pseudo, context);
    if fragments.is_empty() {
        return Vec::new();
    }

    let mut rendered_text = String::new();
    for fragment in &fragments {
        collect_generated_fragment_text(fragment, &mut rendered_text);
    }
    let generated_style = fragments
            .iter()
            .find_map(|fragment| generated_content_style(fragment, dom_node));
    let stored_alternative_text = dom_node.with_pseudo(pseudo).and_then(|pseudo_node| {
        pseudo_node.with_layout_box(|layout_box| layout_box.generated_content_alternative_text())
    });
    let alternative_text = match stored_alternative_text {
        Some(text) => text,
        None => generated_style
            .as_ref()
            .and_then(|style| style.alternative_text.clone()),
    };
    if alternative_text.as_ref().is_some_and(|text| text.is_empty()) {
        return Vec::new();
    }

    let bounds = fragments
        .iter()
        .filter_map(|fragment| {
            fragment.cumulative_box_area_rect(BoxAreaType::Border, context.layout_thread.into())
        })
        .reduce(|unioned_rect, rect| unioned_rect.union(&rect));

    if let Some(alternative_text) = alternative_text.as_ref() {
        let is_image = generated_style
            .as_ref()
            .is_some_and(|style| style.contains_image);
        if alternative_text.is_empty() && !is_image {
            return Vec::new();
        }
        return generated_single_content(
            alternative_text.clone(),
            bounds,
            None,
            is_image,
        );
    }

    let contains_image = generated_style
        .as_ref()
        .is_some_and(|style| style.contains_image);
    let contains_textual_content = generated_style
        .as_ref()
        .is_some_and(|style| style.contains_textual_content);
    if contains_image && !contains_textual_content {
        return generated_single_content(String::new(), bounds, None, true);
    }
    if rendered_text.is_empty() && !contains_image {
        return Vec::new();
    }
    if !contains_image {
        let character_geometry = dom_node.with_pseudo(pseudo).and_then(|pseudo_node| {
            process_generated_text_character_geometry_request(
                context.layout_thread,
                pseudo_node,
                &rendered_text,
            )
        });
        return generated_single_content(rendered_text, bounds, character_geometry, false);
    }

    let mut builder = GeneratedContentSequenceBuilder {
        context,
        parts: Vec::new(),
        pending_text: String::new(),
        pending_bounds: None,
    };
    for fragment in &fragments {
        builder.collect_fragment(fragment);
    }
    let mut parts = builder.finish();
    let rendered_texts: Vec<_> = parts
        .iter()
        .filter(|part| !part.is_image)
        .map(|part| part.text.clone())
        .collect();
    if let Some(geometries) = dom_node.with_pseudo(pseudo).and_then(|pseudo_node| {
        process_generated_text_sequence_character_geometry_request(
            context.layout_thread,
            pseudo_node,
            &rendered_texts,
        )
    }) {
        let mut geometries = geometries.into_iter();
        for part in parts.iter_mut().filter(|part| !part.is_image) {
            part.character_geometry = geometries.next().flatten();
        }
    }
    parts
}


pub(super) struct AccessibilityNode {
    /// The unique ID for the node. This is used both as a key in [`AccessibilityTree`]'s cache of
    /// nodes, and as an identifier in [`accesskit`] datastructures: [`accesskit::Node`]s,
    /// [`accesskit::TreeUpdate`]s and [`accesskit::ActionRequest`]s.
    id: NodeId,
    /// The computed [`accesskit::Node`] data. This will be copied and serialized into a
    /// [`accesskit::TreeUpdate`] whenever it is changed during an update.
    accesskit_node: accesskit::Node,
    /// This node's parent, if any.
    parent_node: Option<WeakRefCell<AccessibilityNode>>,
    /// All this node's children.
    child_nodes: Vec<ArcRefCell<AccessibilityNode>>,
    /// The [`OpaqueNode`] for the DOM node which corresponds to this accessibility node, if any.
    /// An accessibility node may not correspond to a DOM node if it corresponds to a
    /// pseudo-element, or in a test.
    opaque_node: Option<OpaqueNode>,
    /// This node's scroll offset, if it is a scroll container which has scrolled. This is used to
    /// translate this node's children.
    scroll_offset: Option<LayoutVector2D>,
    scroll_range: Option<(LayoutVector2D, LayoutVector2D)>,
    /// The CSS transform owned by this node, represented in the coordinate space of its
    /// nearest transformed accessibility ancestor.
    css_transform: Option<Affine>,
    /// The sticky-position compensation owned by this node, if any.
    sticky_transform: Option<Affine>,
    /// Stable fragment identity of the sticky layout object owned by this node. Spatial
    /// node indices are display-list-local, so scroll-only updates re-resolve this owner
    /// in the current scroll tree instead of retaining a dangling index.
    sticky_owner_fragment_id: Option<u64>,
    /// The scroll translation inherited from a direct scrolling accessibility parent.
    inherited_scroll_transform: Option<Affine>,
    /// The current text-control selection for this element, if any. This is resolved
    /// against this node's text-run descendants after they have been updated.
    text_control_selection: Option<RangeAny<Utf32CodeUnits>>,
    /// The document selection in this contenteditable editing host, if any. This is resolved
    /// against this node's text-run descendants after they have been updated.
    contenteditable_selection: Option<AccessibilityDocumentSelection>,
    /// Synthetic empty editable text run used when a contenteditable host has no DOM children.
    empty_editable_text_run: Option<NodeId>,
    /// Virtual text node for the CSS `::marker` pseudo-element, if any.
    generated_marker_text_runs: Vec<NodeId>,
    /// Virtual text node for CSS `::before` generated content, if any.
    generated_before_text_runs: Vec<NodeId>,
    /// Virtual text node for CSS `::after` generated content, if any.
    generated_after_text_runs: Vec<NodeId>,
    /// The DOM id of this element, used to resolve accessibility relationships.
    dom_id: Option<String>,
    /// Unresolved DOM-id relationship targets declared by this element.
    aria_controls_ids: Vec<String>,
    aria_details_id: Option<String>,
    aria_flowto_ids: Vec<String>,
    aria_owns_ids: Vec<String>,
    aria_describedby_ids: Vec<String>,
    aria_labelledby_ids: Vec<String>,
    aria_active_descendant_id: Option<String>,
    internal_select_listbox_focused_option: bool,
    aria_errormessage_id: Option<String>,
    in_page_link_fragment: Option<String>,
    /// The positive `aria-setsize` value declared by this element, if any.
    /// AccessKit stores the corresponding size on the containing set instead.
    aria_set_size: Option<usize>,
    /// The positive `aria-posinset` value declared by this element, if any.
    /// Native/list-structure positions are inferred only when this is absent.
    aria_pos_in_set: Option<usize>,
    /// The positive `aria-level` value declared by this element, if any.
    /// Native/list-structure levels are inferred only when this is absent.
    aria_level: Option<usize>,
    /// Native radio-button grouping identity, resolved tree-wide into AccessKit node IDs.
    radio_group_key: Option<RadioGroupKey>,
    /// Whether this element uses an explicit or host-language attribute-backed
    /// accessible name instead of name-from-content.
    uses_explicit_or_attribute_name: bool,
    /// Other data which may be used to calculate properties in this or future updates.
    flags: Flags,
    /// Any dirty state for the current update.
    dirty_state: DirtyState,
}

impl AccessibilityNode {
    pub(super) fn new(id: NodeId) -> Self {
        Self::new_with_role(id, Role::Unknown)
    }

    pub(super) fn new_with_role(id: NodeId, role: Role) -> Self {
        Self {
            id,
            accesskit_node: accesskit::Node::new(role),
            parent_node: None,
            child_nodes: vec![],
            opaque_node: None,
            scroll_offset: None,
            scroll_range: None,
            css_transform: None,
            sticky_transform: None,
            sticky_owner_fragment_id: None,
            inherited_scroll_transform: None,
            text_control_selection: None,
            contenteditable_selection: None,
            empty_editable_text_run: None,
            generated_marker_text_runs: Vec::new(),
            generated_before_text_runs: Vec::new(),
            generated_after_text_runs: Vec::new(),
            dom_id: None,
            aria_controls_ids: Vec::new(),
            aria_details_id: None,
            aria_flowto_ids: Vec::new(),
            aria_owns_ids: Vec::new(),
            aria_describedby_ids: Vec::new(),
            aria_labelledby_ids: Vec::new(),
            aria_active_descendant_id: None,
            internal_select_listbox_focused_option: false,
            aria_errormessage_id: None,
            in_page_link_fragment: None,
            aria_set_size: None,
            aria_pos_in_set: None,
            aria_level: None,
            radio_group_key: None,
            uses_explicit_or_attribute_name: false,
            flags: Flags::empty(),
            dirty_state: DirtyState::empty(),
        }
    }

    /// Update this node and its subtree based on damage from the DOM.
    ///
    /// - First, if this node has damage from the DOM to be resolved, update the node from the DOM
    ///   tree, recursively populating any new children.
    /// - Next, recursively call this method for any children which are dirty, or have dirty
    ///   descendants.
    /// - Finally, update any properties on this node which are may have changed due to other
    ///   changes in the tree.
    ///
    /// At the end of this method, both `has_dirty_descendants` and `is_dirty` should be false for
    /// this node and all its descendants.
    pub(super) fn update_subtree<'update>(
        &mut self,
        ref_self: ArcRefCell<Self>,
        damage_from_parent: AccessibilityDamage,
        hidden: bool,
        context: &AccessibilityContext,
        tree: &mut AccessibilityTree,
        update: &mut AccessibilityUpdate<'update>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();

        let dom_node = update.take_dom_node(&self.id);
        let damage = update.take_damage(&self.id) | damage_from_parent;
        let mut children_changed = false;

        if let Some(dom_node) = dom_node {
            local_damage.insert(self.update_properties_and_children_from_dom_node(
                &ref_self, &dom_node, damage, tree, update, context,
            ));
            local_damage
                .insert(self.update_node_from_layout(
                    &dom_node, damage, hidden, context, update, tree,
                ));

            if local_damage.contains(LocalAccessibilityDamage::SubtreeChanged) {
                children_changed = true;
            }

            self.dirty_state -= DirtyState::HasDamage;
        }

        let layout_damage = damage & AccessibilityDamage::Layout;
        if self.dirty_state.descendant_has_damage() || !layout_damage.is_empty() {
            for child_node in self.children() {
                let child_node_ref = child_node.clone();
                let mut child_node = child_node.borrow_mut();
                let child_local_damage = child_node.update_subtree(
                    child_node_ref,
                    layout_damage,
                    hidden || self.is_hidden(),
                    context,
                    tree,
                    update,
                );
                if !child_local_damage.is_empty() {
                    local_damage.insert(LocalAccessibilityDamage::SubtreeChanged);
                    if child_local_damage.contains(LocalAccessibilityDamage::VisibilityChanged) {
                        children_changed = true;
                    }
                }
            }
        }
        self.dirty_state -= DirtyState::DescendantHasDamage;

        if children_changed && let Some(scroll_offset) = self.scroll_offset {
            // If this node may have new, or newly-visible, children, update their scroll offsets.
            self.set_scroll_offset(scroll_offset, self.scroll_range, update);
        }

        local_damage.insert(self.update_node_local(local_damage, update));

        if self.dirty_state.updated() {
            update.add(self);
        }

        local_damage
    }

    /// Update each of this node's ancestors based on changes which have already been applied in the
    /// tree.
    pub(super) fn update_ancestors(
        &self,
        local_damage: LocalAccessibilityDamage,
        update: &mut AccessibilityUpdate,
    ) {
        if local_damage.is_empty() {
            return;
        }
        for node in self.ancestors() {
            let mut node = node.borrow_mut();
            let _ = node.update_node_local(LocalAccessibilityDamage::SubtreeChanged, update);
            node.dirty_state -= DirtyState::DescendantHasDamage;
            if node.dirty_state.updated() {
                update.add(&mut node);
            }
        }
    }

    pub(super) fn initialize_from_dom_node(&mut self, dom_node: &ServoLayoutNode) {
        self.opaque_node = Some(dom_node.opaque());
        if let Some(dom_element) = dom_node.as_element() {
            let local_name = dom_element.local_name().to_ascii_lowercase();
            self.set_html_tag(&local_name);
        }
    }

    /// Update the given [`AccessibilityNode`] from its corresponding DOM node and
    /// [`AccessibilityDamage`].
    /// If it has new children, those will be created here, but not yet populated.
    // Any changed nodes will be added to the given [`AccessibilityUpdate`].
    fn update_properties_and_children_from_dom_node<'update>(
        &mut self,
        ref_self: &ArcRefCell<Self>,
        dom_node: &ServoLayoutNode<'update>,
        dom_damage: AccessibilityDamage,
        tree: &mut AccessibilityTree,
        update: &mut AccessibilityUpdate<'update>,
        context: &AccessibilityContext,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();

        if dom_damage.is_empty() {
            return local_damage;
        }

        // We check for layout damage here because we need to walk the DOM children of nodes with
        // layout damage in order to be able to recompute their bounds. Text nodes don't have
        // child nodes, so if the only damage is layout, we can early return here.
        if dom_damage == AccessibilityDamage::Layout && dom_node.is_text_node() {
            return local_damage;
        }

        update.counters.nodes_updated_from_dom += 1;

        if dom_damage.intersects(AccessibilityDamage::Node) {
            local_damage.insert(self.update_properties_from_dom_node(dom_node));
        }

        if dom_damage.intersects(AccessibilityDamage::Children | AccessibilityDamage::Layout) {
            // If this node has damage from layout, this ensures that all of its children have
            // their corresponding DOM nodes in `update`.
            local_damage
                .insert(self.update_children_from_dom_node(ref_self, dom_node, context, tree, update));
        }

        local_damage
    }

    /// Update this node's [`Self::children`] from its corresponding DOM node.
    /// If it has new children, those will be created here, but not yet populated.
    fn update_children_from_dom_node<'update>(
        &mut self,
        ref_self: &ArcRefCell<AccessibilityNode>,
        dom_node: &ServoLayoutNode<'update>,
        context: &AccessibilityContext,
        tree: &mut AccessibilityTree,
        update: &mut AccessibilityUpdate<'update>,
    ) -> LocalAccessibilityDamage {
        // User-agent shadow internals are implementation details of native widgets;
        // assistive technology should see the host control, not its private shadow DOM.
        // Text controls and selects are exceptions: AccessKit text positions and
        // selections require editable text runs, while combobox values currently
        // come from the select's shadow text.
        let dom_children = accessibility_flat_tree_children(dom_node);
        let is_empty_editing_host = dom_node
            .as_element()
            .and_then(|element| contenteditable_state(&element)) ==
            Some(true) &&
            dom_children.is_empty();
        let mut structural_damage = LocalAccessibilityDamage::empty();

        if !is_empty_editing_host && let Some(synthetic_id) = self.empty_editable_text_run.take() {
            if let Some(position) = self
                .child_nodes
                .iter()
                .position(|child| child.borrow().id() == synthetic_id)
            {
                self.child_nodes.remove(position);
            }
            let mut child_ids = Vec::from(self.child_ids());
            if let Some(position) = child_ids.iter().position(|id| *id == synthetic_id) {
                child_ids.remove(position);
            }
            self.accesskit_node.set_children(child_ids);
            update.set_tree_state_change(synthetic_id, TreeChange::Removed);
            self.dirty_state |= DirtyState::Updated;
            structural_damage.insert(LocalAccessibilityDamage::SubtreeChanged);
        }

        if is_empty_editing_host {
            if self.empty_editable_text_run.is_some() {
                return structural_damage;
            }

            for removed_child_id in Vec::from(self.child_ids()) {
                update.set_tree_state_change(removed_child_id, TreeChange::Removed);
            }
            self.child_nodes.clear();

            let (synthetic_id, synthetic_ref) = tree.create_virtual_node(update);
            {
                let mut synthetic = synthetic_ref.borrow_mut();
                synthetic.set_role(Role::TextRun);
                synthetic.set_value("");
                synthetic.set_text_segmentation_for_text("");
                synthetic.accesskit_node.set_character_positions([]);
                synthetic.accesskit_node.set_character_widths([]);
                synthetic.parent_node = Some(ref_self.downgrade());
            }
            self.child_nodes.push(synthetic_ref);
            self.empty_editable_text_run = Some(synthetic_id);
            self.accesskit_node.set_children(vec![synthetic_id]);
            self.dirty_state |= DirtyState::Updated | DirtyState::DescendantHasDamage;
            structural_damage.insert(LocalAccessibilityDamage::SubtreeChanged);
            return structural_damage;
        }

        enum ChildSource {
            Dom,
            Generated,
        }

        struct DesiredChild {
            id: NodeId,
            node: ArcRefCell<AccessibilityNode>,
            source: ChildSource,
        }

        let generated_marker = generated_content_for_pseudo(dom_node, PseudoElement::Marker, context);
        let generated_before = generated_content_for_pseudo(dom_node, PseudoElement::Before, context);
        let generated_after = generated_content_for_pseudo(dom_node, PseudoElement::After, context);

        // Preserve the established prefix-preserving reconciliation for the overwhelmingly
        // common case with no generated-content children. The generalized path below is only
        // needed while a `::before` or `::after` virtual node participates in the child list.
        if generated_marker.is_empty() &&
            generated_before.is_empty() &&
            generated_after.is_empty() &&
            self.generated_marker_text_runs.is_empty() &&
            self.generated_before_text_runs.is_empty() &&
            self.generated_after_text_runs.is_empty()
        {
            let mut remaining_dom_children = dom_children.into_iter().peekable();
            let mut old_child_ids = self.child_ids().iter().peekable();

            // Iterate over existing children and DOM children while they match. No action is necessary
            // for these nodes.
            let mut unchanged_count = 0usize;
            while let Some(&old_id) = old_child_ids.peek() &&
                let Some(dom_child) = remaining_dom_children.peek()
            {
                if tree.existing_id_for_opaque(dom_child.opaque()) == Some(*old_id) {
                    update.insert_dom_node(*old_id, *dom_child);
                    unchanged_count += 1;
                    old_child_ids.next();
                    remaining_dom_children.next();
                } else {
                    break;
                }
            }

            // If we iterated over all the DOM children without finding any changes, we're done.
            if old_child_ids.peek().is_none() && remaining_dom_children.peek().is_none() {
                return structural_damage;
            }

            // Remove all child nodes after the first `unchanged_count`.
            self.child_nodes.truncate(unchanged_count);
            let mut new_child_ids = Vec::from(self.child_ids());
            for removed_child_id in new_child_ids.split_off(unchanged_count) {
                update.set_tree_state_change(removed_child_id, TreeChange::Removed);
            }

            // Then, (re-)add all the remaining DOM children. Note that this means that some children
            // may end up being "Moved" even though they haven't changed parents, and may even be in the
            // same position as previously.
            let weak_self = ref_self.downgrade();
            for dom_child in remaining_dom_children {
                let (child_id, child_ref) = tree.get_or_create_node(&dom_child, update);
                update.insert_dom_node(child_id, dom_child);

    /// Update this node's properties from its corresponding DOM node.
    fn update_properties_from_dom_node(
        &mut self,
        dom_node: &ServoLayoutNode,
    ) -> LocalAccessibilityDamage {
        if let Some(dom_element) = dom_node.as_element() {
            self.set_properties_from_dom_element(&dom_element)
        } else if dom_node.type_id() == Some(LayoutNodeType::Text) {
            self.set_role(None, Role::TextRun)
        } else {
            self.set_role(None, Role::GenericContainer)
        }
    }

    fn set_properties_from_dom_element(
        &mut self,
        element: &ServoLayoutElement,
    ) -> LocalAccessibilityDamage {
        let local_name = element.local_name().to_ascii_lowercase();

        let mut local_damage = LocalAccessibilityDamage::empty();

        // An empty ID is equivalent to the element having no ID.
        // See https://dom.spec.whatwg.org/#concept-id
        match element.attribute(&ns!(), &local_name!("id")) {
            Some(id) if !id.is_empty() => self.set_html_id(id),
            _ => self.clear_html_id(),
        }

        let aria_role = role_from_role_attribute(element);
        // HTML_ELEMENT_ROLE_MAPPINGS are for roles which can be straightforwardly mapped from
        // the element's tag name with no other computation.
        let html_element_role = HTML_ELEMENT_ROLE_MAPPINGS.get(&local_name).cloned();

        match local_name {
            local_name!("a") => {
                local_damage.insert(self.set_properties_from_anchor_element(element, aria_role));
            },
            local_name!("h1") |
            local_name!("h2") |
            local_name!("h3") |
            local_name!("h4") |
            local_name!("h5") |
            local_name!("h6") => {
                local_damage
                    .insert(self.set_properties_from_heading_element(local_name, aria_role));
            },
            _ => local_damage.insert(self.set_role(
                aria_role,
                html_element_role.unwrap_or(Role::GenericContainer),
            )),
        }

        if NAME_FROM_AUTHOR_ROLES.contains(&self.role()) {
            local_damage.insert(self.set_name_from_author(name_from_author(element).as_deref()));
        }

        local_damage
    }

    fn set_properties_from_anchor_element(
        &mut self,
        element: &ServoLayoutElement,
        aria_role: Option<Role>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        if let Some(href) = element.attribute(&ns!(), &local_name!("href")) {
            // <a> with href has an implicit role of `link`, but the role may be overridden.
            local_damage.insert(self.set_role(aria_role, Role::Link));

            if self.role() == Role::Link {
                self.set_url(href);
            }

            // Even if the role was overridden, the element is still intrinsically clickable
            // and focusable.
            self.add_action(Action::Click);
            self.add_action(Action::Focus);
            self.add_action(Action::Blur);
        } else {
            // Without href, the <a> has a default role of `generic`. This may be overridden
            // with the `link` role (or any other role), but the element is no longer
            // interactive by default.
            local_damage.insert(self.set_role(aria_role, Role::GenericContainer));

            self.clear_url();

            // TODO(#50373): check for click listeners
            self.remove_action(Action::Click);

            // TODO(#50374): check for tabindex
            self.remove_action(Action::Focus);
            self.remove_action(Action::Blur);
        }

        local_damage
    }

    fn set_properties_from_heading_element(
        &mut self,
        local_name: LocalName,
        aria_role: Option<Role>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();

        local_damage.insert(self.set_role(aria_role, Role::Heading));

        if self.role() == Role::Heading {
            // Note: if we could use the HTMLHeadingElement struct here, we could query the level
            // directly.
            let level = match local_name {
                local_name!("h1") => 1usize,
                local_name!("h2") => 2usize,
                local_name!("h3") => 3usize,
                local_name!("h4") => 4usize,
                local_name!("h5") => 5usize,
                local_name!("h6") => 6usize,
                _ => unreachable!(
                    "set_properties_from_heading_element() should only be called with tagnames for \
                     h1-h6 elements"
                ),
            };
            self.set_level(level);
        } else {
            self.clear_level();
        }
                // Update self.child_nodes in place.
                self.child_nodes.push(child_ref.clone());
                new_child_ids.push(child_id);

                let mut child = child_ref.borrow_mut();
                child.parent_node = Some(weak_self.clone());

                if update.is_new(&child_id) {
                    self.dirty_state |= DirtyState::DescendantHasDamage;
                } else {
                    update.set_tree_state_change(child_id, TreeChange::PendingMove);
                }

                self.dirty_state
                    .propagate_descendant_has_damage(child.dirty_state);
            }

            // We can't update the AccessKit node's `children` in place, so we build up the full list
            // and then set it here.
            self.accesskit_node.set_children(new_child_ids);
            self.dirty_state |= DirtyState::Updated;

            structural_damage.insert(LocalAccessibilityDamage::SubtreeChanged);
            return structural_damage;
        }

        let weak_self = ref_self.downgrade();
        let mut desired_children = Vec::new();

        for (index, content) in generated_marker.iter().enumerate() {
            let (id, node) = self.generated_child_node(PseudoElement::Marker, index, tree, update);
            Self::update_generated_text_node(
                &node,
                content,
                weak_self.clone(),
                Self::generated_text_role(content, Role::ListMarker),
                update,
            );
            desired_children.push(DesiredChild {
                id,
                node,
                source: ChildSource::Generated,
            });
        }
        self.generated_marker_text_runs.truncate(generated_marker.len());

        for (index, content) in generated_before.iter().enumerate() {
            let (id, node) = self.generated_child_node(PseudoElement::Before, index, tree, update);
            Self::update_generated_text_node(
                &node,
                content,
                weak_self.clone(),
                Self::generated_text_role(content, Role::Label),
                update,
            );
            desired_children.push(DesiredChild {
                id,
                node,
                source: ChildSource::Generated,
            });
        }
        self.generated_before_text_runs.truncate(generated_before.len());

        for dom_child in dom_children {
            let (child_id, child_ref) = tree.get_or_create_node(&dom_child, update);
            // TODO(#47162): Since we need to update bounds for all nodes, we need to ensure every
            // AccessibilityNode has a corresponding DOM node available to be retrieved from the
            // AccessibilityUpdate. Once we no longer update bounds on all nodes, we won't need to
            // add all nodes like this.
            update.insert_dom_node(child_id, dom_child);
            desired_children.push(DesiredChild {
                id: child_id,
                node: child_ref,
                source: ChildSource::Dom,
            });
        }

        for (index, content) in generated_after.iter().enumerate() {
            let (id, node) = self.generated_child_node(PseudoElement::After, index, tree, update);
            Self::update_generated_text_node(
                &node,
                content,
                weak_self.clone(),
                Self::generated_text_role(content, Role::Label),
                update,
            );
            desired_children.push(DesiredChild {
                id,
                node,
                source: ChildSource::Generated,
            });
        }
        self.generated_after_text_runs.truncate(generated_after.len());

        let desired_child_ids: Vec<_> = desired_children.iter().map(|child| child.id).collect();
        let old_child_ids: Vec<_> = Vec::from(self.child_ids());
        if desired_child_ids == old_child_ids {
            for child in &desired_children {
                child.node.borrow_mut().parent_node = Some(weak_self.clone());
                self.dirty_state
                    .propagate_descendant_has_damage(child.node.borrow().dirty_state);
            }
            return structural_damage;
        }

        // Match the prior rebuilding behavior: any child that survives a structural rebuild is
        // treated as moved within the same update. This is noisier than strictly necessary, but
        // keeps move handling consistent with AccessKit's remove-then-add representation.
        for old_child_id in &old_child_ids {
            update.set_tree_state_change(*old_child_id, TreeChange::Removed);
        }

        self.child_nodes.clear();
        for child in desired_children {
            child.node.borrow_mut().parent_node = Some(weak_self.clone());
            self.child_nodes.push(child.node.clone());

            if update.is_new(&child.id) {
                self.dirty_state |= DirtyState::DescendantHasDamage;
            } else {
                update.set_tree_state_change(child.id, TreeChange::PendingMove);
            }

            self.dirty_state
                .propagate_descendant_has_damage(child.node.borrow().dirty_state);

            if matches!(child.source, ChildSource::Generated) {
                self.dirty_state |= DirtyState::DescendantHasDamage;
            }
        }

        self.accesskit_node.set_children(desired_child_ids);
        self.dirty_state |= DirtyState::Updated;
        structural_damage.insert(LocalAccessibilityDamage::SubtreeChanged);
        structural_damage
    }

    fn generated_child_node(
        &mut self,
        pseudo: PseudoElement,
        index: usize,
        tree: &mut AccessibilityTree,
        update: &mut AccessibilityUpdate,
    ) -> (NodeId, ArcRefCell<AccessibilityNode>) {
        let slots = match pseudo {
            PseudoElement::Marker => &mut self.generated_marker_text_runs,
            PseudoElement::Before => &mut self.generated_before_text_runs,
            PseudoElement::After => &mut self.generated_after_text_runs,
            _ => unreachable!("Only marker, before, and after generated content are exposed"),
        };
        if let Some(id) = slots.get(index).copied() &&
            let Some(node) = self
                .child_nodes
                .iter()
                .find(|child| child.borrow().id() == id)
                .cloned()
        {
            return (id, node);
        }

        let (id, node) = tree.create_virtual_node(update);
        if slots.len() == index {
            slots.push(id);
        } else {
            slots.insert(index, id);
        }
        (id, node)
    }

    fn generated_text_role(content: &GeneratedTextContent, default_role: Role) -> Role {
        if content.is_image {
            Role::Image
        } else {
            default_role
        }
    }

    fn update_generated_text_node(
        node: &ArcRefCell<AccessibilityNode>,
        content: &GeneratedTextContent,
        parent: WeakRefCell<AccessibilityNode>,
        role: Role,
        update: &mut AccessibilityUpdate,
    ) {
        let mut node = node.borrow_mut();
        node.parent_node = Some(parent);
        node.set_role(role);
        if role == Role::Image {
            if content.text.is_empty() {
                node.clear_label();
            } else {
                node.set_label(&content.text);
            }
            node.clear_value();
        } else {
            node.clear_label();
            node.set_value(&content.text);
            node.set_text_segmentation_for_text(&content.text);
        }
        node.clear_hidden();
        match content.bounds {
            Some(bounds) => node.set_bounds(bounds),
            None => node.clear_bounds(),
        }
        match content.character_geometry.as_ref() {
            Some(geometry) => {
                if node.accesskit_node.character_positions() != Some(&geometry.positions[..]) {
                    node.accesskit_node
                        .set_character_positions(geometry.positions.clone());
                    node.dirty_state |= DirtyState::Updated;
                }
                if node.accesskit_node.character_widths() != Some(&geometry.widths[..]) {
                    node.accesskit_node
                        .set_character_widths(geometry.widths.clone());
                    node.dirty_state |= DirtyState::Updated;
                }
            },
            None => {
                if node.accesskit_node.character_positions().is_some() {
                    node.accesskit_node.clear_character_positions();
                    node.dirty_state |= DirtyState::Updated;
                }
                if node.accesskit_node.character_widths().is_some() {
                    node.accesskit_node.clear_character_widths();
                    node.dirty_state |= DirtyState::Updated;
                }
            },
        }
        if node.dirty_state.updated() {
            update.add(&mut node);
        }
    }

    /// Update this node's properties from its corresponding DOM node.
    fn update_properties_from_dom_node(
        &mut self,
        dom_node: &ServoLayoutNode,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        local_damage.insert(self.set_role(role_from_dom_node(dom_node)));

        let clickable = dom_node
            .as_element()
            .is_some_and(|element| element_supports_click_activation(&element));
        self.update_action_support(Action::Click, clickable);
        let focusable = dom_node
            .as_element()
            .is_some_and(|element| element_is_accessibility_focusable(&element));
        self.update_action_support(
            Action::Focus,
            focusable || self.role() == Role::RootWebArea,
        );

        local_damage.insert(self.update_contenteditable_from_dom_node(dom_node));

        if let Some(dom_element) = dom_node.as_element() {
            if dom_element.local_name() == &local_name!("br") &&
                dom_node.is_editable_or_editing_host()
            {
                local_damage.insert(self.set_value("\n"));
                local_damage.insert(self.set_text_segmentation_for_text("\n"));
            }
            let embedded_object_text_unit = dom_node.is_editable_or_editing_host() &&
                dom_element.is_replaced_text_emission_element_for_layout();
            local_damage.insert(
                self.update_embedded_object_text_unit(embedded_object_text_unit),
            );
            local_damage.insert(self.update_relationship_sources_from_dom_element(&dom_element));
            local_damage.insert(self.update_accessibility_name_from_dom_element(&dom_element));
            local_damage.insert(self.update_aria_hidden_from_dom_element(&dom_element));
            local_damage.insert(self.update_heading_level_from_dom_element(&dom_element));
            local_damage.insert(self.update_orientation_from_dom_element(&dom_element));
            local_damage.insert(self.update_list_style_from_dom_element(&dom_element));
            local_damage.insert(self.update_link_properties_from_dom_element(&dom_element));
            local_damage.insert(self.update_language_from_dom_element(&dom_element));
            local_damage.insert(self.update_role_description_from_dom_element(&dom_element));
            local_damage.insert(self.update_braille_metadata_from_dom_element(&dom_element));
            local_damage.insert(self.update_invalid_from_dom_element(&dom_element));
            local_damage.insert(self.update_aria_current_from_dom_element(&dom_element));
            local_damage.insert(self.update_has_popup_from_dom_element(&dom_element));
            local_damage.insert(self.update_keyboard_shortcut_from_dom_element(&dom_element));
            local_damage.insert(self.update_access_key_from_dom_element(&dom_element));
            local_damage.insert(self.update_tooltip_from_dom_element(&dom_element));
            local_damage.insert(self.update_autocomplete_from_dom_element(&dom_element));
            local_damage.insert(self.update_multiselectable_from_dom_element(&dom_element));
            local_damage.insert(self.update_table_metadata_from_dom_element(&dom_element));
            local_damage.insert(self.update_sort_direction_from_dom_element(&dom_element));
            local_damage.insert(self.update_index_text_from_dom_element(&dom_element));
            local_damage.insert(self.update_aria_state_properties_from_dom_element(&dom_element));
            local_damage.insert(self.update_modal_from_dom_element(&dom_element));
            local_damage.insert(self.update_description_from_dom_element(&dom_element));
            local_damage.insert(self.update_form_control_properties_from_dom_element(&dom_element));
            local_damage.insert(self.update_image_properties_from_dom_element(&dom_element));
        }

        local_damage
    }

    fn set_properties_from_dom_element(
        &mut self,
        element: &ServoLayoutElement,
    ) -> LocalAccessibilityDamage {
        let local_name = element.local_name().to_ascii_lowercase();

        let mut local_damage = LocalAccessibilityDamage::empty();

        // An empty ID is equivalent to the element having no ID.
        // See https://dom.spec.whatwg.org/#concept-id
        match element.attribute(&ns!(), &local_name!("id")) {
            Some(id) if !id.is_empty() => self.set_html_id(id),
            _ => self.clear_html_id(),
        }

        let role = if let Some(aria_role) = role_from_role_attribute(element) {
            // Role from `role` attribute takes precedence.
            Some(aria_role)
        } else if let Some(&html_element_role) = HTML_ELEMENT_ROLE_MAPPINGS.get(&local_name) {
            // HTML_ELEMENT_ROLE_MAPPINGS are for roles which can be straightforwardly mapped from
            // the element's tag name with no other computation.
            Some(html_element_role)
        } else {
            None
        };

        match local_name {
            local_name!("a") => {
                local_damage.insert(self.set_properties_from_anchor_element(element, role));
            },
            local_name!("h1") |
            local_name!("h2") |
            local_name!("h3") |
            local_name!("h4") |
            local_name!("h5") |
            local_name!("h6") => {
                local_damage.insert(self.set_properties_from_heading_element(local_name, role));
            },
            _ => local_damage.insert(self.set_role(role.unwrap_or(Role::GenericContainer))),
        }

        local_damage
    }

    fn set_properties_from_anchor_element(
        &mut self,
        element: &ServoLayoutElement,
        role: Option<Role>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        if let Some(href) = element.attribute(&ns!(), &local_name!("href")) {
            // <a> with href has an implicit role of `link`, but the role may be overridden.
            let role = role.unwrap_or(Role::Link);
            local_damage.insert(self.set_role(role));

            if role == Role::Link {
                self.set_url(href);
            }

            // Even if the role was overridden, the element is still intrinsically clickable
            // and focusable.
            self.add_action(Action::Click);
            self.add_action(Action::Focus);
            self.add_action(Action::Blur);
        } else {
            // Without href, the <a> has a default role of `generic`. This may be overridden
            // with the `link` role (or any other role), but the element is no longer
            // interactive by default.
            local_damage.insert(self.set_role(role.unwrap_or(Role::GenericContainer)));

            self.clear_url();

            // TODO(#50373): check for click listeners
            self.remove_action(Action::Click);

            // TODO(#50374): check for tabindex
            self.remove_action(Action::Focus);
            self.remove_action(Action::Blur);
        }

        local_damage
    }

    fn set_properties_from_heading_element(
        &mut self,
        local_name: LocalName,
        role: Option<Role>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();

        let role = role.unwrap_or(Role::Heading);
        local_damage.insert(self.set_role(role));

        if role == Role::Heading {
            // Note: if we could use the HTMLHeadingElement struct here, we could query the level
            // directly.
            let level = match local_name {
                local_name!("h1") => 1usize,
                local_name!("h2") => 2usize,
                local_name!("h3") => 3usize,
                local_name!("h4") => 4usize,
                local_name!("h5") => 5usize,
                local_name!("h6") => 6usize,
                _ => unreachable!(
                    "set_properties_from_heading_element() should only be called with tagnames for \
                     h1-h6 elements"
                ),
            };
            self.set_level(level);
        } else {
            self.clear_level();
        }

        local_damage
    }

    /// Store DOM identity and unresolved relationship targets. Resolution into
    /// AccessKit node ids happens after the tree update, when target nodes are known.
    fn update_relationship_sources_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        self.dom_id = dom_element
            .attribute_as_str(&ns!(), &local_name!("id"))
            .filter(|id| !id.is_empty())
            .map(str::to_owned);
        let html_id = self.dom_id.as_deref();
        if self.accesskit_node.html_id() != html_id {
            match html_id {
                Some(id) => self.accesskit_node.set_html_id(id),
                None => self.accesskit_node.clear_html_id(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let html_class_list = dom_element
            .attribute_as_str(&ns!(), &local_name!("class"))
            .map(str::trim)
            .filter(|class_list| !class_list.is_empty());
        if self.accesskit_node.html_class_list() != html_class_list {
            match html_class_list {
                Some(class_list) => self.accesskit_node.set_html_class_list(class_list),
                None => self.accesskit_node.clear_html_class_list(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        self.aria_controls_ids = split_aria_idrefs(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-controls")),
        );
        if let Some(datalist_id) = dom_element.accessibility_datalist_combobox_target() &&
            !self.aria_controls_ids.contains(&datalist_id)
        {
            self.aria_controls_ids.push(datalist_id);
        }
        self.aria_details_id = single_aria_idref(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-details")),
        );
        self.aria_flowto_ids = split_aria_idrefs(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-flowto")),
        );
        self.aria_owns_ids = split_aria_idrefs(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-owns")),
        );
        self.aria_describedby_ids = split_aria_idrefs(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-describedby")),
        );
        self.aria_labelledby_ids = split_aria_idrefs(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-labelledby")),
        );
        self.aria_active_descendant_id = single_aria_idref(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-activedescendant")),
        );
        self.internal_select_listbox_focused_option = dom_element
            .attribute_as_str(&ns!(), &LocalName::from("data-servo-select-focused-option"))
            .is_some();
        self.aria_errormessage_id = single_aria_idref(
            dom_element.attribute_as_str(&ns!(), &local_name!("aria-errormessage")),
        );
        let local_name = dom_element.local_name().to_ascii_lowercase();
        let is_link = matches!(local_name, local_name!("a") | local_name!("area")) ||
            role_from_role_attribute(dom_element) == Some(Role::Link);
        self.in_page_link_fragment = if is_link {
            dom_element
                .attribute_as_str(&ns!(), &local_name!("href"))
                .and_then(|href| href.strip_prefix('#'))
                .filter(|fragment| !fragment.is_empty())
                .map(str::to_owned)
        } else {
            None
        };
        local_damage
    }

    pub(super) fn dom_id(&self) -> Option<&str> {
        self.dom_id.as_deref()
    }

    pub(super) fn aria_set_size(&self) -> Option<usize> {
        self.aria_set_size
    }

    pub(super) fn aria_pos_in_set(&self) -> Option<usize> {
        self.aria_pos_in_set
    }

    pub(super) fn aria_level(&self) -> Option<usize> {
        self.aria_level
    }

    pub(super) fn radio_group_key(&self) -> Option<&RadioGroupKey> {
        self.radio_group_key.as_ref()
    }


    pub(super) fn accessibility_controls(&self) -> &[NodeId] {
        self.accesskit_node.controls()
    }

    pub(super) fn accessibility_has_popup(&self) -> Option<HasPopup> {
        self.accesskit_node.has_popup()
    }

    pub(super) fn update_popup_for(&mut self, source: Option<NodeId>) -> bool {
        if self.accesskit_node.popup_for() == source {
            return false;
        }
        match source {
            Some(source) => self.accesskit_node.set_popup_for(source),
            None => self.accesskit_node.clear_popup_for(),
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    pub(super) fn accessibility_owns(&self) -> &[NodeId] {
        self.accesskit_node.owns()
    }

    pub(super) fn update_member_of(&mut self, group: Option<NodeId>) -> bool {
        if self.accesskit_node.member_of() == group {
            return false;
        }
        match group {
            Some(group) => self.accesskit_node.set_member_of(group),
            None => self.accesskit_node.clear_member_of(),
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    pub(super) fn update_radio_group(&mut self, members: Vec<NodeId>) -> bool {
        if self.accesskit_node.radio_group() == members.as_slice() {
            return false;
        }
        if members.is_empty() {
            self.accesskit_node.clear_radio_group();
        } else {
            self.accesskit_node.set_radio_group(members);
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    pub(super) fn update_position_in_set(&mut self, position: Option<usize>) -> bool {
        if self.accesskit_node.position_in_set() == position {
            return false;
        }
        match position {
            Some(position) => self.accesskit_node.set_position_in_set(position),
            None => self.accesskit_node.clear_position_in_set(),
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    pub(super) fn update_level(&mut self, level: Option<usize>) -> bool {
        if self.accesskit_node.level() == level {
            return false;
        }
        match level {
            Some(level) => self.accesskit_node.set_level(level),
            None => self.accesskit_node.clear_level(),
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    pub(super) fn update_size_of_set(&mut self, size: Option<usize>) -> bool {
        if self.accesskit_node.size_of_set() == size {
            return false;
        }
        match size {
            Some(size) => self.accesskit_node.set_size_of_set(size),
            None => self.accesskit_node.clear_size_of_set(),
        }
        self.dirty_state |= DirtyState::Updated;
        true
    }

    /// Resolve all DOM-id relationship references against the current accessibility tree.
    pub(super) fn resolve_dom_relationships(
        &mut self,
        resolve_id: impl Fn(&str) -> Option<NodeId>,
    ) -> bool {
        let mut changed = false;
        let resolve_list = |ids: &[String]| {
            ids.iter().filter_map(|id| resolve_id(id)).collect::<Vec<_>>()
        };

        let controls = resolve_list(&self.aria_controls_ids);
        if self.accesskit_node.controls() != controls.as_slice() {
            if controls.is_empty() {
                self.accesskit_node.clear_controls();
            } else {
                self.accesskit_node.set_controls(controls);
            }
            changed = true;
        }

        let details = self
            .aria_details_id
            .as_deref()
            .and_then(|id| resolve_id(id))
            .into_iter()
            .collect::<Vec<_>>();
        if self.accesskit_node.details() != details.as_slice() {
            if details.is_empty() {
                self.accesskit_node.clear_details();
            } else {
                self.accesskit_node.set_details(details);
            }
            changed = true;
        }

        let flow_to = resolve_list(&self.aria_flowto_ids);
        if self.accesskit_node.flow_to() != flow_to.as_slice() {
            if flow_to.is_empty() {
                self.accesskit_node.clear_flow_to();
            } else {
                self.accesskit_node.set_flow_to(flow_to);
            }
            changed = true;
        }

        let owns = resolve_list(&self.aria_owns_ids);
        if self.accesskit_node.owns() != owns.as_slice() {
            if owns.is_empty() {
                self.accesskit_node.clear_owns();
            } else {
                self.accesskit_node.set_owns(owns);
            }
            changed = true;
        }

        let described_by = resolve_list(&self.aria_describedby_ids);
        if self.accesskit_node.described_by() != described_by.as_slice() {
            if described_by.is_empty() {
                self.accesskit_node.clear_described_by();
            } else {
                self.accesskit_node.set_described_by(described_by);
            }
            changed = true;
        }

        let labelled_by = resolve_list(&self.aria_labelledby_ids);
        if self.accesskit_node.labelled_by() != labelled_by.as_slice() {
            if labelled_by.is_empty() {
                self.accesskit_node.clear_labelled_by();
            } else {
                self.accesskit_node.set_labelled_by(labelled_by);
            }
            changed = true;
        }

        let in_page_target = self
            .in_page_link_fragment
            .as_deref()
            .and_then(|id| resolve_id(id));
        if self.accesskit_node.in_page_link_target() != in_page_target {
            match in_page_target {
                Some(id) => self.accesskit_node.set_in_page_link_target(id),
                None => self.accesskit_node.clear_in_page_link_target(),
            }
            changed = true;
        }

        let active_descendant = self
            .aria_active_descendant_id
            .as_deref()
            .and_then(|id| resolve_id(id));
        if self.accesskit_node.active_descendant() != active_descendant {
            match active_descendant {
                Some(id) => self.accesskit_node.set_active_descendant(id),
                None => self.accesskit_node.clear_active_descendant(),
            }
            changed = true;
        }

        let error_message = self
            .aria_errormessage_id
            .as_deref()
            .and_then(|id| resolve_id(id));
        if self.accesskit_node.error_message() != error_message {
            match error_message {
                Some(id) => self.accesskit_node.set_error_message(id),
                None => self.accesskit_node.clear_error_message(),
            }
            changed = true;
        }

        if changed {
            self.dirty_state |= DirtyState::Updated;
        }
        changed
    }

    /// Update explicit ARIA accessible names. Elements with host-language
    /// attribute-backed naming (form controls and images) are marked here but
    /// serialized by their specialized property updates below.
    fn update_accessibility_name_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let explicit_name = dom_element.accessibility_aria_name();
        let local_name = dom_element.local_name().to_ascii_lowercase();
        let host_uses_attribute_name = matches!(
            local_name,
            local_name!("input") | local_name!("textarea") | local_name!("select") |
                local_name!("option") | local_name!("img") | local_name!("iframe") |
                local_name!("body")
        );
        let uses_explicit_or_attribute_name =
            host_uses_attribute_name || explicit_name.is_some();
        let had_explicit_or_attribute_name = self.uses_explicit_or_attribute_name;
        self.uses_explicit_or_attribute_name = uses_explicit_or_attribute_name;

        if let Some(name) = explicit_name {
            return self.set_or_clear_label(Some(name.as_str()));
        }
        // Root web areas are named from the document title when they have no
        // explicit accessible name, matching browser platform trees.
        if local_name == local_name!("body") {
            let title = dom_element.accessibility_document_title();
            return self.set_or_clear_label(title.as_deref());
        }
        // Native option labels must be computed directly from the light DOM because
        // hidden datalist options have no rendered text descendants to collect.
        if local_name == local_name!("option") {
            let label = dom_element.accessibility_option_displayed_label();
            return self.set_or_clear_label(label.as_deref());
        }
        // HTML-AAM uses an iframe's `title` as its accessible name rather than merely
        // as tooltip metadata.
        if local_name == local_name!("iframe") {
            let title = dom_element
                .attribute_as_str(&ns!(), &local_name!("title"))
                .map(str::trim)
                .filter(|title| !title.is_empty());
            return self.set_or_clear_label(title);
        }
        if had_explicit_or_attribute_name && !uses_explicit_or_attribute_name {
            return self.clear_label();
        }
        LocalAccessibilityDamage::empty()
    }

    /// Update direct `aria-hidden` state. Hiddenness intentionally remains a
    /// property of the declaring accessibility node; consumers treat the whole
    /// subtree as hidden, while script marks the subtree dirty on mutations so
    /// stale content is refreshed when the subtree becomes visible again.
    fn update_aria_hidden_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let aria_hidden = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-hidden"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        let display_none = if dom_element.style_data().is_some() {
            let data = dom_element.element_data();
            data.styles.primary().get_display().is_none()
        } else {
            false
        };
        if aria_hidden || display_none {
            self.set_hidden()
        } else {
            self.clear_hidden()
        }
    }

    /// Update heading levels. `aria-level` is one-based in ARIA and zero-based
    /// in AccessKit; valid explicit values override native `<h1>`-`<h6>` levels.
    /// ARIA heading roles without any other level default to level 2.
    fn update_heading_level_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        if self.role() != Role::Heading {
            return self.set_or_clear_level(None);
        }
        let explicit = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-level"))
            .and_then(|value| value.trim().parse::<usize>().ok())
            .filter(|level| *level > 0);
        let implicit = match dom_element.local_name().to_ascii_lowercase() {
            local_name!("h1") => Some(1),
            local_name!("h2") => Some(2),
            local_name!("h3") => Some(3),
            local_name!("h4") => Some(4),
            local_name!("h5") => Some(5),
            local_name!("h6") => Some(6),
            _ => Some(2),
        };
        let level = explicit.or(implicit).map(|level| level - 1);
        self.set_or_clear_level(level)
    }

    /// Update orientation from explicit ARIA state and role-specific defaults.
    /// ARIA defines horizontal defaults for sliders, menu bars, tab lists, and
    /// toolbars, and vertical defaults for scrollbars, listboxes, menus, and trees;
    /// other roles remain undefined unless the attribute is explicit.
    fn update_orientation_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let explicit = match dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-orientation"))
        {
            Some(value) if value.eq_ignore_ascii_case("horizontal") => {
                Some(Orientation::Horizontal)
            },
            Some(value) if value.eq_ignore_ascii_case("vertical") => Some(Orientation::Vertical),
            _ => None,
        };
        let orientation = explicit.or(match self.role() {
            Role::Slider | Role::MenuBar | Role::Splitter | Role::TabList | Role::Toolbar => {
                Some(Orientation::Horizontal)
            },
            Role::ScrollBar | Role::ListBox | Role::Menu | Role::Tree => {
                Some(Orientation::Vertical)
            },
            _ => None,
        });
        self.set_or_clear_orientation(orientation)
    }

    /// Update hyperlink target URLs. Invalid or missing `href` values mean the
    /// element is not exposed as having a target URL.
    fn update_link_properties_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let url = if self.role() == Role::RootWebArea {
            Some(dom_element.accessibility_document_url())
        } else {
            dom_element.accessibility_url()
        };
        if self.accesskit_node.url() == url.as_deref() {
            return LocalAccessibilityDamage::empty();
        }
        match url {
            Some(url) => self.accesskit_node.set_url(url),
            None => self.accesskit_node.clear_url(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update the explicit language tag for this element. AccessKit language is
    /// inherited through the accessibility tree, so only the element declaring
    /// `lang` carries the property.
    fn update_language_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let language = dom_element
            .attribute_as_str(&ns!(), &local_name!("lang"))
            .map(str::trim)
            .filter(|language| !language.is_empty());
        if self.accesskit_node.language() == language {
            return LocalAccessibilityDamage::empty();
        }
        match language {
            Some(language) => self.accesskit_node.set_language(language.to_owned()),
            None => self.accesskit_node.clear_language(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update list-item marker style from the computed CSS list properties.
    fn update_list_style_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        if self.role() != Role::ListItem || dom_element.style_data().is_none() {
            if self.accesskit_node.list_style().is_some() {
                self.accesskit_node.clear_list_style();
                self.dirty_state |= DirtyState::Updated;
                return LocalAccessibilityDamage::StateChanged;
            }
            return LocalAccessibilityDamage::empty();
        }
        let element_data = dom_element.element_data();
        let list_style = element_data.styles.primary().get_list();
        let style = if !matches!(list_style.list_style_image, Image::None) {
            Some(accesskit::ListStyle::Image)
        } else {
            match &list_style.list_style_type.0 {
                CounterStyle::None => None,
                CounterStyle::Name(name) if name.0 == atom!("disc") => {
                    Some(accesskit::ListStyle::Disc)
                },
                CounterStyle::Name(name) if name.0 == atom!("circle") => {
                    Some(accesskit::ListStyle::Circle)
                },
                CounterStyle::Name(name) if name.0 == atom!("square") => {
                    Some(accesskit::ListStyle::Square)
                },
                CounterStyle::Name(name)
                    if name.0 == atom!("decimal") || name.0 == atom!("decimal-leading-zero") =>
                {
                    Some(accesskit::ListStyle::Numeric)
                },
                _ => Some(accesskit::ListStyle::Other),
            }
        };
        if self.accesskit_node.list_style() == style {
            return LocalAccessibilityDamage::empty();
        }
        match style {
            Some(style) => self.accesskit_node.set_list_style(style),
            None => self.accesskit_node.clear_list_style(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update custom role descriptions from `aria-roledescription`.
    fn update_role_description_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let description = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-roledescription"))
            .map(str::trim)
            .filter(|description| !description.is_empty());
        if self.accesskit_node.role_description() == description {
            return LocalAccessibilityDamage::empty();
        }
        match description {
            Some(description) => self.accesskit_node.set_role_description(description.to_owned()),
            None => self.accesskit_node.clear_role_description(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update braille-specific label and role description overrides.
    fn update_braille_metadata_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let mut changed = false;
        let braille_label = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-braillelabel"))
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if self.accesskit_node.braille_label() != braille_label {
            match braille_label {
                Some(value) => self.accesskit_node.set_braille_label(value.to_owned()),
                None => self.accesskit_node.clear_braille_label(),
            }
            changed = true;
        }
        let braille_role = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-brailleroledescription"))
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if self.accesskit_node.braille_role_description() != braille_role {
            match braille_role {
                Some(value) => self.accesskit_node.set_braille_role_description(value.to_owned()),
                None => self.accesskit_node.clear_braille_role_description(),
            }
            changed = true;
        }
        if changed {
            self.dirty_state |= DirtyState::Updated;
            LocalAccessibilityDamage::StateChanged
        } else {
            LocalAccessibilityDamage::empty()
        }
    }

    /// Update invalid-input state from `aria-invalid`. Values other than the
    /// recognized spelling/grammar tokens and explicit false are true according
    /// to ARIA's token fallback behavior.
    fn update_invalid_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let invalid = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-invalid"))
            .map(str::trim)
            .and_then(|value| {
                if value.eq_ignore_ascii_case("false") {
                    None
                } else if value.eq_ignore_ascii_case("spelling") {
                    Some(Invalid::Spelling)
                } else if value.eq_ignore_ascii_case("grammar") {
                    Some(Invalid::Grammar)
                } else {
                    Some(Invalid::True)
                }
            });
        let spelling_error = matches!(invalid, Some(Invalid::Spelling));
        let grammar_error = matches!(invalid, Some(Invalid::Grammar));
        let mut changed = false;
        if self.accesskit_node.invalid() != invalid {
            match invalid {
                Some(invalid) => self.accesskit_node.set_invalid(invalid),
                None => self.accesskit_node.clear_invalid(),
            }
            changed = true;
        }
        if self.accesskit_node.is_spelling_error() != spelling_error {
            if spelling_error {
                self.accesskit_node.set_is_spelling_error();
            } else {
                self.accesskit_node.clear_is_spelling_error();
            }
            changed = true;
        }
        if self.accesskit_node.is_grammar_error() != grammar_error {
            if grammar_error {
                self.accesskit_node.set_is_grammar_error();
            } else {
                self.accesskit_node.clear_is_grammar_error();
            }
            changed = true;
        }
        if !changed {
            return LocalAccessibilityDamage::empty();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update current-item state from `aria-current`. Unknown non-empty tokens
    /// fall back to true, while an empty or absent value exposes no state.
    fn update_aria_current_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let current = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-current"))
            .map(str::trim)
            .and_then(|value| {
                if value.is_empty() {
                    None
                } else if value.eq_ignore_ascii_case("false") {
                    Some(AriaCurrent::False)
                } else if value.eq_ignore_ascii_case("page") {
                    Some(AriaCurrent::Page)
                } else if value.eq_ignore_ascii_case("step") {
                    Some(AriaCurrent::Step)
                } else if value.eq_ignore_ascii_case("location") {
                    Some(AriaCurrent::Location)
                } else if value.eq_ignore_ascii_case("date") {
                    Some(AriaCurrent::Date)
                } else if value.eq_ignore_ascii_case("time") {
                    Some(AriaCurrent::Time)
                } else {
                    Some(AriaCurrent::True)
                }
            });
        if self.accesskit_node.aria_current() == current {
            return LocalAccessibilityDamage::empty();
        }
        match current {
            Some(current) => self.accesskit_node.set_aria_current(current),
            None => self.accesskit_node.clear_aria_current(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update popup type from `aria-haspopup`. ARIA true is equivalent to
    /// menu; false, empty, and unknown values expose no popup type. When the
    /// attribute is absent, comboboxes have an implicit listbox popup.
    fn update_has_popup_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let attribute = dom_element.attribute_as_str(&ns!(), &local_name!("aria-haspopup"));
        let has_popup = attribute
            .map(str::trim)
            .and_then(|value| {
                if value.eq_ignore_ascii_case("true") || value.eq_ignore_ascii_case("menu") {
                    Some(HasPopup::Menu)
                } else if value.eq_ignore_ascii_case("listbox") {
                    Some(HasPopup::Listbox)
                } else if value.eq_ignore_ascii_case("tree") {
                    Some(HasPopup::Tree)
                } else if value.eq_ignore_ascii_case("grid") {
                    Some(HasPopup::Grid)
                } else if value.eq_ignore_ascii_case("dialog") {
                    Some(HasPopup::Dialog)
                } else {
                    None
                }
            })
            .or_else(|| {
                (attribute.is_none() && self.role() == Role::ComboBox).then_some(HasPopup::Listbox)
            });
        if self.accesskit_node.has_popup() == has_popup {
            return LocalAccessibilityDamage::empty();
        }
        match has_popup {
            Some(has_popup) => self.accesskit_node.set_has_popup(has_popup),
            None => self.accesskit_node.clear_has_popup(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update keyboard shortcut hints from `aria-keyshortcuts`.
    fn update_keyboard_shortcut_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let shortcut = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-keyshortcuts"))
            .map(str::trim)
            .filter(|shortcut| !shortcut.is_empty());
        if self.accesskit_node.keyboard_shortcut() == shortcut {
            return LocalAccessibilityDamage::empty();
        }
        match shortcut {
            Some(shortcut) => self.accesskit_node.set_keyboard_shortcut(shortcut.to_owned()),
            None => self.accesskit_node.clear_keyboard_shortcut(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update the author-provided activation key hint from the HTML `accesskey` attribute.
    fn update_access_key_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let access_key = dom_element
            .attribute_as_str(&ns!(), &local_name!("accesskey"))
            .map(str::trim)
            .filter(|access_key| !access_key.is_empty());
        if self.accesskit_node.access_key() == access_key {
            return LocalAccessibilityDamage::empty();
        }
        match access_key {
            Some(access_key) => self.accesskit_node.set_access_key(access_key.to_owned()),
            None => self.accesskit_node.clear_access_key(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update native tooltip metadata from the HTML `title` attribute. AccessKit keeps
    /// tooltip-only naming separate from the primary label.
    fn update_tooltip_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let tooltip = dom_element
            .attribute_as_str(&ns!(), &local_name!("title"))
            .map(str::trim)
            .filter(|tooltip| !tooltip.is_empty());
        if self.accesskit_node.tooltip() == tooltip {
            return LocalAccessibilityDamage::empty();
        }
        match tooltip {
            Some(tooltip) => self.accesskit_node.set_tooltip(tooltip.to_owned()),
            None => self.accesskit_node.clear_tooltip(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update text-entry autocomplete behavior from `aria-autocomplete`.
    fn update_autocomplete_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let autocomplete = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-autocomplete"))
            .map(str::trim)
            .and_then(|value| {
                if value.eq_ignore_ascii_case("inline") {
                    Some(AutoComplete::Inline)
                } else if value.eq_ignore_ascii_case("list") {
                    Some(AutoComplete::List)
                } else if value.eq_ignore_ascii_case("both") {
                    Some(AutoComplete::Both)
                } else {
                    None
                }
            })
            .or_else(|| {
                dom_element
                    .accessibility_datalist_combobox_target()
                    .is_some()
                    .then_some(AutoComplete::List)
            });
        if self.accesskit_node.auto_complete() == autocomplete {
            return LocalAccessibilityDamage::empty();
        }
        match autocomplete {
            Some(autocomplete) => self.accesskit_node.set_auto_complete(autocomplete),
            None => self.accesskit_node.clear_auto_complete(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update multi-selectability from `aria-multiselectable`.
    fn update_multiselectable_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let enabled = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-multiselectable"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true")) ||
            (dom_element.local_name() == &local_name!("select") &&
                dom_element
                    .attribute(&ns!(), &local_name!("multiple"))
                    .is_some());
        if self.accesskit_node.is_multiselectable() == enabled {
            return LocalAccessibilityDamage::empty();
        }
        if enabled { self.accesskit_node.set_multiselectable(); } else { self.accesskit_node.clear_multiselectable(); }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update explicit table indexing metadata. ARIA indexes are one-based
    /// while AccessKit indexes are zero-based; counts and spans keep the same units.
    /// Update sort direction from `aria-sort` on row and column headers.
    /// `none`, invalid, empty, and absent values expose no sort direction.
    fn update_sort_direction_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let supported_role = matches!(self.role(), Role::ColumnHeader | Role::RowHeader);
        let sort_direction = supported_role
            .then(|| {
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("aria-sort"))
                    .map(str::trim)
                    .and_then(|value| {
                        if value.eq_ignore_ascii_case("ascending") {
                            Some(SortDirection::Ascending)
                        } else if value.eq_ignore_ascii_case("descending") {
                            Some(SortDirection::Descending)
                        } else if value.eq_ignore_ascii_case("other") {
                            Some(SortDirection::Other)
                        } else {
                            None
                        }
                    })
            })
            .flatten();
        if self.accesskit_node.sort_direction() == sort_direction {
            return LocalAccessibilityDamage::empty();
        }
        match sort_direction {
            Some(direction) => self.accesskit_node.set_sort_direction(direction),
            None => self.accesskit_node.clear_sort_direction(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn update_table_metadata_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let positive_integer = |name: &LocalName| {
            dom_element
                .attribute_as_str(&ns!(), name)
                .and_then(|value| value.trim().parse::<usize>().ok())
                .filter(|value| *value > 0)
        };
        let positive_native_cell_integer = |name: &LocalName| {
            matches!(
                dom_element.local_name(),
                &local_name!("td") | &local_name!("th")
            )
            .then(|| positive_integer(name))
            .flatten()
        };
        let native_table_cell_indexes = native_table_cell_indexes(dom_element);
        let native_table_counts = native_table_counts(dom_element);
        let mut local_damage = LocalAccessibilityDamage::empty();
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-rowindex"))
                .map(|value| value - 1)
                .or_else(|| native_table_cell_indexes.map(|(row_index, _)| row_index)),
            self.accesskit_node.row_index(),
            accesskit::Node::set_row_index,
            accesskit::Node::clear_row_index,
        ));
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-colindex"))
                .map(|value| value - 1)
                .or_else(|| native_table_cell_indexes.map(|(_, column_index)| column_index)),
            self.accesskit_node.column_index(),
            accesskit::Node::set_column_index,
            accesskit::Node::clear_column_index,
        ));
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-rowspan"))
                .or_else(|| positive_native_cell_integer(&local_name!("rowspan"))),
            self.accesskit_node.row_span(),
            accesskit::Node::set_row_span,
            accesskit::Node::clear_row_span,
        ));
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-colspan"))
                .or_else(|| positive_native_cell_integer(&local_name!("colspan"))),
            self.accesskit_node.column_span(),
            accesskit::Node::set_column_span,
            accesskit::Node::clear_column_span,
        ));
        self.aria_set_size = positive_integer(&local_name!("aria-setsize"));
        self.aria_pos_in_set = positive_integer(&local_name!("aria-posinset"));
        self.aria_level = positive_integer(&local_name!("aria-level"));
        local_damage.insert(self.set_or_clear_usize_property(
            self.aria_pos_in_set.map(|value| value - 1),
            self.accesskit_node.position_in_set(),
            accesskit::Node::set_position_in_set,
            accesskit::Node::clear_position_in_set,
        ));
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-rowcount"))
                .or_else(|| native_table_counts.map(|(row_count, _)| row_count)),
            self.accesskit_node.row_count(),
            accesskit::Node::set_row_count,
            accesskit::Node::clear_row_count,
        ));
        local_damage.insert(self.set_or_clear_usize_property(
            positive_integer(&local_name!("aria-colcount"))
                .or_else(|| native_table_counts.map(|(_, column_count)| column_count)),
            self.accesskit_node.column_count(),
            accesskit::Node::set_column_count,
            accesskit::Node::clear_column_count,
        ));
        local_damage
    }

    fn set_or_clear_usize_property(
        &mut self,
        value: Option<usize>,
        current: Option<usize>,
        set: fn(&mut accesskit::Node, usize),
        clear: fn(&mut accesskit::Node),
    ) -> LocalAccessibilityDamage {
        if current == value {
            return LocalAccessibilityDamage::empty();
        }
        match value {
            Some(value) => set(&mut self.accesskit_node, value),
            None => clear(&mut self.accesskit_node),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update human-readable row and column index text.
    fn update_index_text_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        let row_text = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-rowindextext"))
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if self.accesskit_node.row_index_text() != row_text {
            match row_text {
                Some(value) => self.accesskit_node.set_row_index_text(value),
                None => self.accesskit_node.clear_row_index_text(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let column_text = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-colindextext"))
            .map(str::trim)
            .filter(|value| !value.is_empty());
        if self.accesskit_node.column_index_text() != column_text {
            match column_text {
                Some(value) => self.accesskit_node.set_column_index_text(value),
                None => self.accesskit_node.clear_column_index_text(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        local_damage
    }

    /// Update expanded and toggle states from explicit ARIA attributes. Native
    /// checkbox/radio checkedness is applied later by the form-control update and
    /// takes precedence over the ARIA fallback serialized here.
    fn update_aria_state_properties_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let aria_bool = |name: &LocalName| {
            dom_element.attribute_as_str(&ns!(), name).and_then(|value| {
                if value.trim().eq_ignore_ascii_case("true") {
                    Some(true)
                } else if value.trim().eq_ignore_ascii_case("false") {
                    Some(false)
                } else {
                    None
                }
            })
        };
        let toggled = [local_name!("aria-checked"), local_name!("aria-pressed")]
            .iter()
            .find_map(|name| {
                dom_element.attribute_as_str(&ns!(), name).and_then(|value| {
                    if value.trim().eq_ignore_ascii_case("true") {
                        Some(Toggled::True)
                    } else if value.trim().eq_ignore_ascii_case("mixed") {
                        Some(Toggled::Mixed)
                    } else if value.trim().eq_ignore_ascii_case("false") {
                        Some(Toggled::False)
                    } else {
                        None
                    }
                })
            });
        let live = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-live"))
            .and_then(|value| {
                if value.trim().eq_ignore_ascii_case("off") {
                    Some(Live::Off)
                } else if value.trim().eq_ignore_ascii_case("assertive") {
                    Some(Live::Assertive)
                } else if value.trim().eq_ignore_ascii_case("polite") {
                    Some(Live::Polite)
                } else {
                    None
                }
            });
        let live_relevant = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-relevant"))
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let mut local_damage = LocalAccessibilityDamage::empty();
        let combobox_expanded = (self.role() == Role::ComboBox).then(|| {
            if dom_element.local_name() == &local_name!("select") {
                dom_element.accessibility_select_open_state()
            } else {
                None
            }
            .unwrap_or(false)
        });
        let expanded = aria_bool(&local_name!("aria-expanded"))
            .or_else(|| dom_element.accessibility_native_disclosure_state())
            .or(combobox_expanded);
        local_damage.insert(self.set_or_clear_expanded(expanded));
        let expansion_disabled = dom_element
            .attribute(&ns!(), &local_name!("disabled"))
            .is_some() ||
            dom_element
                .attribute_as_str(&ns!(), &local_name!("aria-disabled"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        self.update_action_support(
            Action::Expand,
            expanded == Some(false) && !expansion_disabled,
        );
        self.update_action_support(
            Action::Collapse,
            expanded == Some(true) && !expansion_disabled,
        );
        local_damage.insert(self.set_or_clear_toggled(toggled));
        local_damage.insert(self.set_or_clear_disabled(
            element_is_accessibility_disabled(dom_element),
        ));
        let selected = aria_bool(&local_name!("aria-selected"))
            .or_else(|| dom_element.accessibility_native_option_selected());
        local_damage.insert(self.set_or_clear_selected(selected));
        local_damage.insert(self.set_or_clear_live(live));
        if self.accesskit_node.live_relevant() != live_relevant.as_deref() {
            match live_relevant {
                Some(live_relevant) => self.accesskit_node.set_live_relevant(live_relevant),
                None => self.accesskit_node.clear_live_relevant(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        local_damage.insert(self.set_or_clear_bool_state(
            aria_bool(&local_name!("aria-busy")),
            self.accesskit_node.is_busy(),
            accesskit::Node::set_busy,
            accesskit::Node::clear_busy,
        ));
        local_damage.insert(self.set_or_clear_bool_state(
            aria_bool(&local_name!("aria-atomic")),
            self.accesskit_node.is_live_atomic(),
            accesskit::Node::set_live_atomic,
            accesskit::Node::clear_live_atomic,
        ));
        local_damage
    }

    /// Update modal state from `aria-modal` or the live modal state of a native `<dialog>`.
    /// This is invoked both for attribute damage and layout/state damage because native
    /// dialog modality changes do not necessarily mutate attributes.
    fn update_modal_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let aria_modal = dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-modal"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
        self.set_or_clear_flag(
            Some(aria_modal || dom_element.accessibility_is_modal_dialog()),
            self.accesskit_node.is_modal(),
            accesskit::Node::set_modal,
            accesskit::Node::clear_modal,
        )
    }

    /// Update accessible descriptions from `aria-describedby` references or direct
    /// `aria-description` text.
    fn update_description_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let description = dom_element.accessibility_description();
        let description = description.as_deref();
        if self.accesskit_node.description() == description {
            return LocalAccessibilityDamage::empty();
        }
        match description {
            Some(description) => self.accesskit_node.set_description(description.to_owned()),
            None => self.accesskit_node.clear_description(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    /// Update form-control state from layout-safe DOM state. Attribute-backed
    /// properties are read here; live text and checkedness come from script's
    /// layout-safe control state rather than the static attributes.
    fn update_form_control_properties_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        let local_name = dom_element.local_name().to_ascii_lowercase();
        let is_native_form_control = matches!(
            local_name,
            local_name!("input") | local_name!("textarea") | local_name!("select")
        );
        let is_range_control = matches!(
            self.role(),
            Role::Slider | Role::SpinButton | Role::ScrollBar | Role::ProgressIndicator | Role::Meter
        );
        let is_contenteditable_host = contenteditable_state(dom_element) == Some(true);
        if !is_native_form_control && !is_range_control && !is_contenteditable_host {
            return LocalAccessibilityDamage::empty();
        }

        let mut local_damage = LocalAccessibilityDamage::empty();
        if is_native_form_control {
            let accessible_name = dom_element.accessibility_name();
            local_damage.insert(self.set_or_clear_label(accessible_name.as_deref()));
            local_damage.insert(self.set_or_clear_placeholder(
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("placeholder"))
                    .filter(|placeholder| !placeholder.is_empty())
                    .or_else(|| {
                        dom_element
                            .attribute_as_str(&ns!(), &local_name!("aria-placeholder"))
                            .filter(|placeholder| !placeholder.is_empty())
                    }),
            ));
        }
        let is_numeric_control = matches!(self.role(), Role::Slider | Role::SpinButton);
        let aria_value_text = is_range_control
            .then(|| {
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("aria-valuetext"))
                    .filter(|value| !value.is_empty())
            })
            .flatten();
        let value = if is_range_control {
            aria_value_text.map(str::to_owned)
        } else if dom_element.local_name() == &local_name!("select") {
            (self.role() == Role::ComboBox)
                .then(|| dom_element.accessibility_select_value())
                .flatten()
        } else {
            dom_element.accessibility_value()
        };
        local_damage.insert(self.set_or_clear_value(value.as_deref()));
        let color_value = (self.role() == Role::ColorWell)
            .then(|| value.as_deref().and_then(accesskit_simple_color))
            .flatten();
        if self.accesskit_node.color_value() != color_value {
            match color_value {
                Some(color) => self.accesskit_node.set_color_value(color),
                None => self.accesskit_node.clear_color_value(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let numeric_step = is_numeric_control
            .then(|| dom_element.accessibility_numeric_step())
            .flatten();
        if is_range_control {
            let aria_number = |name: &LocalName| {
                dom_element
                    .attribute_as_str(&ns!(), name)
                    .and_then(|value| value.trim().parse::<f64>().ok())
                    .filter(|value| value.is_finite())
            };
            let default_minimum = matches!(
                self.role(),
                Role::ScrollBar | Role::ProgressIndicator | Role::Meter
            ).then_some(0.0);
            let default_maximum = matches!(
                self.role(),
                Role::ScrollBar | Role::ProgressIndicator | Role::Meter
            ).then_some(100.0);
            local_damage.insert(self.set_or_clear_numeric_value(
                aria_number(&local_name!("aria-valuenow"))
                    .or_else(|| dom_element.accessibility_numeric_value()),
            ));
            local_damage.insert(self.set_or_clear_min_numeric_value(
                aria_number(&local_name!("aria-valuemin"))
                    .or_else(|| dom_element.accessibility_numeric_minimum())
                    .or(default_minimum),
            ));
            local_damage.insert(self.set_or_clear_max_numeric_value(
                aria_number(&local_name!("aria-valuemax"))
                    .or_else(|| dom_element.accessibility_numeric_maximum())
                    .or(default_maximum),
            ));
            local_damage.insert(self.set_or_clear_numeric_value_step(numeric_step));
        } else {
            local_damage.insert(self.set_or_clear_numeric_value(None));
            local_damage.insert(self.set_or_clear_min_numeric_value(None));
            local_damage.insert(self.set_or_clear_max_numeric_value(None));
            local_damage.insert(self.set_or_clear_numeric_value_step(None));
        }

        if matches!(self.role(), Role::CheckBox | Role::RadioButton) {
            let indeterminate = self.role() == Role::CheckBox &&
                dom_element.accessibility_indeterminateness().unwrap_or(false);
            let toggled = if indeterminate {
                Toggled::Mixed
            } else {
                Toggled::from(dom_element.accessibility_checkedness().unwrap_or(false))
            };
            local_damage.insert(self.set_or_clear_toggled(Some(toggled)));
        }

        let aria_true = |name: &LocalName| {
            dom_element
                .attribute_as_str(&ns!(), name)
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
        };
        let disabled = element_is_accessibility_disabled(dom_element);
        let read_only = dom_element
            .attribute(&ns!(), &local_name!("readonly"))
            .is_some() ||
            aria_true(&local_name!("aria-readonly"));
        local_damage.insert(self.set_or_clear_disabled(disabled));
        local_damage.insert(self.set_or_clear_required(
            dom_element
                .attribute(&ns!(), &local_name!("required"))
                .is_some() ||
                aria_true(&local_name!("aria-required")),
        ));
        local_damage.insert(self.set_or_clear_read_only(read_only));
        let numeric_read_only = read_only && self.role() == Role::SpinButton;
        let numeric_actions = is_numeric_control && !disabled && !numeric_read_only;
        self.update_action_support(Action::Increment, numeric_actions);
        self.update_action_support(Action::Decrement, numeric_actions);
        let text_selection_actions = matches!(
            self.role(),
            Role::TextInput | Role::MultilineTextInput | Role::PasswordInput
        ) && !disabled;
        self.update_action_support(Action::SetTextSelection, text_selection_actions);
        let contenteditable_host = contenteditable_state(dom_element) == Some(true) && !disabled;
        let contenteditable_editing = contenteditable_host && !read_only;
        let text_editing_actions =
            (text_selection_actions || contenteditable_editing) && !read_only;
        if matches!(
            self.role(),
            Role::TextInput | Role::MultilineTextInput | Role::PasswordInput
        ) {
            self.update_action_support(Action::Focus, text_selection_actions);
        } else if contenteditable_host {
            self.update_action_support(Action::Focus, true);
        }
        self.update_action_support(Action::SetValue, text_editing_actions);
        self.update_action_support(Action::ReplaceSelectedText, text_editing_actions);
        let text_control_selection = dom_element.accessibility_text_selection();
        if self.text_control_selection != text_control_selection {
            self.text_control_selection = text_control_selection;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let contenteditable_selection = contenteditable_host
            .then(|| dom_element.accessibility_contenteditable_selection())
            .flatten();
        if self.contenteditable_selection != contenteditable_selection {
            self.contenteditable_selection = contenteditable_selection;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        self.radio_group_key = if self.role() == Role::RadioButton {
            dom_element.accessibility_radio_group_key()
        } else {
            None
        };
        local_damage
    }

    /// Update image accessibility properties. The `alt` attribute is the image's
    /// accessible name; unlike name-from-content roles, images do not use descendant text.
    fn update_image_properties_from_dom_element(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
    ) -> LocalAccessibilityDamage {
        if dom_element.local_name() != &local_name!("img") {
            return LocalAccessibilityDamage::empty();
        }
        let label = dom_element
            .accessibility_aria_name()
            .or_else(|| {
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("alt"))
                    .map(str::to_owned)
            });
        self.set_or_clear_label(label.as_deref())
    }

    /// Update this node's bounds from the current layout geometry.
    fn update_node_from_layout(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
        layout_damage: AccessibilityDamage,
        hidden: bool,
        context: &AccessibilityContext,
        update: &mut AccessibilityUpdate,
        tree: &mut AccessibilityTree,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();

        // Don't update bounds on nodes in hidden subtrees. User-agent text
        // is meaningful even when empty and therefore may have no layout box
        // or layout damage of its own.
        let is_ua_widget_text = dom_node.is_text_node() && dom_node.is_in_ua_widget();
        if (hidden && !is_ua_widget_text) ||
            (!layout_damage.intersects(AccessibilityDamage::Layout) && !is_ua_widget_text)
        {
            return local_damage;
        }

        if let Some(dom_element) = dom_node.as_element() &&
            dom_element.style_data().is_some()
        {
            let data = dom_element.element_data();
            let style = data.styles.primary();
            let aria_hidden = dom_element
                .attribute_as_str(&ns!(), &local_name!("aria-hidden"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
            if style.get_display().is_none() || aria_hidden {
                self.clear_bounds();
                local_damage.insert(self.set_hidden());
            } else {
                local_damage.insert(self.clear_hidden());
            }
            let box_style = style.get_box();
            let clips_children = box_style.overflow_x != ComputedOverflow::Visible ||
                box_style.overflow_y != ComputedOverflow::Visible ||
                (dom_element.local_name() == &local_name!("select") &&
                    self.role() == Role::ListBox);
            local_damage.insert(self.set_or_clear_flag(
                Some(clips_children),
                self.accesskit_node.clips_children(),
                accesskit::Node::set_clips_children,
                accesskit::Node::clear_clips_children,
            ));
            if dom_element.local_name() == &local_name!("select") &&
                self.role() != Role::ListBox
            {
                self.clear_scroll_metadata();
            }
            local_damage.insert(self.update_modal_from_dom_element(&dom_element));
            let spatial_transforms = spatial_transforms_for_dom_node(dom_node, context);
            tree.update_sticky_node_membership(
                self.id,
                spatial_transforms.sticky_owner_fragment_id,
            );
            self.set_owned_spatial_transforms(spatial_transforms);
        } else if dom_node.is_text_node() {
            let rendered_text = dom_node.layout_data().and_then(|layout_data| {
                layout_data.rendered_text(RangeAny::new(None, None))
            });
            let bounds = process_box_area_request(
                context.layout_thread,
                context.stacking_context_tree,
                *dom_node,
                BoxAreaType::Border,
                BoxAreaInclusion::Inlines,
            )
            .map(au_rect_to_accesskit_rect);
            let has_rendered_bounds = bounds
                .as_ref()
                .is_some_and(|bounds| bounds.width() > 0.0 && bounds.height() > 0.0);
            let is_whitespace_only = dom_node.text_content().trim().is_empty();

            let exposed_text = if dom_node.is_in_ua_widget() {
                Some(rendered_text.clone().unwrap_or_default())
            } else if let Some(ref rendered_text) = rendered_text &&
                (!rendered_text.trim().is_empty() ||
                    (is_whitespace_only && !rendered_text.is_empty() && has_rendered_bounds))
            {
                Some(rendered_text.clone())
            } else if is_whitespace_only && has_rendered_bounds {
                // White-space collapsing can remove the characters from the transformed text run
                // while leaving a rendered inline box between two siblings. That box is exactly
                // one significant space for accessibility purposes.
                Some(" ".to_owned())
            } else {
                None
            };

            if let Some(ref exposed_text) = exposed_text {
                trace!("node text content = {exposed_text:?}");
                local_damage.insert(self.set_value(exposed_text.as_str()));
                local_damage.insert(self.set_text_segmentation_for_text(exposed_text.as_str()));
                local_damage.insert(self.clear_hidden());
            } else {
                local_damage.insert(self.set_text_segmentation_for_text(""));
                local_damage.insert(self.set_hidden());
            };

            local_damage.insert(self.update_text_attributes_from_dom_node(dom_node));
            local_damage.insert(self.update_character_geometry_from_layout(
                dom_node,
                exposed_text.as_deref().unwrap_or(""),
                context,
            ));

            match bounds {
                Some(bounds) => self.set_bounds(bounds),
                None => self.clear_bounds(),
            }

            return local_damage;
        }

        if self.is_hidden() {
            return local_damage;
        }

        update.counters.nodes_updated_bounds += 1;

        // Border box without transforms. Bounds are in CSS pixels, relative to the document origin;
        // scroll containers set translations on their child nodes, and the embedder's graft node
        // carries the transform that composes them into AccessKit's coordinate space (see the
        // "Coordinates" section of
        // <https://docs.rs/accesskit/latest/accesskit/struct.Node.html>).
        // TODO(#47166): This doesn't take any CSS transforms into account.
        let delegates_rendering = matches!(
            dom_node.rendering_type(),
            NodeRenderingType::DelegatesRendering
        );
        let mut bounds = if delegates_rendering {
            None
        } else {
            process_box_area_request(
                context.layout_thread,
                context.stacking_context_tree,
                *dom_node,
                BoxAreaType::Border,
                BoxAreaInclusion::Inlines,
            )
            .map(au_rect_to_accesskit_rect)
        };
        if delegates_rendering {
            // The shared query recursively unions direct descendant boxes, but generated
            // pseudo-element fragments are not DOM children and ordinary element border
            // boxes do not necessarily contain out-of-flow descendants. Walk the flattened
            // subtree once and union all rendered descendant geometry explicitly.
            union_rendered_descendant_bounds_in_subtree(dom_node, context, &mut bounds);
        }
        if let Some(dom_element) = dom_node.as_element() {
            local_damage.insert(
                self.update_embedded_object_character_geometry(&dom_element, bounds),
            );
        }

        // Nodes without rendered geometry, including `display: none` content, get their
        // bounds cleared. `display: contents` geometry is the descendant union computed above.
        match bounds {
            Some(bounds) => self.set_bounds(bounds),
            None => self.clear_bounds(),
        }
        local_damage.insert(self.update_empty_editable_text_run_geometry(dom_node, context));
        local_damage
    }

    /// Represent an embedded object as one rendered character in its own inline direction.
    fn update_embedded_object_character_geometry(
        &mut self,
        dom_element: &ServoLayoutElement<'_>,
        bounds: Option<accesskit::Rect>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        if self.accesskit_node.is_embedded_object_text_unit() != Some(true) {
            if self.accesskit_node.character_positions().is_some() {
                self.accesskit_node.clear_character_positions();
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
            if self.accesskit_node.character_widths().is_some() {
                self.accesskit_node.clear_character_widths();
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
            return local_damage;
        }

        let data = dom_element.element_data();
        let style = data.styles.primary();
        let direction = if style.writing_mode.is_vertical() {
            if style.writing_mode.is_inline_tb() {
                accesskit::TextDirection::TopToBottom
            } else {
                accesskit::TextDirection::BottomToTop
            }
        } else if style.writing_mode.is_bidi_ltr() {
            accesskit::TextDirection::LeftToRight
        } else {
            accesskit::TextDirection::RightToLeft
        };
        if self.accesskit_node.text_direction() != Some(direction) {
            self.accesskit_node.set_text_direction(direction);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        if let Some(bounds) = bounds {
            let extent = if style.writing_mode.is_vertical() {
                bounds.height()
            } else {
                bounds.width()
            } as f32;
            if self.accesskit_node.character_positions() != Some(&[0.0][..]) {
                self.accesskit_node.set_character_positions(vec![0.0]);
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
            if self.accesskit_node.character_widths() != Some(&[extent][..]) {
                self.accesskit_node.set_character_widths(vec![extent]);
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
        } else {
            if self.accesskit_node.character_positions().is_some() {
                self.accesskit_node.clear_character_positions();
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
            if self.accesskit_node.character_widths().is_some() {
                self.accesskit_node.clear_character_widths();
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
        }
        local_damage
    }

    /// Update optional per-character positions and widths for simple horizontal text.
    fn update_character_geometry_from_layout(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
        rendered_text: &str,
        context: &AccessibilityContext,
    ) -> LocalAccessibilityDamage {
        let geometry = process_text_character_geometry_request(
            context.layout_thread,
            *dom_node,
            rendered_text,
        );
        let mut local_damage = LocalAccessibilityDamage::empty();
        match geometry {
            Some(geometry) => {
                if self.accesskit_node.character_positions() != Some(&geometry.positions[..]) {
                    self.accesskit_node
                        .set_character_positions(geometry.positions.clone());
                    self.dirty_state |= DirtyState::Updated;
                    local_damage.insert(LocalAccessibilityDamage::StateChanged);
                }
                if self.accesskit_node.character_widths() != Some(&geometry.widths[..]) {
                    self.accesskit_node.set_character_widths(geometry.widths);
                    self.dirty_state |= DirtyState::Updated;
                    local_damage.insert(LocalAccessibilityDamage::StateChanged);
                }
            },
            None => {
                if self.accesskit_node.character_positions().is_some() {
                    self.accesskit_node.clear_character_positions();
                    self.dirty_state |= DirtyState::Updated;
                    local_damage.insert(LocalAccessibilityDamage::StateChanged);
                }
                if self.accesskit_node.character_widths().is_some() {
                    self.accesskit_node.clear_character_widths();
                    self.dirty_state |= DirtyState::Updated;
                    local_damage.insert(LocalAccessibilityDamage::StateChanged);
                }
            },
        }
        local_damage
    }

    /// Keep the synthetic empty editable text run aligned with the host's insertion point.
    fn update_empty_editable_text_run_geometry(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
        context: &AccessibilityContext,
    ) -> LocalAccessibilityDamage {
        let Some(synthetic_id) = self.empty_editable_text_run else {
            return LocalAccessibilityDamage::empty();
        };
        let Some(synthetic_ref) = self
            .child_nodes
            .iter()
            .find(|child| child.borrow().id() == synthetic_id)
        else {
            return LocalAccessibilityDamage::empty();
        };
        let mut synthetic = synthetic_ref.borrow_mut();
        let old_bounds = synthetic.bounds();
        match empty_editable_insertion_bounds(dom_node, context) {
            Some(bounds) => synthetic.set_bounds(bounds),
            None => synthetic.clear_bounds(),
        }
        if synthetic.bounds() == old_bounds {
            LocalAccessibilityDamage::empty()
        } else {
            self.dirty_state |= DirtyState::DescendantHasDamage;
            LocalAccessibilityDamage::StateChanged
        }
    }

    /// Update the element's own definitive `contenteditable` state. Inherited
    /// editability is intentionally resolved by consumers while walking the
    /// accessibility tree, so descendants do not become stale when an ancestor
    /// attribute changes without descendant damage.
    fn update_contenteditable_from_dom_node(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
    ) -> LocalAccessibilityDamage {
        let content_editable = dom_node
            .as_element()
            .and_then(|element| contenteditable_state(&element));
        self.set_or_clear_bool_state(
            content_editable,
            self.accesskit_node.is_content_editable(),
            accesskit::Node::set_content_editable,
            accesskit::Node::clear_content_editable,
        )
    }

    /// Update font attributes for text nodes from their flat-tree parent's computed style.
    #[expect(unsafe_code)]
    fn update_text_attributes_from_dom_node(
        &mut self,
        dom_node: &ServoLayoutNode<'_>,
    ) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        let element = unsafe { dom_node.dangerous_flat_tree_parent() }.and_then(|parent| parent.as_element());
        let Some(element) = element else {
            return local_damage;
        };
        if element.style_data().is_none() {
            return local_damage;
        }
        let data = element.element_data();
        let style = data.styles.primary();
        let font = style.clone_font();
        let font_size = font.font_size.computed_size().px();
        if self.accesskit_node.font_size() != Some(font_size) {
            self.accesskit_node.set_font_size(font_size);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let font_weight = font.font_weight.value();
        if self.accesskit_node.font_weight() != Some(font_weight) {
            self.accesskit_node.set_font_weight(font_weight);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let vertical_offset = match style.get_baseline_shift() {
            BaselineShift::Keyword(BaselineShiftKeyword::Sub) => {
                Some(accesskit::VerticalOffset::Subscript)
            },
            BaselineShift::Keyword(BaselineShiftKeyword::Super) => {
                Some(accesskit::VerticalOffset::Superscript)
            },
            _ => None,
        };
        if self.accesskit_node.vertical_offset() != vertical_offset {
            match vertical_offset {
                Some(offset) => self.accesskit_node.set_vertical_offset(offset),
                None => self.accesskit_node.clear_vertical_offset(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let foreground_color = accesskit_color(*style.get_color());
        if self.accesskit_node.foreground_color() != Some(foreground_color) {
            self.accesskit_node.set_foreground_color(foreground_color);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let background_color = style.resolve_color(&style.get_background().background_color);
        let background_color = (background_color.alpha > 0.0).then(|| accesskit_color(background_color));
        if self.accesskit_node.background_color() != background_color {
            match background_color {
                Some(color) => self.accesskit_node.set_background_color(color),
                None => self.accesskit_node.clear_background_color(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let propagated_decoration = |kind| {
            let mut current_node = unsafe { dom_node.dangerous_flat_tree_parent() };
            while let Some(node) = current_node {
                let Some(element) = node.as_element() else {
                    current_node = unsafe { node.dangerous_flat_tree_parent() };
                    continue;
                };
                if element.style_data().is_none() {
                    current_node = unsafe { node.dangerous_flat_tree_parent() };
                    continue;
                }
                let data = element.element_data();
                let style = data.styles.primary();
                if style.get_text_decoration_line().intersects(kind) {
                    return Some(accesskit_text_decoration(
                        style.slow_clone_text_decoration_style(),
                        style.resolve_color(style.get_text_decoration_color()),
                    ));
                }
                // Text decorations propagate through inline descendants, but not
                // into the contents of atomic inline-level boxes such as inline-blocks.
                if style.is_atomic_inline_level(FragmentFlags::empty()) {
                    return None;
                }
                current_node = unsafe { node.dangerous_flat_tree_parent() };
            }
            None
        };
        let underline = propagated_decoration(TextDecorationLine::UNDERLINE);
        if self.accesskit_node.underline() != underline {
            match underline {
                Some(underline) => self.accesskit_node.set_underline(underline),
                None => self.accesskit_node.clear_underline(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        let strikethrough = propagated_decoration(TextDecorationLine::LINE_THROUGH);
        if self.accesskit_node.strikethrough() != strikethrough {
            match strikethrough {
                Some(strikethrough) => self.accesskit_node.set_strikethrough(strikethrough),
                None => self.accesskit_node.clear_strikethrough(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        if let Some(family) = font.font_family.families.iter().next() {
            let family = match family {
                SingleFontFamily::FamilyName(name) => name.name.to_string(),
                SingleFontFamily::Generic(generic) => generic.to_css_string(),
            };
            if self.accesskit_node.font_family() != Some(family.as_str()) {
                self.accesskit_node.set_font_family(family);
                self.dirty_state |= DirtyState::Updated;
                local_damage.insert(LocalAccessibilityDamage::StateChanged);
            }
        }

        let overline = propagated_decoration(TextDecorationLine::OVERLINE);
        if self.accesskit_node.overline() != overline {
            match overline {
                Some(overline) => self.accesskit_node.set_overline(overline),
                None => self.accesskit_node.clear_overline(),
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let text_direction = if style.writing_mode.is_vertical() {
            if style.writing_mode.is_inline_tb() {
                accesskit::TextDirection::TopToBottom
            } else {
                accesskit::TextDirection::BottomToTop
            }
        } else if style.writing_mode.is_bidi_ltr() {
            accesskit::TextDirection::LeftToRight
        } else {
            accesskit::TextDirection::RightToLeft
        };
        if self.accesskit_node.text_direction() != Some(text_direction) {
            self.accesskit_node.set_text_direction(text_direction);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let text_align = match style.get_inherited_text().get_text_align() {
            TextAlignKeyword::Center | TextAlignKeyword::MozCenter => accesskit::TextAlign::Center,
            TextAlignKeyword::Justify => accesskit::TextAlign::Justify,
            TextAlignKeyword::Left | TextAlignKeyword::MozLeft => accesskit::TextAlign::Left,
            TextAlignKeyword::Right | TextAlignKeyword::MozRight => accesskit::TextAlign::Right,
            TextAlignKeyword::Start if style.writing_mode.line_left_is_inline_start() => {
                accesskit::TextAlign::Left
            },
            TextAlignKeyword::Start => accesskit::TextAlign::Right,
            TextAlignKeyword::End if style.writing_mode.line_left_is_inline_start() => {
                accesskit::TextAlign::Right
            },
            TextAlignKeyword::End => accesskit::TextAlign::Left,
        };
        if self.accesskit_node.text_align() != Some(text_align) {
            self.accesskit_node.set_text_align(text_align);
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        let italic = font.font_style != style::font_face::FontStyle::NORMAL;
        if italic != self.accesskit_node.is_italic() {
            if italic {
                self.accesskit_node.set_italic();
            } else {
                self.accesskit_node.clear_italic();
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        local_damage
    }

    /// Update this node's properties based on changes already made to the accessibility tree.
    /// For example, if there were nodes added or removed in its subtree, its computed text may have
    /// changed, so that will be recomputed here.
    /// If any changes are made, add this node to the given [`AccessibilityUpdate`].
    fn update_node_local(
        &mut self,
        local_damage: LocalAccessibilityDamage,
        update: &mut AccessibilityUpdate,
    ) -> LocalAccessibilityDamage {
        let mut new_damage = LocalAccessibilityDamage::empty();
        if local_damage.is_empty() {
            return new_damage;
        }

        update.counters.nodes_updated_from_tree += 1;

        let subtree_or_role_changed = local_damage.contains(LocalAccessibilityDamage::SubtreeChanged) ||
            local_damage.contains(LocalAccessibilityDamage::RoleChanged) ||
            local_damage.contains(LocalAccessibilityDamage::LabelCleared);
        let name_source_or_subtree_changed =
            local_damage.contains(LocalAccessibilityDamage::SubtreeChanged) ||
            local_damage.contains(LocalAccessibilityDamage::RoleChanged) ||
            local_damage.contains(LocalAccessibilityDamage::TextChanged);
        if !self.uses_explicit_or_attribute_name && name_source_or_subtree_changed {
            if self.role() == Role::Group {
                let legend_name = self.children().find_map(|child| {
                    let child = child.borrow();
                    (child.role() == Role::Legend)
                        .then(|| child.label().map(str::to_owned))
                        .flatten()
                });
                new_damage.insert(self.set_or_clear_label(legend_name.as_deref()));
            } else if let Some(text) = self.label_from_descendants() {
                new_damage.insert(self.set_label(text.as_str()));
            } else {
                new_damage.insert(self.clear_label());
            }
        }

        if matches!(
            self.role(),
            Role::TextInput | Role::MultilineTextInput | Role::PasswordInput
        ) {
            new_damage.insert(self.update_text_selection_from_children());
        }
        if self.accesskit_node.is_content_editable() == Some(true) {
            new_damage.insert(self.update_contenteditable_selection_from_children());
        }

        new_damage
    }

    fn update_text_selection_from_children(&mut self) -> LocalAccessibilityDamage {
        let Some(range) = self.text_control_selection else {
            return self.set_or_clear_text_selection(None);
        };
        let control_text = self.accesskit_node.value().unwrap_or_default().to_owned();
        let Some(text_run_id) = self.text_run_with_value(&control_text) else {
            return self.set_or_clear_text_selection(None);
        };

        let total_chars = Utf32CodeUnits::length_of(AssumeUnder4GB, &control_text);
        let start = range.start().unwrap_or(Utf32CodeUnits(0));
        let end = range.end().unwrap_or(total_chars);
        let anchor_index = utf32_offset_to_grapheme_index(&control_text, start);
        let focus_index = utf32_offset_to_grapheme_index(&control_text, end);
        self.set_or_clear_text_selection(Some(TextSelection {
            anchor: TextPosition {
                node: text_run_id,
                character_index: anchor_index,
            },
            focus: TextPosition {
                node: text_run_id,
                character_index: focus_index,
            },
        }))
    }

    /// Find the single text run matching the control value. Placeholder display can hide
    /// the empty editor visually, but it remains the logical editing text target.
    fn text_run_with_value(&self, value: &str) -> Option<NodeId> {
        let mut found = None;
        let mut children = VecDeque::from_iter(self.children().cloned());
        while let Some(child) = children.pop_front() {
            let child = child.borrow();
            if child.role() == Role::TextRun && child.accesskit_node.value() == Some(value) {
                if found.is_some() {
                    return None;
                }
                found = Some(child.id);
                continue;
            }
            for node in child.children().rev() {
                children.push_front(node.clone());
            }
        }
        found
    }


    fn update_contenteditable_selection_from_children(&mut self) -> LocalAccessibilityDamage {
        let Some(selection) = self.contenteditable_selection else {
            return self.set_or_clear_text_selection(None);
        };
        let Some(start) = self.contenteditable_text_position(selection.start) else {
            return self.set_or_clear_text_selection(None);
        };
        let Some(end) = self.contenteditable_text_position(selection.end) else {
            return self.set_or_clear_text_selection(None);
        };
        let (anchor, focus) = if selection.backward {
            (end, start)
        } else {
            (start, end)
        };
        self.set_or_clear_text_selection(Some(TextSelection { anchor, focus }))
    }

    fn contenteditable_text_position(
        &self,
        endpoint: AccessibilityDocumentSelectionEndpoint,
    ) -> Option<TextPosition> {
        if self.opaque_node == Some(endpoint.node) &&
            endpoint.offset == Utf32CodeUnits(0) &&
            let Some(node) = self.empty_editable_text_run
        {
            return Some(TextPosition {
                node,
                character_index: 0,
            });
        }
        let (node, text) = self.text_run_for_opaque(endpoint.node)?;
        let character_index = utf32_offset_to_grapheme_index(&text, endpoint.offset);
        Some(TextPosition {
            node,
            character_index,
        })
    }

    fn text_run_for_opaque(&self, opaque: OpaqueNode) -> Option<(NodeId, String)> {
        let mut children = VecDeque::from_iter(self.children().cloned());
        while let Some(child) = children.pop_front() {
            let child = child.borrow();
            if child.opaque_node == Some(opaque) &&
                (child.role() == Role::TextRun ||
                    child.accesskit_node.is_embedded_object_text_unit() == Some(true))
            {
                return if child.accesskit_node.is_embedded_object_text_unit() == Some(true) {
                    Some((child.id, "\u{fffc}".to_owned()))
                } else {
                    child
                        .accesskit_node
                        .value()
                        .map(|value| (child.id, value.to_owned()))
                };
            }
            for node in child.children().rev() {
                children.push_front(node.clone());
            }
        }
        None
    }

    fn set_or_clear_text_selection(
        &mut self,
        selection: Option<TextSelection>,
    ) -> LocalAccessibilityDamage {
        if self.accesskit_node.text_selection().copied() == selection {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(selection) = selection {
            self.accesskit_node.set_text_selection(selection);
        } else {
            self.accesskit_node.clear_text_selection();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn label_from_descendants(&self) -> Option<String> {
        if !NAME_FROM_CONTENTS_ROLES.contains(&self.role()) ||
            self.flags.contains(Flags::GotNameFromAuthor)
        {
            return None;
        }

        let mut children = VecDeque::from_iter(self.children().cloned());
        let mut text = String::new();
        while let Some(child) = children.pop_front() {
            let child = child.borrow();
            if child.is_hidden() {
                continue;
            }
            match child.role() {
                Role::TextRun | Role::Label => {
                    if let Some(child_text) = child.value() {
                        text.push_str(child_text);
                    }
                },
                _ => {
                    for node in child.children().rev() {
                        children.push_front(node.clone());
                    }
                },
            }
        }
        Some(text.trim().to_owned())
    }

    pub(super) fn print(&self, print_tree: &mut PrintTree, tree: &AccessibilityTree) {
        let focused = if tree.focused_node_id() == Some(self.id) {
            "[focused] "
        } else {
            ""
        };
        let node_string = format!("{focused}{self:?}");

        if self.child_nodes.is_empty() {
            print_tree.add_item(node_string);
            return;
        }

        print_tree.new_level(node_string);

        for child in self.children() {
            child.borrow().print(print_tree, tree);
        }
        print_tree.end_level();
    }

    pub(super) fn clone_accesskit_node(&self) -> accesskit::Node {
        self.accesskit_node.clone()
    }

    pub(super) fn id(&self) -> NodeId {
        self.id
    }

    pub(super) fn opaque_node(&self) -> Option<OpaqueNode> {
        self.opaque_node
    }

    pub(super) fn dirty_state(&self) -> DirtyState {
        self.dirty_state
    }

    pub(super) fn add_dirty_state(&mut self, state: DirtyState) {
        self.dirty_state |= state;
    }

    pub(super) fn remove_dirty_state(&mut self, state: DirtyState) {
        self.dirty_state -= state;
    }

    pub(super) fn parent(&self) -> Option<ArcRefCell<AccessibilityNode>> {
        self.parent_node.as_ref().and_then(|weak| weak.upgrade())
    }

    pub(super) fn children(
        &self,
    ) -> impl DoubleEndedIterator<Item = &ArcRefCell<AccessibilityNode>> {
        self.child_nodes.iter()
    }

    #[cfg(test)]
    pub(super) fn set_children_for_testing(
        &mut self,
        child_ids: Vec<NodeId>,
        child_nodes: Vec<ArcRefCell<AccessibilityNode>>,
    ) {
        self.accesskit_node.set_children(child_ids);
        self.child_nodes = child_nodes;
    }

    pub(super) fn ancestors(&self) -> impl Iterator<Item = ArcRefCell<AccessibilityNode>> {
        AccessibilityNodeIterator::new(self.parent(), |node| node.parent_node.clone()?.upgrade())
    }

    pub(super) fn child_ids(&self) -> &[NodeId] {
        self.accesskit_node.children()
    }

    fn clear_scroll_metadata(&mut self) {
        let mut changed = false;
        if self.accesskit_node.scroll_x().is_some() {
            self.accesskit_node.clear_scroll_x();
            changed = true;
        }
        if self.accesskit_node.scroll_x_min().is_some() {
            self.accesskit_node.clear_scroll_x_min();
            changed = true;
        }
        if self.accesskit_node.scroll_x_max().is_some() {
            self.accesskit_node.clear_scroll_x_max();
            changed = true;
        }
        if self.accesskit_node.scroll_y().is_some() {
            self.accesskit_node.clear_scroll_y();
            changed = true;
        }
        if self.accesskit_node.scroll_y_min().is_some() {
            self.accesskit_node.clear_scroll_y_min();
            changed = true;
        }
        if self.accesskit_node.scroll_y_max().is_some() {
            self.accesskit_node.clear_scroll_y_max();
            changed = true;
        }
        if changed {
            self.dirty_state |= DirtyState::Updated;
        }
    }

    fn update_scroll_metadata(
        &mut self,
        offset: LayoutVector2D,
        scroll_range: Option<(LayoutVector2D, LayoutVector2D)>,
    ) -> bool {
        let scroll_x = offset.x.to_f64().unwrap_or(0.0);
        let scroll_y = offset.y.to_f64().unwrap_or(0.0);
        let mut scroll_state_changed = false;
        if self.accesskit_node.scroll_x() != Some(scroll_x) {
            self.accesskit_node.set_scroll_x(scroll_x);
            scroll_state_changed = true;
        }
        if self.accesskit_node.scroll_y() != Some(scroll_y) {
            self.accesskit_node.set_scroll_y(scroll_y);
            scroll_state_changed = true;
        }
        if let Some((minimum, maximum)) = scroll_range {
            let scroll_x_min = minimum.x.to_f64().unwrap_or(0.0);
            let scroll_y_min = minimum.y.to_f64().unwrap_or(0.0);
            let scroll_x_max = maximum.x.to_f64().unwrap_or(0.0);
            let scroll_y_max = maximum.y.to_f64().unwrap_or(0.0);
            if self.accesskit_node.scroll_x_min() != Some(scroll_x_min) {
                self.accesskit_node.set_scroll_x_min(scroll_x_min);
                scroll_state_changed = true;
            }
            if self.accesskit_node.scroll_y_min() != Some(scroll_y_min) {
                self.accesskit_node.set_scroll_y_min(scroll_y_min);
                scroll_state_changed = true;
            }
            if self.accesskit_node.scroll_x_max() != Some(scroll_x_max) {
                self.accesskit_node.set_scroll_x_max(scroll_x_max);
                scroll_state_changed = true;
            }
            if self.accesskit_node.scroll_y_max() != Some(scroll_y_max) {
                self.accesskit_node.set_scroll_y_max(scroll_y_max);
                scroll_state_changed = true;
            }
        }
        scroll_state_changed
    }

    pub(super) fn set_scroll_metadata(
        &mut self,
        offset: LayoutVector2D,
        scroll_range: Option<(LayoutVector2D, LayoutVector2D)>,
        update: &mut AccessibilityUpdate,
    ) {
        if self.update_scroll_metadata(offset, scroll_range) {
            self.dirty_state |= DirtyState::Updated;
            update.add(self);
        }
    }

    pub(super) fn set_scroll_offset(
        &mut self,
        offset: LayoutVector2D,
        scroll_range: Option<(LayoutVector2D, LayoutVector2D)>,
        update: &mut AccessibilityUpdate,
    ) {
        self.scroll_offset = Some(offset);
        self.scroll_range = scroll_range;
        if self.update_scroll_metadata(offset, scroll_range) {
            self.dirty_state |= DirtyState::Updated;
            update.add(self);
        }
        let transform = scroll_offset_to_affine(offset);
        for child in self.children() {
            let mut child = child.borrow_mut();
            if child.is_hidden() {
                continue;
            }
            child.inherited_scroll_transform = Some(transform);
            child.update_combined_transform();
            if child.dirty_state.updated() {
                update.add(&mut child);
            }
        }
    }

    pub(super) fn is_native_select_element(&self) -> bool {
        self.html_tag() == Some("select")
    }

    pub(super) fn is_internal_select_listbox_focused_option(&self) -> bool {
        self.internal_select_listbox_focused_option
    }

    pub(super) fn set_internal_active_descendant(&mut self, target: Option<NodeId>) -> bool {
        if self.accesskit_node.active_descendant() == target {
            return false;
        }
        match target {
            Some(target) => self.accesskit_node.set_active_descendant(target),
            None => self.accesskit_node.clear_active_descendant(),
        }
        true
    }

    pub(super) fn role(&self) -> Role {
        self.accesskit_node.role()
    }

    fn update_action_support(&mut self, action: Action, supported: bool) {
        if self.accesskit_node.supports_action(action) == supported {
            return;
        }
        if supported {
            self.accesskit_node.add_action(action);
        } else {
            self.accesskit_node.remove_action(action);
        }
        self.dirty_state |= DirtyState::Updated;
    }

    pub(super) fn set_role(&mut self, role: Role) -> LocalAccessibilityDamage {
        if role == self.accesskit_node.role() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_role(role);
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::RoleChanged
    }

    fn label(&self) -> Option<&str> {
        self.accesskit_node.label()
    }

    fn set_label(&mut self, label: &str) -> LocalAccessibilityDamage {
        if Some(label) == self.accesskit_node.label() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_label(label);
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::TextChanged
    }

    fn clear_label(&mut self) -> LocalAccessibilityDamage {
        if self.accesskit_node.label().is_none() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.clear_label();
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::TextChanged
    }

    fn set_or_clear_label(&mut self, label: Option<&str>) -> LocalAccessibilityDamage {
        match label {
            Some(label) => self.set_label(label),
            None => self.clear_label(),
        }
    }

    fn set_or_clear_placeholder(&mut self, placeholder: Option<&str>) -> LocalAccessibilityDamage {
        if placeholder == self.accesskit_node.placeholder() {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(placeholder) = placeholder {
            self.accesskit_node.set_placeholder(placeholder);
        } else {
            self.accesskit_node.clear_placeholder();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::TextChanged
    }

    fn set_or_clear_flag(
        &mut self,
        value: Option<bool>,
        current: bool,
        set: fn(&mut accesskit::Node),
        clear: fn(&mut accesskit::Node),
    ) -> LocalAccessibilityDamage {
        let enabled = value.unwrap_or(false);
        if current == enabled {
            return LocalAccessibilityDamage::empty();
        }
        if enabled {
            set(&mut self.accesskit_node);
        } else {
            clear(&mut self.accesskit_node);
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_level(&mut self, level: Option<usize>) -> LocalAccessibilityDamage {
        if self.accesskit_node.level() == level {
            return LocalAccessibilityDamage::empty();
        }
        match level {
            Some(level) => self.accesskit_node.set_level(level),
            None => self.accesskit_node.clear_level(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_bool_state(
        &mut self,
        value: Option<bool>,
        current: Option<bool>,
        set: fn(&mut accesskit::Node, bool),
        clear: fn(&mut accesskit::Node),
    ) -> LocalAccessibilityDamage {
        if current == value {
            return LocalAccessibilityDamage::empty();
        }
        match value {
            Some(value) => set(&mut self.accesskit_node, value),
            None => clear(&mut self.accesskit_node),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_selected(&mut self, selected: Option<bool>) -> LocalAccessibilityDamage {
        if self.accesskit_node.is_selected() == selected {
            return LocalAccessibilityDamage::empty();
        }
        match selected {
            Some(selected) => self.accesskit_node.set_selected(selected),
            None => self.accesskit_node.clear_selected(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_live(&mut self, live: Option<Live>) -> LocalAccessibilityDamage {
        if self.accesskit_node.live() == live {
            return LocalAccessibilityDamage::empty();
        }
        match live {
            Some(live) => self.accesskit_node.set_live(live),
            None => self.accesskit_node.clear_live(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_expanded(&mut self, expanded: Option<bool>) -> LocalAccessibilityDamage {
        if self.accesskit_node.is_expanded() == expanded {
            return LocalAccessibilityDamage::empty();
        }
        match expanded {
            Some(expanded) => self.accesskit_node.set_expanded(expanded),
            None => self.accesskit_node.clear_expanded(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_toggled(&mut self, toggled: Option<Toggled>) -> LocalAccessibilityDamage {
        if self.accesskit_node.toggled() == toggled {
            return LocalAccessibilityDamage::empty();
        }
        match toggled {
            Some(toggled) => self.accesskit_node.set_toggled(toggled),
            None => self.accesskit_node.clear_toggled(),
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_toggled_state(&mut self, checked: bool) -> LocalAccessibilityDamage {
        let toggled = Toggled::from(checked);
        if self.accesskit_node.toggled() == Some(toggled) {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_toggled(toggled);
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_numeric_value(&mut self, value: Option<f64>) -> LocalAccessibilityDamage {
        if self.accesskit_node.numeric_value() == value {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(value) = value {
            self.accesskit_node.set_numeric_value(value);
        } else {
            self.accesskit_node.clear_numeric_value();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_min_numeric_value(&mut self, value: Option<f64>) -> LocalAccessibilityDamage {
        if self.accesskit_node.min_numeric_value() == value {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(value) = value {
            self.accesskit_node.set_min_numeric_value(value);
        } else {
            self.accesskit_node.clear_min_numeric_value();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_max_numeric_value(&mut self, value: Option<f64>) -> LocalAccessibilityDamage {
        if self.accesskit_node.max_numeric_value() == value {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(value) = value {
            self.accesskit_node.set_max_numeric_value(value);
        } else {
            self.accesskit_node.clear_max_numeric_value();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_orientation(
        &mut self,
        orientation: Option<Orientation>,
    ) -> LocalAccessibilityDamage {
        if self.accesskit_node.orientation() == orientation {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(orientation) = orientation {
            self.accesskit_node.set_orientation(orientation);
        } else {
            self.accesskit_node.clear_orientation();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_numeric_value_step(&mut self, value: Option<f64>) -> LocalAccessibilityDamage {
        if self.accesskit_node.numeric_value_step() == value {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(value) = value {
            self.accesskit_node.set_numeric_value_step(value);
        } else {
            self.accesskit_node.clear_numeric_value_step();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn clear_toggled_state(&mut self) -> LocalAccessibilityDamage {
        if self.accesskit_node.toggled().is_none() {
    pub(super) fn set_role(
        &mut self,
        aria_role: Option<Role>,
        implicit_role: Role,
    ) -> LocalAccessibilityDamage {
        let role = aria_role.unwrap_or(implicit_role);
        if role == self.accesskit_node.role() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.clear_toggled();
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_disabled(&mut self, disabled: bool) -> LocalAccessibilityDamage {
        if disabled == self.accesskit_node.is_disabled() {
            return LocalAccessibilityDamage::empty();
        }
        if disabled {
            self.accesskit_node.set_disabled();
        } else {
            self.accesskit_node.clear_disabled();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    fn set_name_from_author(&mut self, label: Option<&str>) -> LocalAccessibilityDamage {
        let Some(label) = label else {
            if !self.flags.contains(Flags::GotNameFromAuthor) {
                return LocalAccessibilityDamage::empty();
            }

            self.flags -= Flags::GotNameFromAuthor;
            let mut local_damage = self.clear_label();
            local_damage.insert(LocalAccessibilityDamage::LabelCleared);
            return local_damage;
        };
        self.flags |= Flags::GotNameFromAuthor;
        self.set_label(label)
    }

    fn set_name_from_contents(&mut self, label: Option<&str>) -> LocalAccessibilityDamage {
        if self.flags.contains(Flags::GotNameFromAuthor) {
            return LocalAccessibilityDamage::empty();
        }
        if let Some(label) = label {
            self.set_label(label)
        } else {
            self.clear_label()
        }
    }

    fn label(&self) -> Option<&str> {
        self.accesskit_node.label()
    }

    fn set_or_clear_required(&mut self, required: bool) -> LocalAccessibilityDamage {
        if required == self.accesskit_node.is_required() {
            return LocalAccessibilityDamage::empty();
        }
        if required {
            self.accesskit_node.set_required();
        } else {
            self.accesskit_node.clear_required();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_or_clear_read_only(&mut self, read_only: bool) -> LocalAccessibilityDamage {
        if read_only == self.accesskit_node.is_read_only() {
            return LocalAccessibilityDamage::empty();
        }
        if read_only {
            self.accesskit_node.set_read_only();
        } else {
            self.accesskit_node.clear_read_only();
        }
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn html_tag(&self) -> Option<&str> {
        self.accesskit_node.html_tag()
    }

    fn set_html_tag(&mut self, html_tag: &str) {
        if Some(html_tag) == self.accesskit_node.html_tag() {
            return;
        }
        self.accesskit_node.set_html_tag(html_tag);
        self.dirty_state |= DirtyState::Updated;
    }

    fn set_html_id(&mut self, html_id: &str) {
        if Some(html_id) == self.accesskit_node.html_id() {
            return;
        }
        self.accesskit_node.set_html_id(html_id);
        self.dirty_state |= DirtyState::Updated;
    }

    fn clear_html_id(&mut self) {
        if self.accesskit_node.html_id().is_none() {
            return;
        }
        self.accesskit_node.clear_html_id();
        self.dirty_state |= DirtyState::Updated;
    }

    fn value(&self) -> Option<&str> {
        self.accesskit_node.value()
    }

    fn update_embedded_object_text_unit(&mut self, enabled: bool) -> LocalAccessibilityDamage {
        let mut local_damage = LocalAccessibilityDamage::empty();
        let was_enabled = self.accesskit_node.is_embedded_object_text_unit() == Some(true);
        let enabled_state = enabled.then_some(true);
        if self.accesskit_node.is_embedded_object_text_unit() != enabled_state {
            if enabled {
                self.accesskit_node.set_embedded_object_text_unit(true);
            } else {
                self.accesskit_node.clear_embedded_object_text_unit();
            }
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }

        if enabled {
            local_damage.insert(self.set_text_segmentation_for_text("\u{fffc}"));
        } else if was_enabled &&
            (!self.accesskit_node.character_lengths().is_empty() ||
                !self.accesskit_node.word_starts().is_empty())
        {
            self.accesskit_node.clear_character_lengths();
            self.accesskit_node.clear_word_starts();
            self.dirty_state |= DirtyState::Updated;
            local_damage.insert(LocalAccessibilityDamage::StateChanged);
        }
        local_damage
    }

    fn set_text_segmentation_for_text(&mut self, text: &str) -> LocalAccessibilityDamage {
        let grapheme_boundaries: Vec<usize> = GraphemeClusterSegmenter::new()
            .segment_str(text)
            .collect();
        let mut lengths = Vec::new();
        for boundaries in grapheme_boundaries.windows(2) {
            let mut length = boundaries[1] - boundaries[0];
            while length > usize::from(u8::MAX) {
                lengths.push(u8::MAX);
                length -= usize::from(u8::MAX);
            }
            lengths.push(length as u8);
        }

        let grapheme_index = |byte_offset| {
            grapheme_boundaries
                .iter()
                .filter(|boundary| **boundary != 0 && **boundary <= byte_offset)
                .count()
        };
        let word_starts: Vec<u8> = WordSegmenter::new_auto(Default::default())
            .segment_str(text)
            .filter(|boundary| *boundary != 0 && *boundary < text.len())
            .filter(|boundary| {
                !text[*boundary..]
                    .chars()
                    .next()
                    .is_some_and(char::is_whitespace)
            })
            .map(grapheme_index)
            .filter_map(|index| u8::try_from(index).ok())
            .collect();

        if self.accesskit_node.character_lengths() == lengths &&
            self.accesskit_node.word_starts() == word_starts
        {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_character_lengths(lengths);
        self.accesskit_node.set_word_starts(word_starts);
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::StateChanged
    }

    fn set_value(&mut self, value: &str) -> LocalAccessibilityDamage {
        if Some(value) == self.accesskit_node.value() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_value(value);
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::TextChanged
    }

    fn clear_value(&mut self) -> LocalAccessibilityDamage {
        if self.accesskit_node.value().is_none() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.clear_value();
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::TextChanged
    }

    fn set_or_clear_value(&mut self, value: Option<&str>) -> LocalAccessibilityDamage {
        match value {
            Some(value) => self.set_value(value),
            None => self.clear_value(),
        }
    }

    fn is_hidden(&self) -> bool {
        self.accesskit_node.is_hidden()
    }

    fn set_hidden(&mut self) -> LocalAccessibilityDamage {
        if self.is_hidden() {
            return LocalAccessibilityDamage::empty();
        }
        self.accesskit_node.set_hidden();
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::VisibilityChanged
    }

    fn clear_hidden(&mut self) -> LocalAccessibilityDamage {
        if !self.is_hidden() {
            return LocalAccessibilityDamage::empty();
        }

        self.accesskit_node.clear_hidden();
        self.dirty_state |= DirtyState::Updated;
        LocalAccessibilityDamage::VisibilityChanged
    }

    fn bounds(&self) -> Option<accesskit::Rect> {
        self.accesskit_node.bounds()
    }

    fn set_bounds(&mut self, bounds: accesskit::Rect) {
        if Some(bounds) == self.accesskit_node.bounds() {
            return;
        }
        self.accesskit_node.set_bounds(bounds);
        self.dirty_state |= DirtyState::Updated;
    }

    fn clear_bounds(&mut self) {
        if self.accesskit_node.bounds().is_none() {
            return;
        }
        self.accesskit_node.clear_bounds();
        self.dirty_state |= DirtyState::Updated;
    }

    fn set_css_transform(&mut self, transform: Option<Affine>) {
        if self.css_transform == transform {
            return;
        }
        self.css_transform = transform;
        self.update_combined_transform();
    }

    fn set_owned_spatial_transforms(&mut self, transforms: OwnedSpatialTransforms) {
        self.set_css_transform(transforms.css_transform);
        self.set_sticky_transform(transforms.sticky_transform);
        self.sticky_owner_fragment_id = transforms.sticky_owner_fragment_id;
    }

    fn set_sticky_transform(&mut self, transform: Option<Affine>) {
        if self.sticky_transform == transform {
            return;
        }
        self.sticky_transform = transform;
        self.update_combined_transform();
    }

    pub(super) fn refresh_sticky_transform(&mut self, context: &AccessibilityContext) {
        let Some(owner_fragment_id) = self.sticky_owner_fragment_id else {
            return;
        };
        let scroll_tree = &context.stacking_context_tree.paint_info.scroll_tree;
        let transform = scroll_tree
            .sticky_node_id_for_owner(owner_fragment_id)
            .and_then(|spatial_tree_node_id| {
                local_sticky_transform(scroll_tree, spatial_tree_node_id)
            });
        self.set_sticky_transform(transform);
    }

    fn update_combined_transform(&mut self) {
        let owned_transform = match (self.css_transform, self.sticky_transform) {
            // Sticky compensation is a position adjustment in the element's containing
            // chain coordinate space. The element's own CSS transform applies first,
            // with sticky compensation composed outside it.
            (Some(css), Some(sticky)) => sticky * css,
            (Some(css), None) => css,
            (None, Some(sticky)) => sticky,
            (None, None) => Affine::IDENTITY,
        };
        let transform = match self.inherited_scroll_transform {
            Some(scroll) => scroll * owned_transform,
            None => owned_transform,
        };
        self.set_transform(transform);
    }

    fn set_transform(&mut self, transform: Affine) {
        if self.accesskit_node.transform() == Some(&transform) {
            return;
        }
        if transform == Affine::IDENTITY {
            self.clear_transform();
            return;
        }
        self.accesskit_node.set_transform(transform);
        self.dirty_state |= DirtyState::Updated;
    }

    fn clear_transform(&mut self) {
        if self.accesskit_node.transform().is_none() {
            return;
        }
        self.accesskit_node.clear_transform();
        self.dirty_state |= DirtyState::Updated;
    }

    #[expect(unused)]
    fn url(&self) -> Option<&str> {
        self.accesskit_node.url()
    }

    fn set_url(&mut self, url: &str) {
        if let Some(existing_url) = self.accesskit_node.url() &&
            existing_url == url
        {
            return;
        }
        self.accesskit_node.set_url(url);
        self.dirty_state |= DirtyState::Updated;
    }

    fn clear_url(&mut self) {
        if self.accesskit_node.url().is_none() {
            return;
        }
        self.accesskit_node.clear_url();
        self.dirty_state |= DirtyState::Updated;
    }

    fn set_level(&mut self, level: usize) {
        if self.accesskit_node.level() == Some(level) {
            return;
        }
        self.accesskit_node.set_level(level);
        self.dirty_state |= DirtyState::Updated;
    }

    fn clear_level(&mut self) {
        if self.accesskit_node.level().is_none() {
            return;
        }
        self.accesskit_node.clear_level();
        self.dirty_state |= DirtyState::Updated;
    }

    fn add_action(&mut self, action: accesskit::Action) {
        if self.accesskit_node.supports_action(action) {
            return;
        }
        self.accesskit_node.add_action(action);
        self.dirty_state |= DirtyState::Updated;
    }

    fn remove_action(&mut self, action: accesskit::Action) {
        if !self.accesskit_node.supports_action(action) {
            return;
        }
        self.accesskit_node.remove_action(action);
        self.dirty_state |= DirtyState::Updated;
    }

    pub(super) fn assert_integrity(&self, expected_parent: Option<WeakRefCell<AccessibilityNode>>) {
        debug_assert!(pref!(expensive_accessibility_test_assertions_enabled));

        if let Some(actual_parent) = &self.parent_node {
            let expected = expected_parent.expect("Actual parent but no expected parent");
            let expected = expected.upgrade().expect("Expected parent was dropped");
            let actual = actual_parent.upgrade().expect("Actual parent was dropped");
            assert!(actual.ptr_eq(&expected));
        } else {
            assert!(
                expected_parent.is_none(),
                "Expected parent but no actual parent"
            );
        }

        assert!(
            self.dirty_state.is_empty(),
            "{self:?} has dirty state {:?}",
            self.dirty_state
        );

        let children_ids: Vec<_> = self.children().map(|child| child.borrow().id).collect();
        assert_eq!(
            children_ids,
            self.child_ids(),
            "children() IDs didn't match child_ids() for {self:?}"
        );
    }
}

impl Debug for AccessibilityNode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_hidden() {
            write!(f, "[hidden] ")?;
        }
        write!(f, "{:?}: {:?}", self.id, self.role())?;

        let write_truncated = |f: &mut std::fmt::Formatter<'_>, value: &str| {
            let mut truncated = value.to_string();
            truncated.truncate(30);
            let ellipsis = if truncated.len() < value.len() {
                "…"
            } else {
                ""
            };
            let truncated = truncated.replace("\n", "↵");
            write!(f, "\"{truncated}{ellipsis}\"")
        };

        if let Some(value) = self.value() {
            write!(f, " ")?;
            write_truncated(f, value)?;
        }
        if let Some(html_tag) = self.html_tag() {
            write!(f, " (html_tag: {html_tag:?})")?;
        }
        if let Some(html_id) = self.accesskit_node.html_id() {
            write!(f, " (html_id: {html_id:?})")?;
        }
        if let Some(label) = self.label() {
            write!(f, "\nlabel: ")?;
            write_truncated(f, label)?;
        }
        if let Some(bounds) = self.bounds() {
            write!(f, "\nbounds: {bounds:?}")?;
        }
        if !self.child_ids().is_empty() {
            write!(f, "\nchildren: {:?}", self.child_ids())?;
        }
        Ok(())
    }
}

fn contenteditable_state(dom_element: &ServoLayoutElement<'_>) -> Option<bool> {
    let value = dom_element.attribute_as_str(&ns!(), &local_name!("contenteditable"))?;
    if value.is_empty() ||
        value.eq_ignore_ascii_case("true") ||
        value.eq_ignore_ascii_case("plaintext-only")
    {
        Some(true)
    } else if value.eq_ignore_ascii_case("false") {
        Some(false)
    } else {
        None
    }
}

/// <https://w3c.github.io/aria/#host_general_role>
fn role_from_role_attribute(dom_element: &ServoLayoutElement<'_>) -> Option<Role> {
    let role_attribute = dom_element.attribute(&ns!(), &local_name!("role"))?;
    let role = role_attribute
        .as_tokens()
        .iter()
        .filter_map(|role_name_in_attribute| SUPPORTED_ARIA_ROLES.get(role_name_in_attribute))
        .next()
        .and_then(|aria_role| ARIA_ROLE_TO_ACCESSKIT_ROLE.get(aria_role))
        .cloned()?;
    if role == Role::TextInput &&
        dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-multiline"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
    {
        return Some(Role::MultilineTextInput);
    }
    if role == Role::ComboBox {
        let editable_host = dom_element.local_name() == &local_name!("input") ||
            dom_element.local_name() == &local_name!("textarea") ||
            contenteditable_state(dom_element) == Some(true);
        return Some(if editable_host {
            Role::EditableComboBox
        } else {
            Role::ComboBox
        });
    }
    Some(role)
}

/// Whether the element can receive DOM focus. This intentionally follows the
/// focusable-area rules rather than click activation: ARIA roles alone do not
/// make elements focusable, while `tabindex` does.
fn element_is_accessibility_focusable(dom_element: &ServoLayoutElement<'_>) -> bool {
    let local_name = dom_element.local_name().to_ascii_lowercase();
    if dom_element.accessibility_is_disabled() {
        return false;
    }

    if dom_element
        .attribute_as_str(&ns!(), &local_name!("tabindex"))
        .and_then(|value| value.trim().parse::<i32>().ok())
        .is_some()
    {
        return true;
    }

    match local_name {
        local_name!("a") | local_name!("area") => dom_element
            .attribute(&ns!(), &local_name!("href"))
            .is_some(),
        local_name!("input") => {
            dom_element
                .attribute_as_str(&ns!(), &local_name!("type"))
                .unwrap_or("text")
                .trim()
                .to_ascii_lowercase() !=
                "hidden"
        },
        local_name!("button") |
        local_name!("select") |
        local_name!("textarea") |
        local_name!("iframe") |
        local_name!("dialog") => true,
        local_name!("summary") => dom_element
            .accessibility_native_disclosure_state()
            .is_some(),
        _ => {
            dom_element
                .attribute_as_str(&ns!(), &local_name!("draggable"))
                .is_some_and(|value| value.trim().eq_ignore_ascii_case("true")) ||
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("contenteditable"))
                    .is_some_and(|value| {
                        value.is_empty() ||
                            value.eq_ignore_ascii_case("true") ||
                            value.eq_ignore_ascii_case("plaintext-only")
                    })
        },
    }
}

/// Whether the element is disabled for accessibility exposure. This uses the
/// computed native disabled state, including inherited `<fieldset>` disablement,
/// and the separate `aria-disabled` semantic.
fn element_is_accessibility_disabled(dom_element: &ServoLayoutElement<'_>) -> bool {
    dom_element.accessibility_is_disabled() ||
        dom_element
            .attribute_as_str(&ns!(), &local_name!("aria-disabled"))
            .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"))
}

fn element_supports_click_activation(dom_element: &ServoLayoutElement<'_>) -> bool {
    let aria_disabled = dom_element
        .attribute_as_str(&ns!(), &local_name!("aria-disabled"))
        .is_some_and(|value| value.trim().eq_ignore_ascii_case("true"));
    if matches!(
        role_from_role_attribute(dom_element),
        Some(Role::Button | Role::CheckBox | Role::RadioButton | Role::Switch | Role::Tab | Role::ListBoxOption)
    ) {
        return !aria_disabled;
    }

    let local_name = dom_element.local_name().to_ascii_lowercase();
    if matches!(
        local_name,
        local_name!("button") | local_name!("input") | local_name!("select")
    ) {
        if local_name == local_name!("input") {
            let input_type = dom_element
                .attribute_as_str(&ns!(), &local_name!("type"))
                .unwrap_or("text")
                .to_ascii_lowercase();
            if !matches!(
                input_type.as_str(),
                "button" | "submit" | "reset" | "image" | "file" | "checkbox" | "radio"
            ) {
                return false;
            }
        }
        return !element_is_accessibility_disabled(dom_element);
    }
    local_name == local_name!("a") &&
        dom_element
            .attribute(&ns!(), &local_name!("href"))
            .is_some()
}

fn input_role(dom_element: &ServoLayoutElement<'_>) -> Role {
    let input_type = dom_element
        .attribute_as_str(&ns!(), &local_name!("type"))
        .unwrap_or("text")
        .to_ascii_lowercase();
    if dom_element.accessibility_datalist_combobox_target().is_some() {
        return Role::ComboBox;
    }
    match input_type.as_str() {
        "button" | "submit" | "reset" | "image" | "file" => Role::Button,
        "checkbox" => Role::CheckBox,
        "radio" => Role::RadioButton,
        "range" => Role::Slider,
        "search" => Role::SearchInput,
        "email" => Role::EmailInput,
        "url" => Role::UrlInput,
        "tel" => Role::PhoneNumberInput,
        "password" => Role::PasswordInput,
        "number" => Role::SpinButton,
        "date" => Role::DateInput,
        "datetime-local" => Role::DateTimeInput,
        "month" => Role::MonthInput,
        "week" => Role::WeekInput,
        "time" => Role::TimeInput,
        "color" => Role::ColorWell,
        _ => Role::TextInput,
    }
}

fn collect_accessibility_flat_tree_children<'dom>(
    dom_node: &ServoLayoutNode<'dom>,
    children: &mut Vec<ServoLayoutNode<'dom>>,
) {
    for child in dom_node.flat_tree_children() {
        // Text-control placeholders are host metadata, not editable value text.
        // Including their private shadow text run makes an empty control look
        // non-empty to AccessKit consumers and exposes the placeholder through
        // the AT-SPI Text interface instead of the placeholder attribute.
        if child
            .as_element()
            .is_some_and(|element| element.is_user_agent_placeholder_container())
        {
            continue;
        }
        if !child.is_in_ua_widget() || child.is_in_semantic_ua_widget() {
            children.push(child);
            continue;
        }
        // Preserve light DOM assigned through slots in user-agent widgets while
        // still hiding the private shadow nodes around those slots. Otherwise,
        // recurse through private elements so intentionally semantic descendants
        // (such as native listbox option rows) can be exposed without exposing
        // their anonymous containers.
        if child.as_element().is_some() {
            collect_accessibility_flat_tree_children(&child, children);
        }
    }
}

fn accessibility_flat_tree_children<'dom>(
    dom_node: &ServoLayoutNode<'dom>,
) -> Vec<ServoLayoutNode<'dom>> {
    let mut children = Vec::new();
    collect_accessibility_flat_tree_children(dom_node, &mut children);
    children
}

fn role_from_dom_node(dom_node: &ServoLayoutNode<'_>) -> Role {
    if let Some(dom_element) = dom_node.as_element() {
        role_from_role_attribute(&dom_element).unwrap_or_else(|| {
            let local_name = dom_element.local_name().to_ascii_lowercase();
            if local_name == local_name!("input") {
                return input_role(&dom_element);
            }
            if local_name == local_name!("textarea") {
                return Role::MultilineTextInput;
            }
            if local_name == local_name!("select") {
                let multiple = dom_element
                    .attribute(&ns!(), &local_name!("multiple"))
                    .is_some();
                let display_size = dom_element
                    .attribute_as_str(&ns!(), &local_name!("size"))
                    .and_then(|size| size.trim().parse::<u32>().ok())
                    .filter(|size| *size > 0)
                    .unwrap_or(1);
                return if multiple || display_size > 1 {
                    Role::ListBox
                } else {
                    Role::ComboBox
                };
            }
            if local_name == local_name!("section") {
                let has_author_name = [
                    local_name!("aria-label"),
                    local_name!("aria-labelledby"),
                ]
                .iter()
                .any(|name| {
                    dom_element
                        .attribute_as_str(&ns!(), name)
                        .is_some_and(|value| !value.trim().is_empty())
                });
                return if has_author_name {
                    Role::Region
                } else {
                    Role::GenericContainer
                };
            }
            if local_name == local_name!("th") {
                return if dom_element.accessibility_table_header_is_row() {
                    Role::RowHeader
                } else {
                    Role::ColumnHeader
                };
            }
            if local_name == local_name!("header") {
                return if dom_element.accessibility_is_in_sectioning_content() {
                    Role::SectionHeader
                } else {
                    Role::Banner
                };
            }
            if local_name == local_name!("footer") {
                return if dom_element.accessibility_is_in_sectioning_content() {
                    Role::SectionFooter
                } else {
                    Role::ContentInfo
                };
            }
            if local_name == local_name!("option") {
                return if dom_element.accessibility_option_has_list_context() {
                    Role::ListBoxOption
                } else {
                    Role::GenericContainer
                };
            }
            if local_name == local_name!("img") &&
                dom_element
                    .attribute_as_str(&ns!(), &local_name!("alt"))
                    .is_some_and(str::is_empty)
            {
                return Role::GenericContainer;
            }
            if local_name == local_name!("a") &&
                dom_element
                    .attribute(&ns!(), &local_name!("href"))
                    .is_none()
            {
                return Role::GenericContainer;
            }
            if contenteditable_state(&dom_element) == Some(true) {
                return Role::MultilineTextInput;
            }
            if local_name == local_name!("br") && dom_node.is_editable_or_editing_host() {
                return Role::TextRun;
            }
            *HTML_ELEMENT_ROLE_MAPPINGS
                .get(&local_name)
                .unwrap_or(&Role::GenericContainer)
        })
    } else if dom_node.type_id() == Some(LayoutNodeType::Text) {
        if dom_node.is_in_ua_widget() ||
            dom_node.is_editable_or_editing_host() ||
            dom_node.text_content().trim().is_empty()
        {
            Role::TextRun
        } else {
            Role::Label
        }
    } else {
        Role::GenericContainer
/// <https://www.w3.org/TR/wai-aria/#namecalculation>
/// > author: name comes from values provided by the author in explicit markup features such as the
/// > `aria-label` attribute, the `aria-labelledby` attribute, or the host language labeling
/// > mechanism, such as the `alt` or `title` attributes in HTML, with HTML `title` attribute having
/// > the lowest precedence for specifying a text alternative.
fn name_from_author(element: &ServoLayoutElement) -> Option<String> {
    // TODO(#50418): Handle recursive name computation; handle other name-from-author sources
    if let Some(aria_label) = element.attribute(&ns!(), &local_name!("aria-label")) {
        let aria_label = aria_label.to_string();
        // <https://www.w3.org/TR/accname/#mapping_additional_nd_te>
        // > C. [...] if the current node has an aria-label attribute whose value is not the empty
        // > string, nor, when trimmed of white space, is not the empty string:
        // > - [...] return the value of aria-label.
        if !aria_label.trim().is_empty() {
            return Some(aria_label);
        }
    }
    None
}

struct AccessibilityNodeIterator<I>
where
    I: Fn(&AccessibilityNode) -> Option<ArcRefCell<AccessibilityNode>>,
{
    next_value: Option<ArcRefCell<AccessibilityNode>>,
    next_fn: I,
}

impl<I> AccessibilityNodeIterator<I>
where
    I: Fn(&AccessibilityNode) -> Option<ArcRefCell<AccessibilityNode>>,
{
    fn new(next_value: Option<ArcRefCell<AccessibilityNode>>, next_fn: I) -> Self {
        AccessibilityNodeIterator {
            next_value,
            next_fn,
        }
    }
}

impl<I> Iterator for AccessibilityNodeIterator<I>
where
    I: Fn(&AccessibilityNode) -> Option<ArcRefCell<AccessibilityNode>>,
{
    type Item = ArcRefCell<AccessibilityNode>;

    fn next(&mut self) -> Option<Self::Item> {
        let next_value = self.next_value.take();
        self.next_value = next_value
            .as_ref()
            .and_then(|node| (self.next_fn)(&node.borrow()));
        next_value
    }
}

bitflags! {
    /// Damage which was caused by changes to the accessibility tree. These changes can cause other
    /// properties to need to be re-computed based on the updated values, either on the same node or
    /// on other nodes.
    #[must_use]
    #[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
    pub(super) struct LocalAccessibilityDamage: u16 {
        /// This node's children changed, and/or any node in its subtree changed.
        const SubtreeChanged = 1 << 0;
        /// This node's computed role changed.
        const RoleChanged = 1 << 1;
        /// This node's computed label or text value (for a text node) changed.
        const TextChanged = 1 << 2;
        /// This node's visibility changed.
        const VisibilityChanged = 1 << 3;
        /// This node's control state changed.
        const StateChanged = 1 << 4;
        /// This node's label was cleared by name from author, name from contents should be reset.
        const LabelCleared = 1 << 5;
    }
}

bitflags! {
    /// Flags tracking an [`AccessibilityNode`]'s dirty state during an update. All flags which are
    /// set during the update should be unset by the end of the update.
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub(super) struct DirtyState : u16 {
        /// At least one descendant of this node has unresolved damage from the DOM tree.
        const DescendantHasDamage = 1 << 0;
        /// This node has unresolved damage from the DOM tree.
        const HasDamage = 1 << 1;
        /// This node's data changed, but it hasn't yet been added to the [`AccessibilityUpdate`].
        const Updated = 1 << 2;
    }
}
impl DirtyState {
    pub(super) fn updated(&self) -> bool {
        self.contains(DirtyState::Updated)
    }

    pub(super) fn descendant_has_damage(&self) -> bool {
        self.contains(DirtyState::DescendantHasDamage)
    }

    pub(super) fn propagate_descendant_has_damage(&mut self, child_dirty_state: DirtyState) {
        if child_dirty_state.self_or_descendant_has_damage() {
            self.insert(DirtyState::DescendantHasDamage)
        }
    }

    pub(super) fn self_or_descendant_has_damage(&self) -> bool {
        self.intersects(DirtyState::HasDamage | DirtyState::DescendantHasDamage)
    }
}

bitflags! {
    /// Flags which may be used in this or future updates to compute serialized properties for a
    /// given [`AccessibilityNode`].
    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    struct Flags: u16 {
        /// Whether the label for this node was computed from an author-provided name (e.g.
        /// aria-label), indicating that the name should not be computed from descendant content.
        const GotNameFromAuthor = 1 << 0;
    }
}
static HTML_ELEMENT_ROLE_MAPPINGS: LazyLock<FxHashMap<LocalName, Role>> = LazyLock::new(|| {
    [
        (local_name!("a"), Role::Link),
        (local_name!("abbr"), Role::Abbr),
        (local_name!("address"), Role::Group),
        (local_name!("article"), Role::Article),
        (local_name!("abbr"), Role::Abbr),
        (local_name!("address"), Role::Group),
        (local_name!("audio"), Role::Audio),
        // TODO(#50403): role for <aside> depends on context.
        (local_name!("aside"), Role::Complementary),
        (local_name!("blockquote"), Role::Blockquote),
        (local_name!("body"), Role::RootWebArea),
        (local_name!("button"), Role::Button),
        (local_name!("canvas"), Role::Canvas),
        (local_name!("code"), Role::Code),
        (local_name!("caption"), Role::Caption),
        (local_name!("datalist"), Role::ListBox),
        (local_name!("dd"), Role::Definition),
        (local_name!("del"), Role::ContentDeletion),
        (local_name!("dfn"), Role::Term),
        (local_name!("details"), Role::Details),
        (local_name!("dialog"), Role::Dialog),
        (local_name!("dl"), Role::DescriptionList),
        (local_name!("dt"), Role::Term),
        (local_name!("figcaption"), Role::FigureCaption),
        (local_name!("figure"), Role::Figure),
        (local_name!("fieldset"), Role::Group),
        (local_name!("em"), Role::Emphasis),
        (local_name!("embed"), Role::PluginObject),
        // TODO(#50403): role for <footer> depends on context.
        (local_name!("footer"), Role::ContentInfo),
        (local_name!("form"), Role::Form),
        (local_name!("h1"), Role::Heading),
        (local_name!("h2"), Role::Heading),
        (local_name!("h3"), Role::Heading),
        (local_name!("h4"), Role::Heading),
        (local_name!("h5"), Role::Heading),
        (local_name!("h6"), Role::Heading),
        // TODO(#50403): role for <header> depends on context.
        // TODO(#50403): role for <header> depends on context.
        (local_name!("header"), Role::Banner),
        // NOTE(#50406): <hgroup> may affect role of descendant elements.
        (local_name!("hgroup"), Role::Group),
        (local_name!("hr"), Role::Splitter),
        (local_name!("iframe"), Role::Iframe),
        (local_name!("ins"), Role::ContentInsertion),
        (local_name!("meter"), Role::Meter),
        (local_name!("progress"), Role::ProgressIndicator),
        (local_name!("img"), Role::Image),
        (local_name!("kbd"), Role::Keyboard),
        (local_name!("legend"), Role::Legend),
        (local_name!("li"), Role::ListItem),
        (local_name!("main"), Role::Main),
        (local_name!("mark"), Role::Mark),
        (local_name!("menu"), Role::List),
        (local_name!("nav"), Role::Navigation),
        (local_name!("object"), Role::EmbeddedObject),
        (local_name!("ol"), Role::List),
        (local_name!("output"), Role::Status),
        (local_name!("rt"), Role::RubyAnnotation),
        (local_name!("ruby"), Role::Ruby),
        (local_name!("s"), Role::ContentDeletion),
        (local_name!("search"), Role::Search),
        (local_name!("strong"), Role::Strong),
        (local_name!("p"), Role::Paragraph),
        (local_name!("summary"), Role::DisclosureTriangle),
        (local_name!("svg"), Role::SvgRoot),
        (local_name!("table"), Role::Table),
        (local_name!("time"), Role::Time),
        (local_name!("tbody"), Role::RowGroup),
        (local_name!("td"), Role::Cell),
        (local_name!("tfoot"), Role::RowGroup),
        (local_name!("th"), Role::ColumnHeader),
        (local_name!("thead"), Role::RowGroup),
        (local_name!("tr"), Role::Row),
        (local_name!("ul"), Role::List),
        (local_name!("video"), Role::Video),
        (local_name!("s"), Role::ContentDeletion),
        // TODO(#50408): role for <section> depends on accessible name.
        (local_name!("section"), Role::Region),
        (local_name!("strong"), Role::Strong),
    ]
    .into_iter()
    .collect()
});

/// <https://w3c.github.io/aria/#namefromcontent>
static NAME_FROM_CONTENTS_ROLES: LazyLock<FxHashSet<Role>> = LazyLock::new(|| {
    [
        Role::Button,
        Role::Cell,
        Role::CheckBox,
        Role::ColumnHeader,
        Role::DisclosureTriangle,
        Role::DefaultButton,
        Role::GridCell,
        Role::Heading,
        Role::Legend,
        Role::Link,
        Role::ListBoxOption,
        Role::MenuItem,
        Role::MenuItemCheckBox,
        Role::MenuItemRadio,
        Role::RadioButton,
        Role::RowHeader,
        Role::Switch,
        Role::Tab,
        Role::TreeItem,
    ]
    .into_iter()
    .collect()
});
static NAME_FROM_CONTENTS_ROLES: LazyLock<FxHashSet<Role>> =
    LazyLock::new(|| [(Role::Heading), (Role::Link)].into_iter().collect());

/// <https://www.w3.org/TR/wai-aria/#namefromauthor>
static NAME_FROM_AUTHOR_ROLES: LazyLock<FxHashSet<Role>> = LazyLock::new(|| {
        (Role::Article),
        (Role::Banner),
        (Role::Blockquote),
        (Role::Complementary),
        (Role::ContentInfo),
        (Role::Definition),
        (Role::Group),
        (Role::Heading),
        (Role::Link),
        (Role::Main),
        (Role::Navigation),
        (Role::Region),
        (Role::Term),
        (Role::Time),
