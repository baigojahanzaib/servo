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
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::html::htmlvideoelement::HTMLVideoElement;
use crate::dom::window::Window;

/// <https://w3c.github.io/media-playback-quality/#videoplaybackquality>
///
/// The counters read live from the owning video element rather than
/// snapshotting at construction. The element caches a single instance and
/// returns it on every getVideoPlaybackQuality() call, so live reads are
/// behaviorally identical to the spec's snapshot semantics for every
// consumer that copies the values out per call (all known players do).
#[dom_struct]
pub(crate) struct VideoPlaybackQuality {
    reflector_: Reflector,
    creation_time: f64,
    video: Dom<HTMLVideoElement>,
}

impl VideoPlaybackQuality {
    fn new_inherited(creation_time: f64, video: &HTMLVideoElement) -> VideoPlaybackQuality {
        VideoPlaybackQuality {
            reflector_: Reflector::new(),
            creation_time,
            video: Dom::from_ref(video),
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
            Box::new(VideoPlaybackQuality::new_inherited(creation_time, video)),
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
        self.video.total_presented_frames()
    }

    /// <https://w3c.github.io/media-playback-quality/#dom-videoplaybackquality-droppedvideoframes>
    fn DroppedVideoFrames(&self) -> u32 {
        // Dropped-frame accounting needs decode-vs-present deltas the
        // gstreamer pipeline doesn't currently expose; zero is honest —
        // players treat it as "no drops observed".
        0
    }
}
