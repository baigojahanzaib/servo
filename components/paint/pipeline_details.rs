/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;

use euclid::Scale;
use paint_api::display_list::{PaintTimingInfo, ScrollTree};
use paint_api::{CompositionPipeline, DisplayListClipMask, PipelineExitSource};
use rustc_hash::FxHashMap;
use servo_base::Epoch;
use servo_base::id::{ContainerTimingID, LCPCandidateID, PipelineId, ScrollTreeNodeId};
use style_traits::CSSPixel;
use webrender_api::units::{DevicePixel, LayoutRect};
use webrender::Transaction;
use webrender_api::{Epoch as WebRenderEpoch, ImageData, ImageKey, PipelineId as WebRenderPipelineId};

use crate::painter::PaintMetricState;
use crate::web_content_animation::PipelineAnimations;

pub(crate) struct PipelineDetails {
    /// The pipeline associated with this PipelineDetails object.
    pub pipeline: Option<CompositionPipeline>,

    /// The id of the parent pipeline, if any.
    pub parent_pipeline_id: Option<PipelineId>,

    /// The ids of the child pipelines for this pipeline.
    pub children: Vec<PipelineId>,

    /// A map of `<iframe>` [`PipelineId`]s to their rectangle and containing [`ScrollTreeNodeId`].
    /// This can be used to translate from coordinates within an `<iframe>` to root WebView
    /// coordinates.
    pub iframes: FxHashMap<WebRenderPipelineId, (ScrollTreeNodeId, LayoutRect)>,

    /// Whether animations are running
    pub animations_running: bool,

    /// Whether there are animation callbacks
    pub animation_callbacks_running: bool,

    /// Whether to use less resources by stopping animations.
    pub throttled: bool,

    /// Last time a display list was forwarded to WebRender for this pipeline —
    /// backs the churn rate-limiter: under continuous mutation pressure
    /// (framer-motion-class rAF loops) display lists arrive faster than
    /// WebRender can rasterize the tiles they invalidate, and the mutated
    /// regions never paint at all. Superseded intermediate lists are safe to
    /// drop because the next mutation always follows.
    pub last_display_list_sent: Option<std::time::Instant>,

    /// The newest display list held back by the churn rate-limiter, waiting for
    /// the rate-limit window to expire. Dropping superseded intermediate lists
    /// is only safe when a strictly newer list always follows — but a page that
    /// mutates exactly once (the `document.write`-during-parse ad-creative
    /// pattern) produces no follow-up, so the final list of a burst is never
    /// dropped: it is deferred here and flushed by a one-shot timer. A newer
    /// list for the same pipeline replaces the stash; a list arriving outside
    /// the rate-limit window discards it (strictly newer, sent immediately).
    pub deferred_display_list: Option<(
        WebRenderEpoch,
        WebRenderPipelineId,
        webrender_api::BuiltDisplayList,
        Vec<DisplayListClipMask>,
    )>,

    /// Exclusive masks referenced by the last list actually submitted to WebRender.
    /// Deferred masks are not registered until that list is submitted.
    pub submitted_clip_mask_keys: Vec<ImageKey>,

    /// The `Paint`-side [ScrollTree]. This is used to allow finding and scrolling
    /// nodes in `Paint` before forwarding new offsets to WebRender.
    pub scroll_tree: ScrollTree,

    /// The paint metric status of the first paint.
    pub first_paint_metric: PaintMetricState,

    /// The paint metric status of the first contentful paint.
    pub first_contentful_paint_metric: PaintMetricState,

    /// LCP candidates waiting to be presented, in order by [WebRenderEpoch]
    pub lcp_candidates: VecDeque<(WebRenderEpoch, (LCPCandidateID, usize), PaintTimingInfo)>,

    /// Container Timing updates waiting to be presented, in order by [WebRenderEpoch].
    pub container_timing_candidates: VecDeque<(WebRenderEpoch, Vec<ContainerTimingID>)>,

    /// The CSS pixel to device pixel scale of the viewport of this pipeline, including
    /// page zoom, but not including any pinch zoom amount. This is used to detect
    /// situations where the current display list is for an old scale.
    pub viewport_scale: Option<Scale<f32, CSSPixel, DevicePixel>>,

    /// Which parts of Servo have reported that this `Pipeline` has exited. Only when all
    /// have done so will it be discarded.
    pub exited: PipelineExitSource,

    /// The [`Epoch`] of the latest display list received for this `Pipeline` or `None` if no
    /// display list has been received.
    pub display_list_epoch: Option<Epoch>,

    /// Paint-driven animations associated with this [`PipelineDetails`]. Currently only text caret
    /// is handled this way.
    ///
    /// Note: This does not manage animations and transitions from CSS or for user input
    /// interaction.
    pub animations: PipelineAnimations,

    /// Whether `Window`, `Document`, `documentElement`, or `body` in this pipeline
    /// currently has a non-passive `wheel` event listener.
    pub has_document_non_passive_wheel: bool,

    /// Latest element-level non-passive `wheel` listener generation reported by script.
    pub expected_wheel_generation: u64,

    /// Latest element-level non-passive `wheel` listener generation baked into the
    /// WebRender display list for this pipeline.
    pub applied_wheel_generation: u64,
}

impl PipelineDetails {
    pub(crate) fn animation_callbacks_running(&self) -> bool {
        self.animation_callbacks_running
    }

    pub(crate) fn animating(&self) -> bool {
        !self.throttled && (self.animation_callbacks_running || self.animations_running)
    }
}

impl PipelineDetails {
    pub(crate) fn new() -> PipelineDetails {
        PipelineDetails {
            last_display_list_sent: None,
            deferred_display_list: None,
            submitted_clip_mask_keys: Vec::new(),
            pipeline: None,
            parent_pipeline_id: None,
            children: Default::default(),
            iframes: Default::default(),
            viewport_scale: None,
            animations_running: false,
            animation_callbacks_running: false,
            throttled: false,
            scroll_tree: ScrollTree::default(),
            first_paint_metric: PaintMetricState::Waiting,
            first_contentful_paint_metric: PaintMetricState::Waiting,
            lcp_candidates: VecDeque::new(),
            container_timing_candidates: VecDeque::new(),
            exited: PipelineExitSource::empty(),
            display_list_epoch: None,
            animations: Default::default(),
            has_document_non_passive_wheel: false,
            expected_wheel_generation: 0,
            applied_wheel_generation: 0,
        }
    }

    /// Change the exclusive mask resources in the same transaction as the
    /// replacement scene, so the old scene never loses its masks prematurely.
    pub(crate) fn replace_clip_masks(
        &mut self,
        transaction: &mut Transaction,
        masks: Vec<DisplayListClipMask>,
    ) {
        for key in self.submitted_clip_mask_keys.drain(..) {
            transaction.delete_image(key);
        }
        for mask in masks {
            transaction.add_image(
                mask.key,
                mask.descriptor,
                ImageData::Raw(mask.pixels.into_arc_vec()),
                None,
            );
            self.submitted_clip_mask_keys.push(mask.key);
        }
    }

    pub(crate) fn install_new_scroll_tree_and_iframes(
        &mut self,
        new_scroll_tree: ScrollTree,
        iframes: FxHashMap<WebRenderPipelineId, (ScrollTreeNodeId, LayoutRect)>,
    ) {
        let old_scroll_offsets = self.scroll_tree.scroll_offsets();
        self.scroll_tree = new_scroll_tree;
        self.scroll_tree.set_all_scroll_offsets(&old_scroll_offsets);
        self.iframes = iframes;
    }
}


#[cfg(test)]
mod clip_mask_lifetime_tests {
    use super::*;
    use servo_base::generic_channel::GenericSharedMemory;
    use webrender::ResourceUpdate;
    use webrender_api::{IdNamespace, ImageDescriptor, ImageDescriptorFlags, ImageFormat};

    fn mask(key: ImageKey) -> DisplayListClipMask {
        DisplayListClipMask {
            key,
            descriptor: ImageDescriptor::new(
                1, 1, ImageFormat::RGBA8, ImageDescriptorFlags::empty(),
            ),
            pixels: GenericSharedMemory::from_vec(vec![255; 4]),
        }
    }

    #[test]
    fn replacement_retires_previous_masks_and_registers_current_ones() {
        let old = ImageKey::new(IdNamespace(42), 1);
        let new = ImageKey::new(IdNamespace(42), 2);
        let mut details = PipelineDetails::new();
        let mut initial = Transaction::new();
        details.replace_clip_masks(&mut initial, vec![mask(old)]);
        assert_eq!(details.submitted_clip_mask_keys, vec![old]);
        assert_eq!(initial.resource_updates.len(), 1);
        assert!(matches!(&initial.resource_updates[0], ResourceUpdate::AddImage(_)));

        let mut replacement = Transaction::new();
        details.replace_clip_masks(&mut replacement, vec![mask(new)]);
        assert_eq!(details.submitted_clip_mask_keys, vec![new]);
        assert_eq!(replacement.resource_updates.len(), 2);
        assert!(matches!(&replacement.resource_updates[0], ResourceUpdate::DeleteImage(key) if *key == old));
        assert!(matches!(&replacement.resource_updates[1], ResourceUpdate::AddImage(_)));

        let mut empty = Transaction::new();
        details.replace_clip_masks(&mut empty, Vec::new());
        assert!(details.submitted_clip_mask_keys.is_empty());
        assert_eq!(empty.resource_updates.len(), 1);
        assert!(matches!(&empty.resource_updates[0], ResourceUpdate::DeleteImage(key) if *key == new));
    }

    #[test]
    fn replacing_deferred_list_preserves_submitted_mask_until_actual_submission() {
        let active = ImageKey::new(IdNamespace(42), 10);
        let abandoned = ImageKey::new(IdNamespace(42), 11);
        let latest = ImageKey::new(IdNamespace(42), 12);
        let pipeline = WebRenderPipelineId(1, 1);
        let mut details = PipelineDetails::new();
        let mut initial = Transaction::new();
        details.replace_clip_masks(&mut initial, vec![mask(active)]);

        details.deferred_display_list = Some((
            WebRenderEpoch(1), pipeline, Default::default(), vec![mask(abandoned)],
        ));
        details.deferred_display_list = Some((
            WebRenderEpoch(2), pipeline, Default::default(), vec![mask(latest)],
        ));
        assert_eq!(details.submitted_clip_mask_keys, vec![active]);

        let (_, _, _, masks) = details.deferred_display_list.take().unwrap();
        let mut replacement = Transaction::new();
        details.replace_clip_masks(&mut replacement, masks);
        assert_eq!(details.submitted_clip_mask_keys, vec![latest]);
        assert_eq!(replacement.resource_updates.len(), 2);
        assert!(matches!(&replacement.resource_updates[0], ResourceUpdate::DeleteImage(key) if *key == active));
        assert!(matches!(&replacement.resource_updates[1], ResourceUpdate::AddImage(_)));
    }
}
