/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use html5ever::local_name;
use js::context::JSContext;
use script_bindings::inheritance::Castable;
use script_bindings::root::DomRoot;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
use crate::dom::bindings::codegen::Bindings::TextTrackBinding::{TextTrackMethods, TextTrackMode};
use crate::dom::bindings::codegen::Bindings::VTTCueBinding::VTTCueMethods;
use crate::dom::element::Element;
use crate::dom::html::htmlmediaelement::HTMLMediaElement;
use crate::dom::html::htmlvideoelement::HTMLVideoElement;
use crate::dom::node::Node;
use crate::dom::node::node::NodeTraits;
use crate::dom::texttrack::TextTrack;
use crate::dom::webvtt::vttcue::VTTCue;

#[derive(PartialEq)]
pub(crate) enum ShouldResetRenderingControls {
    Yes,
    No,
}

/// <https://html.spec.whatwg.org/multipage/#rules-for-updating-the-text-track-rendering>
#[derive(Clone, Copy, JSTraceable, MallocSizeOf, PartialEq)]
pub(crate) enum RulesForUpdatingTheTextTrackRendering {
    /// <https://w3c.github.io/webvtt/#rules-for-updating-the-display-of-webvtt-text-tracks>
    WebVTT,
}

impl RulesForUpdatingTheTextTrackRendering {
    pub(crate) fn run(
        &self,
        cx: &mut JSContext,
        media_element: &HTMLMediaElement,
        text_tracks: Vec<DomRoot<TextTrack>>,
        _language: Option<DOMString>,
        reset: ShouldResetRenderingControls,
    ) {
        debug_assert!(*self == RulesForUpdatingTheTextTrackRendering::WebVTT);
        // https://w3c.github.io/webvtt/#rules-for-updating-the-display-of-webvtt-text-tracks
        // Step 2. Let video be the media element or other playback mechanism.
        if !media_element.is::<HTMLVideoElement>() {
            // Step 1. If the media element is an audio element,
            // or is another playback mechanism with no rendering area,
            // abort these steps.
            return;
        };

        // Step 3. Let output be an empty list of absolutely positioned CSS block boxes.
        // Step 4. If the user agent is exposing a user interface for video,
        // add to output one or more completely transparent positioned CSS block boxes
        // that cover the same region as the user interface.
        //
        // All of these are handled by modifying the DOM, which in turn will invalidate
        // the layout of the video element
        let cue_container = media_element.cue_container(cx);
        let cue_container = cue_container.upcast::<Node>();

        // Step 5. If the last time these rules were run,
        // the user agent was not exposing a user interface for video,
        // but now it is, optionally let reset be true.
        // Otherwise, let reset be false.
        //
        // Passed in as argument

        // Step 6. Let tracks be the subset of video’s list of text tracks
        // that have as their rules for updating the text track rendering
        // these rules for updating the display of WebVTT text tracks,
        // and whose text track mode is showing.
        let tracks: Vec<DomRoot<TextTrack>> = text_tracks
            .into_iter()
            .filter(|text_track| {
                let is_showing = text_track.Mode() == TextTrackMode::Showing;
                debug_assert!(
                    !is_showing ||
                        text_track
                            .rules_for_updating_the_text_track_rendering()
                            .is_some_and(
                                |rules| rules == RulesForUpdatingTheTextTrackRendering::WebVTT
                            ) ||
                        text_track.cues(cx.no_gc()).is_empty()
                );
                is_showing
            })
            .collect();

        // Step 7. Let cues be an empty list of text track cues.
        // Step 8. For each track track in tracks,
        // append to cues all the cues from track’s list of cues
        // that have their text track cue active flag set.
        //
        // Note we handle the active flag in the subsequent loop,
        // to avoid iterating multiple times through the list
        let cues: Vec<_> = tracks
            .iter()
            .flat_map(|track| track.cues(cx.no_gc()))
            .map(|cue| cue.as_rooted())
            .collect();

        let document = media_element.owner_document();

        for cue in cues {
            // Step 13. If reset is false, then, for each WebVTT cue cue in cues:
            // if cue’s text track cue display state has a set of CSS boxes, then:
            // > If cue’s WebVTT cue region is not null,
            // > add those boxes to that region’s box and remove cue from cues.
            // > Otherwise, add those boxes to output and remove cue from cues.
            //
            // This is written as a CSS spec, but it essentially means we should only
            // reset a cue if either the controls are added/removed (in which case
            // the size of the viewport has changed) or if the cue is no longer active.
            if let Some(current_display_state) = cue.display_state() {
                if reset == ShouldResetRenderingControls::No && cue.is_active() {
                    continue;
                }

                current_display_state.remove_self(cx);
                cue.set_display_state(None);
            }

            // Step 14. For each WebVTT cue cue in cues that has not yet
            // had corresponding CSS boxes added to output,
            // in text track cue order, run the following substeps:
            if !cue.is_active() {
                continue;
            }

            // Step 14.1. Let nodes be the list of WebVTT Node Objects obtained
            // by applying the WebVTT cue text parsing rules,
            // with the fallback language language if provided, to the cue’s cue text.
            let nodes = cue
                .downcast::<VTTCue>()
                .expect("Can only have WebVTT cues")
                .GetCueAsHTML(cx);
            // Step 14.2. If cue’s WebVTT cue region is null, run the following substeps:
            // TODO
            // Step 14.2.1. Apply WebVTT cue settings to obtain CSS boxes boxes from nodes.
            //
            // We model boxes as a node that we add the document fragment to. Note that since
            // `nodes` is a document fragment, `appendChild` would have added all its children
            // rather than the fragment itself. That's why we use this wrapper `boxes` to keep
            // track of cues so that we can later remove it.
            let boxes = document.create_element(cx, "span");
            let automatic_line = cue
                .get_text_track()
                .and_then(|cue_track| {
                    tracks
                        .iter()
                        .position(|track| std::ptr::eq(&**track, &*cue_track))
                })
                .map(|track_index| -(track_index as f64 + 1.0));
            let vtt_cue = cue.downcast::<VTTCue>().expect("Can only have WebVTT cues");
            let horizontal_snap_line = vtt_cue.horizontal_snap_line(automatic_line);
            if let Some(style) =
                vtt_cue.horizontal_percentage_positioning_style(automatic_line, 0.0, 0.0)
            {
                boxes.set_string_attribute(cx, &local_name!("style"), style.into());
            }
            // Wrap the cue contents in the inline cue background box. The
            // positioned outer box uses the cue size while the background
            // remains scoped to the text runs, as in the WebVTT box model.
            let background_box = document.create_element(cx, "span");
            let _ = background_box
                .upcast::<Node>()
                .AppendChild(cx, nodes.upcast());
            let _ = boxes
                .upcast::<Node>()
                .AppendChild(cx, background_box.upcast());
            // Step 14.2.2. Let cue’s text track cue display state have the CSS boxes in boxes.
            cue.set_display_state(Some(boxes.upcast()));
            // Output consists only of earlier cue boxes. Measure those before
            // appending this box so the overlap loop cannot treat the box as
            // overlapping itself.
            let output_rects: Vec<CueRect> = cue_container
                .children()
                .filter_map(|child| cue_rect(cx, &child))
                .collect();
            // Step 14.2.3. Add the CSS boxes in boxes to output.
            let _ = cue_container.AppendChild(cx, boxes.upcast());
            if let Some(line) = horizontal_snap_line {
                avoid_horizontal_snap_overlap(
                    cx,
                    cue_container,
                    &boxes,
                    vtt_cue,
                    automatic_line,
                    line,
                    output_rects,
                );
            } else {
                avoid_horizontal_percentage_overlap(
                    cx,
                    cue_container,
                    &boxes,
                    vtt_cue,
                    automatic_line,
                    output_rects,
                );
            }
        }
    }
}

const TITLE_AREA_EPSILON: f64 = 0.5;

#[derive(Clone, Copy)]
struct CueRect {
    left: f64,
    top: f64,
    right: f64,
    bottom: f64,
}

impl CueRect {
    fn overlaps(self, other: Self) -> bool {
        // Layout queries retain fractional AppUnits while CSS line-height
        // resolution and fragment construction round independently. Treat
        // subpixel intersections as touching rather than overlapping;
        // otherwise ordinary one-line cues can consume a second line step
        // solely because of rounding noise.
        let horizontal_overlap = self.right.min(other.right) - self.left.max(other.left);
        let vertical_overlap = self.bottom.min(other.bottom) - self.top.max(other.top);
        horizontal_overlap > TITLE_AREA_EPSILON && vertical_overlap > TITLE_AREA_EPSILON
    }
}

fn cue_rect(cx: &mut JSContext, node: &Node) -> Option<CueRect> {
    let rect = node.border_box(cx)?;
    let left = rect.origin.x.to_f64_px();
    let top = rect.origin.y.to_f64_px();
    Some(CueRect {
        left,
        top,
        right: left + rect.size.width.to_f64_px(),
        bottom: top + rect.size.height.to_f64_px(),
    })
}

fn shifted(rect: CueRect, dy: f64) -> CueRect {
    CueRect {
        left: rect.left,
        top: rect.top + dy,
        right: rect.right,
        bottom: rect.bottom + dy,
    }
}

fn horizontally_overlaps(first: CueRect, second: CueRect) -> bool {
    first.right.min(second.right) - first.left.max(second.left) > TITLE_AREA_EPSILON
}

fn vertical_overlap_displacement(
    current: CueRect,
    outputs: &[CueRect],
    container: CueRect,
    direction: f64,
) -> Option<f64> {
    let mut displacement = if direction < 0.0 && current.bottom > container.bottom {
        container.bottom - TITLE_AREA_EPSILON - current.bottom
    } else if direction > 0.0 && current.top < container.top {
        container.top + TITLE_AREA_EPSILON - current.top
    } else {
        0.0
    };
    for _ in 0..64 {
        let moved = shifted(current, displacement);
        if moved.top < container.top - TITLE_AREA_EPSILON ||
            moved.bottom > container.bottom + TITLE_AREA_EPSILON
        {
            return None;
        }
        let overlapping = outputs.iter().copied().find(|output| {
            horizontally_overlaps(moved, *output) && moved.overlaps(*output)
        });
        let Some(output) = overlapping else {
            return Some(displacement);
        };
        displacement = if direction < 0.0 {
            output.top - TITLE_AREA_EPSILON - current.bottom
        } else {
            output.bottom + TITLE_AREA_EPSILON - current.top
        };
    }
    None
}

/// Apply the continuous closest-position overlap adjustment used for horizontal
/// percentage-line cues. Unlike snap-to-lines cues, this adjustment is not
/// quantized to line heights. Horizontal movement and region-relative positioning
/// remain outside this scoped implementation.
fn avoid_horizontal_percentage_overlap(
    cx: &mut JSContext,
    cue_container: &Node,
    boxes: &Element,
    cue: &VTTCue,
    automatic_line: Option<f64>,
    output_rects: Vec<CueRect>,
) {
    if cue.horizontal_snap_line(automatic_line).is_some() {
        return;
    }
    let box_node = boxes.upcast::<Node>();
    let (Some(current), Some(container)) =
        (cue_rect(cx, box_node), cue_rect(cx, cue_container))
    else {
        return;
    };
    let overlaps_output = output_rects.iter().any(|output| current.overlaps(*output));
    let outside_title_area = current.top < container.top - TITLE_AREA_EPSILON ||
        current.bottom > container.bottom + TITLE_AREA_EPSILON;
    if !overlaps_output && !outside_title_area {
        return;
    }

    let upward = vertical_overlap_displacement(current, &output_rects, container, -1.0);
    let downward = vertical_overlap_displacement(current, &output_rects, container, 1.0);
    let displacement = match (upward, downward) {
        (Some(upward), Some(downward)) => {
            if upward.abs() <= downward.abs() {
                upward
            } else {
                downward
            }
        },
        (Some(upward), None) => upward,
        (None, Some(downward)) => downward,
        (None, None) => return,
    };
    if let Some(style) =
        cue.horizontal_percentage_positioning_style(automatic_line, 0.0, displacement)
    {
        boxes.set_string_attribute(cx, &local_name!("style"), style.into());
    }
}

/// Apply the horizontal snap-to-lines overlap-avoidance loop using the layouted
/// cue boxes. The movement quantum is the same `lh` unit used for the initial
/// snap-to-lines position; repeating layout queries lets that quantum follow
/// the cue's actual font metrics instead of assuming a fixed pixel height.
fn avoid_horizontal_snap_overlap(
    cx: &mut JSContext,
    cue_container: &Node,
    boxes: &Element,
    cue: &VTTCue,
    automatic_line: Option<f64>,
    line: f64,
    output_rects: Vec<CueRect>,
) {
    let box_node = boxes.upcast::<Node>();
    let Some(container) = cue_rect(cx, cue_container) else {
        return;
    };

    // Negative lines are anchored from the bottom and first move upward;
    // nonnegative lines are anchored from the top and first move downward.
    let mut direction = if line < 0.0 { -1.0 } else { 1.0 };
    let mut adjustment_lines = 0.0;
    let mut switched = false;
    for _ in 0..64 {
        let Some(current) = cue_rect(cx, box_node) else {
            return;
        };
        let within_title_area = current.left >= container.left - TITLE_AREA_EPSILON
            && current.right <= container.right + TITLE_AREA_EPSILON
            && current.top >= container.top - TITLE_AREA_EPSILON
            && current.bottom <= container.bottom + TITLE_AREA_EPSILON;
        let overlaps_output = output_rects.iter().any(|output| current.overlaps(*output));
        if within_title_area && !overlaps_output {
            return;
        }

        let cannot_move_further = if direction < 0.0 {
            current.top <= container.top + TITLE_AREA_EPSILON
        } else {
            current.bottom >= container.bottom - TITLE_AREA_EPSILON
        };
        if cannot_move_further {
            if switched {
                box_node.remove_self(cx);
                return;
            }
            direction = -direction;
            adjustment_lines = 0.0;
            switched = true;
        } else {
            adjustment_lines += direction;
        }

        if let Some(style) =
            cue.horizontal_percentage_positioning_style(automatic_line, adjustment_lines, 0.0)
        {
            boxes.set_string_attribute(cx, &local_name!("style"), style.into());
        }
    }
    box_node.remove_self(cx);
}
