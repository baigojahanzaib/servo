/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::reflector::{Reflector, reflect_dom_object};

use crate::dom::bindings::codegen::Bindings::VideoPlaybackQualityBinding::VideoPlaybackQualityMethods;
use crate::dom::bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use crate::dom::bindings::codegen::Bindings::PerformanceBinding::PerformanceMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::DomRoot;
use crate::dom::html::htmlvideoelement::HTMLVideoElement;
use crate::dom::window::Window;

/// <https://w3c.github.io/media-playback-quality/#videoplaybackquality>
///
/// Spec snapshot semantics: each getVideoPlaybackQuality() call captures
/// the counters at call time, and the returned object never changes.
#[dom_struct]
pub(crate) struct VideoPlaybackQuality {
    reflector_: Reflector,
    creation_time: f64,
    total_video_frames: u32,
    dropped_video_frames: u32,
}

impl VideoPlaybackQuality {
    fn new_inherited(
        creation_time: f64,
        total_video_frames: u32,
        dropped_video_frames: u32,
    ) -> VideoPlaybackQuality {
        VideoPlaybackQuality {
            reflector_: Reflector::new(),
            creation_time,
            total_video_frames,
            dropped_video_frames,
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        video: &HTMLVideoElement,
    ) -> DomRoot<VideoPlaybackQuality> {
        let global = video.global();
        let creation_time = global
            .downcast::<Window>()
            .map(|window| {
                let v: f64 = *window.Performance(cx).Now();
                v
            })
            .unwrap_or(0.0);
        reflect_dom_object(
            cx,
            Box::new(VideoPlaybackQuality::new_inherited(
                creation_time,
                video.total_presented_frames(),
                0,
            )),
            &*global,
        )
    }
}

impl VideoPlaybackQualityMethods<crate::DomTypeHolder> for VideoPlaybackQuality {
    /// <https://w3c.github.io/media-playback-quality/#dom-videoplaybackquality-creationtime>
    fn CreationTime(&self) -> script_bindings::num::Finite<f64> {
        script_bindings::num::Finite::wrap(self.creation_time)
    }

    /// <https://w3c.github.io/media-playback-quality/#dom-videoplaybackquality-totalvideoframes>
    fn TotalVideoFrames(&self) -> u32 {
        self.total_video_frames
    }

    /// <https://w3c.github.io/media-playback-quality/#dom-videoplaybackquality-droppedvideoframes>
    fn DroppedVideoFrames(&self) -> u32 {
        // Dropped-frame accounting needs decode-vs-present deltas the
        // gstreamer pipeline doesn't currently expose; zero is honest —
        // players treat it as "no drops observed".
        self.dropped_video_frames
    }
}
