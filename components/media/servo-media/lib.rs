/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

pub extern crate servo_media_audio as audio;
pub extern crate servo_media_player as player;
pub extern crate servo_media_streams as streams;
pub extern crate servo_media_traits as traits;
pub extern crate servo_media_webrtc as webrtc;

mod capabilities;

use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock};

use audio::context::{AudioContext, AudioContextOptions};
use audio::sink::AudioSinkError;
use player::audio::AudioRenderer;
use player::context::PlayerGLContext;
use player::video::VideoFrameRenderer;
use player::{Player, PlayerEvent, StreamType};
use servo_base::generic_channel::GenericCallback;
use streams::capture::MediaTrackConstraintSet;
use streams::device_monitor::MediaDeviceMonitor;
use streams::registry::MediaStreamId;
use streams::{MediaOutput, MediaSocket, MediaStreamType};
pub use capabilities::can_play_type_static;
pub use traits::*;
use webrtc::{WebRtcController, WebRtcSignaller};

pub struct ServoMedia(Box<dyn Backend>);

static INSTANCE: OnceLock<Arc<ServoMedia>> = OnceLock::new();

pub trait BackendInit {
    fn init() -> Box<dyn Backend>;
}

pub trait BackendDeInit {
    fn deinit(&self) {}
}

pub trait Backend: Send + Sync {
    fn create_player(
        &self,
        id: &ClientContextId,
        stream_type: StreamType,
        sender: GenericCallback<PlayerEvent>,
        video_renderer: Option<Arc<Mutex<dyn VideoFrameRenderer>>>,
        audio_renderer: Option<Arc<Mutex<dyn AudioRenderer>>>,
        gl_context: Box<dyn PlayerGLContext>,
    ) -> Arc<Mutex<dyn Player>>;
    fn create_audiostream(&self) -> MediaStreamId;
    fn create_videostream(&self) -> MediaStreamId;
    fn create_stream_output(&self) -> Box<dyn MediaOutput>;
    fn create_stream_and_socket(
        &self,
        ty: MediaStreamType,
    ) -> (Box<dyn MediaSocket>, MediaStreamId);
    fn create_audioinput_stream(&self, set: MediaTrackConstraintSet) -> Option<MediaStreamId>;
    fn create_videoinput_stream(&self, set: MediaTrackConstraintSet) -> Option<MediaStreamId>;
    fn create_audio_context(
        &self,
        id: &ClientContextId,
        options: AudioContextOptions,
    ) -> Result<Arc<Mutex<AudioContext>>, AudioSinkError>;
    fn create_webrtc(&self, signaller: Box<dyn WebRtcSignaller>) -> Option<WebRtcController>;
    fn can_play_type(&self, media_type: &str) -> SupportsMediaType;
    fn set_capture_mocking(&self, _mock: bool) {}
    /// Allow muting/unmuting the media instances associated with the given client context identifier.
    /// Backend implementations are responsible for keeping a match between client contexts
    /// and the media instances created for these contexts.
    /// The client context identifier is currently an abstraction of Servo's PipelineId.
    fn mute(&self, _id: &ClientContextId, _val: bool) {}
    /// Allow suspending the activity of all media instances associated with the given client
    /// context identifier.
    /// Note that suspending does not involve releasing any resources, so media playback can
    /// be restarted.
    /// Backend implementations are responsible for keeping a match between client contexts
    /// and the media instances created for these contexts.
    /// The client context identifier is currently an abstraction of Servo's PipelineId.
    fn suspend(&self, _id: &ClientContextId) {}
    /// Allow resuming the activity of all the media instances associated with the given client
    /// context identifier.
    /// Backend implementations are responsible for keeping a match between client contexts
    /// and the media instances created for these contexts.
    /// The client context identifier is currently an abstraction of Servo's PipelineId.
    fn resume(&self, _id: &ClientContextId) {}

    fn get_device_monitor(&self) -> Box<dyn MediaDeviceMonitor>;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SupportsMediaType {
    Maybe,
    No,
    Probably,
}

type BackendFactory = Box<dyn Fn() -> Box<dyn Backend> + Send + Sync>;
static BACKEND_FACTORY: OnceLock<BackendFactory> = OnceLock::new();

impl ServoMedia {
    pub fn init<B: BackendInit>() {
        Self::init_with_backend(|| B::init());
    }

    /// Register the backend factory. Initialization itself is lazy: it runs on
    /// the first `get()` that actually uses media, not at process startup.
    /// Measured motivation: eagerly initializing GStreamer loads 63 plugin
    /// DLLs (~20MB of images plus registry/heap allocations) into every
    /// content process including ones that never play media — the dominant
    /// reducible chunk of the per-process memory floor on Windows.
    pub fn init_with_backend<F>(backend_factory: F)
    where
        F: Fn() -> Box<dyn Backend> + Send + Sync + 'static,
    {
        let _ = BACKEND_FACTORY.set(Box::new(backend_factory));
    }

    /// Non-initializing variant for callers that only interact with already-
    /// created media instances (suspend/resume of a document's media): if no
    /// media was ever used in this process there is nothing to suspend, and
    /// triggering backend initialization here would defeat the lazy-init
    /// memory win for media-less pages.
    pub fn get_if_initialized() -> Option<Arc<ServoMedia>> {
        INSTANCE.get().cloned()
    }

    pub fn get() -> Arc<ServoMedia> {
        INSTANCE
            .get_or_init(|| {
                if std::env::var("FEATHER_MEDIAPROF").is_ok() {
                    eprintln!("[mediaprof] ServoMedia::get() first init — backtrace follows");
                    eprintln!("{}", std::backtrace::Backtrace::force_capture());
                }
                let factory = BACKEND_FACTORY
                    .get()
                    .expect("ServoMedia backend factory never registered");
                Arc::new(ServoMedia(factory()))
            })
            .clone()
    }
}

impl Deref for ServoMedia {
    type Target = dyn Backend + 'static;
    fn deref(&self) -> &(dyn Backend + 'static) {
        &*self.0
    }
}
