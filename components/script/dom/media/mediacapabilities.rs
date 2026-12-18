/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::reflector::{Reflector, reflect_dom_object};
use servo_media::{SupportsMediaType, can_play_type_static};

use crate::dom::bindings::codegen::Bindings::MediaCapabilitiesBinding::{
    MediaCapabilitiesDecodingInfo, MediaCapabilitiesMethods, MediaDecodingConfiguration,
};
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::globalscope::GlobalScope;
use crate::dom::promise::{Promise, RootedPromise};

/// <https://w3c.github.io/media-capabilities/#mediacapabilities>
#[dom_struct]
pub(crate) struct MediaCapabilities {
    reflector_: Reflector,
}

impl MediaCapabilities {
    fn new_inherited() -> MediaCapabilities {
        MediaCapabilities {
            reflector_: Reflector::new(),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<MediaCapabilities> {
        reflect_dom_object(
            cx,
            Box::new(MediaCapabilities::new_inherited()),
            global,
        )
    }
}

use crate::dom::bindings::root::DomRoot;

/// Frames-per-second times pixels budget for `smooth` decode estimation:
/// content at or below 3840x2160 at 60fps is considered smoothly decodable
/// when the codec itself is supported; anything beyond is not.
const SMOOTH_PIXELS_PER_SECOND_BUDGET: f64 = 3840.0 * 2160.0 * 60.0;

impl MediaCapabilitiesMethods<crate::DomTypeHolder> for MediaCapabilities {
    /// <https://w3c.github.io/media-capabilities/#dom-mediacapabilities-decodinginfo>
    fn DecodingInfo(
        &self,
        realm: &mut JSContext,
        configuration: &MediaDecodingConfiguration,
    ) -> Fallible<RootedPromise> {
        let realm = &mut js::realm::CurrentRealm::assert(realm);
        // Step 1. If configuration is not a valid MediaDecodingConfiguration,
        // throw a TypeError. A valid configuration has audio, video, or both —
        // both together is how a combined audio+video decode is described
        // (adaptive streaming players probe exactly this shape).
        if configuration.video.is_none() && configuration.audio.is_none() {
            return Err(Error::Type(
                c"At least one of video or audio must be provided".to_owned(),
            ));
        }

        let mut content_types = Vec::new();
        let mut pixel_rate = 0.0;
        if let Some(video) = &configuration.video {
            // Step 2 (video): required numeric fields must be present and positive.
            if video.width == 0 ||
                video.height == 0 ||
                video.bitrate == 0 ||
                *video.framerate <= 0.0
            {
                return Err(Error::Type(
                    c"Video width, height, bitrate and framerate must be positive".to_owned(),
                ));
            }
            pixel_rate = video.width as f64 * video.height as f64 * *video.framerate;
            content_types.push(video.contentType.clone());
        }
        if let Some(audio) = &configuration.audio {
            content_types.push(audio.contentType.clone());
        }

        // Step 3. Let supported be the result of checking whether the user
        // agent can decode the configuration's content type — every described
        // track must be decodable. This reuses the same backend query that
        // HTMLMediaElement.canPlayType uses, so the two APIs can never
        // disagree about codec support.
        let supported = content_types
            .iter()
            .all(|content_type| can_play_type_static(&content_type.str()) != SupportsMediaType::No);

        // `smooth` estimates whether decode can sustain the content's pixel
        // rate: supported codec within a 4Kp60-class budget. `powerEfficient`
        // is false: servo cannot currently prove hardware decode for a given
        // configuration, and an honest false is what Firefox reports for
        // software decode paths.
        let info = MediaCapabilitiesDecodingInfo {
            supported: Some(supported),
            smooth: Some(supported && pixel_rate <= SMOOTH_PIXELS_PER_SECOND_BUDGET),
            powerEfficient: Some(false),
        };

        let promise = Promise::new_in_realm(realm);
        promise.resolve_native(realm, &info);
        Ok(promise)
    }
}
