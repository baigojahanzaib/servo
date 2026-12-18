/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, Ref, RefCell};
use std::collections::VecDeque;
use std::ops::Deref;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use bytes::Bytes;
use content_security_policy::sandboxing_directive::SandboxingFlagSet;
use dom_struct::dom_struct;
use embedder_traits::{MediaPositionState, MediaSessionEvent, MediaSessionPlaybackState};
use headers::{AcceptRanges, ContentLength, ContentRange, HeaderMapExt, Range as RangeHeader};
use html5ever::{LocalName, Prefix, local_name};
use http::StatusCode;
use http::header::HeaderMap;
use js::context::{JSContext, NoGC};
use js::realm::CurrentRealm;
use layout_api::MediaFrame;
use net_traits::fetch::fetch_controller::FetchController;
use net_traits::request::{Destination, RequestId};
use net_traits::{CoreResourceThread, FetchMetadata, Metadata, NetworkError, ResourceFetchTiming};
use pixels::{CorsStatus, RasterImage};
use script_bindings::assert::assert_in_script;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::DomObject;
use script_bindings::codegen::InheritTypes::{
    ElementTypeId, HTMLElementTypeId, HTMLMediaElementTypeId, NodeTypeId,
};
use script_bindings::weakref::WeakRef;
use servo_base::generic_channel::{self};
use servo_config::pref;
use servo_media::player::audio::AudioRenderer;
use servo_media::player::video::{VideoFrame, VideoFrameRenderer};
use servo_media::player::{PlaybackState, Player, PlayerError, PlayerEvent, SeekLock, StreamType};
use servo_media::{ClientContextId, ServoMedia, SupportsMediaType, can_play_type_static};
use servo_url::ServoUrl;
use stylo_atoms::Atom;
use uuid::Uuid;

use crate::dom::audio::audiotrack::AudioTrack;
use crate::dom::audio::audiotracklist::AudioTrackList;
use crate::dom::bindings::cell::AtomicSafeBorrowMut;
use crate::dom::bindings::codegen::Bindings::ElementBinding::ElementMethods;
use crate::dom::bindings::codegen::Bindings::HTMLMediaElementBinding::{
    CanPlayTypeResult, HTMLMediaElementConstants, HTMLMediaElementMethods,
};
use crate::dom::bindings::codegen::Bindings::MediaErrorBinding::MediaErrorConstants::*;
use crate::dom::bindings::codegen::Bindings::MediaErrorBinding::MediaErrorMethods;
use crate::dom::bindings::codegen::Bindings::NavigatorBinding::Navigator_Binding::NavigatorMethods;
use crate::dom::bindings::codegen::Bindings::NodeBinding::Node_Binding::NodeMethods;
use crate::dom::bindings::codegen::Bindings::TextTrackBinding::{
    TextTrackKind, TextTrackMethods, TextTrackMode,
};
use crate::dom::bindings::codegen::Bindings::TextTrackCueBinding::TextTrackCueMethods;
use crate::dom::bindings::codegen::Bindings::URLBinding::URLMethods;
use crate::dom::bindings::codegen::Bindings::WindowBinding::Window_Binding::WindowMethods;
use crate::dom::bindings::codegen::UnionTypes::{
    MediaStreamOrMediaSourceHandleOrBlob, VideoTrackOrAudioTrackOrTextTrack,
};
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::num::Finite;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot, MutNullableDom, UnrootedDom};
use crate::dom::bindings::str::{DOMString, USVString};
use crate::dom::blob::Blob;
use crate::dom::csp::{GlobalCspReporting, Violation};
use crate::dom::document::Document;
use crate::dom::element::attributes::storage::AttrRef;
use crate::dom::element::{
    AttributeMutation, Element, cors_setting_for_element, reflect_cross_origin_attribute,
    set_cross_origin_attribute,
};
use crate::dom::event::Event;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;
use crate::dom::html::embedded_content::media_elements::media_frame_renderer::MediaFrameRenderer;
use crate::dom::html::htmlaudioelement::HTMLAudioElement;
use crate::dom::html::htmlelement::HTMLElement;
use crate::dom::html::htmlsourceelement::HTMLSourceElement;
use crate::dom::html::htmlvideoelement::HTMLVideoElement;
use crate::dom::mediaerror::MediaError;
use crate::dom::mediafragmentparser::MediaFragmentParser;
use crate::dom::medialist::MediaList;
use crate::dom::mediastream::MediaStream;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::node::{BindContext, Node, NodeDamage, NodeTraits, UnbindContext};
use crate::dom::performance::performanceresourcetiming::InitiatorType;
use crate::dom::promise::Promise;
use crate::dom::rules_for_rendering::{
    RulesForUpdatingTheTextTrackRendering, ShouldResetRenderingControls,
};
use crate::dom::shadowroot::ShadowRoot;
use crate::dom::shadowroot::ua_shadowroot::{CreateUAShadowRootForSelf, UAShadowRoot};
use crate::dom::texttrack::TextTrack;
use crate::dom::texttrackcue::TextTrackCue;
use crate::dom::texttracklist::TextTrackList;
use crate::dom::timeranges::{TimeRanges, TimeRangesContainer};
use crate::dom::trackevent::TrackEvent;
use crate::dom::url::URL;
use crate::dom::videotrack::VideoTrack;
use crate::dom::videotracklist::VideoTrackList;
use crate::dom::{RootedPromise, TracedPromise, referrer_policy_for_element};
use crate::event_loop::document_loader::{LoadBlocker, LoadType};
use crate::event_loop::script_thread::ScriptThread;
use crate::fetch::fetch::{RequestWithGlobalScope, create_a_potential_cors_request_with_claim};
use crate::fetch::network_listener::{self, FetchResponseListener, ResourceTimingListener};
use crate::realms::enter_auto_realm;
use crate::runtime::job_queue::MicrotaskRunnable;
use crate::url::ensure_blob_referenced_by_url_is_kept_alive;

/// A CSS file to style the media controls.
static MEDIA_CONTROL_CSS: &str = include_str!("../../../resources/media-controls.css");

/// A JS file to control the media controls.
static MEDIA_CONTROL_JS: &str = include_str!("../../../resources/media-controls.js");

/// The media engine may report a seek-done position that differs slightly from the
/// requested position (e.g. snapping to the nearest keyframe), so we use a threshold
/// instead of strict equality. (Unit is second)
const SEEK_POSITION_THRESHOLD: f64 = 0.5;

#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
#[derive(JSTraceable, MallocSizeOf)]
enum SrcObject {
    MediaStream(Dom<MediaStream>),
    Blob(Dom<Blob>),
    MediaSourceHandle(Dom<crate::dom::media::mediasourcehandle::MediaSourceHandle>),
}

impl From<MediaStreamOrMediaSourceHandleOrBlob> for SrcObject {
    fn from(src_object: MediaStreamOrMediaSourceHandleOrBlob) -> SrcObject {
        match src_object {
            MediaStreamOrMediaSourceHandleOrBlob::Blob(blob) => {
                SrcObject::Blob(Dom::from_ref(&*blob))
            },
            MediaStreamOrMediaSourceHandleOrBlob::MediaStream(stream) => {
                SrcObject::MediaStream(Dom::from_ref(&*stream))
            },
            MediaStreamOrMediaSourceHandleOrBlob::MediaSourceHandle(handle) => {
                SrcObject::MediaSourceHandle(Dom::from_ref(&*handle))
            },
        }
    }
}

#[derive(Clone, Copy, Debug, JSTraceable, MallocSizeOf, PartialEq)]
enum LoadState {
    NotLoaded,
    LoadingFromSrcObject,
    LoadingFromSrcAttribute,
    LoadingFromSourceChild,
    WaitingForSource,
}

/// <https://html.spec.whatwg.org/multipage/#loading-the-media-resource:media-element-29>
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
#[derive(JSTraceable, MallocSizeOf)]
struct SourceChildrenPointer {
    source_before_pointer: Dom<HTMLSourceElement>,
    inclusive: bool,
}

impl SourceChildrenPointer {
    fn new(source_before_pointer: &HTMLSourceElement, inclusive: bool) -> Self {
        Self {
            source_before_pointer: Dom::from_ref(source_before_pointer),
            inclusive,
        }
    }
}

/// Generally the presence of the loop attribute should be considered to mean playback has not
/// "ended", as "ended" and "looping" are mutually exclusive.
/// <https://html.spec.whatwg.org/multipage/#ended-playback>
#[derive(Clone, Copy, Debug, PartialEq)]
enum LoopCondition {
    Included,
    Ignored,
}

type BoxedSliceOfPromises = Box<[TracedPromise]>;

#[dom_struct]
pub(crate) struct HTMLMediaElement {
    htmlelement: HTMLElement,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-networkstate>
    network_state: Cell<NetworkState>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-readystate>
    ready_state: Cell<ReadyState>,
    /// Set when a Paused/Playing playback state arrives while the ready state is
    /// still HaveNothing: the backend reached its resting state before the
    /// metadata signal, so the HaveEnoughData advancement that the state change
    /// would have triggered must be replayed once metadata arrives.
    advance_after_metadata: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-srcobject>
    src_object: DomRefCell<Option<SrcObject>>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-currentsrc>
    #[no_trace]
    current_src: Mutex<String>,
    /// Incremented whenever tasks associated with this element are cancelled.
    generation_id: Cell<u32>,
    /// <https://html.spec.whatwg.org/multipage/#fire-loadeddata>
    ///
    /// Reset to false every time the load algorithm is invoked.
    fired_loadeddata_event: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-error>
    error: MutNullableDom<MediaError>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-paused>
    paused: Cell<bool>,
    /// Set when playback was automatically paused because the element scrolled
    /// far outside the viewport (memory-saving eviction); used to resume on scroll-back.
    evicted_offscreen: Cell<bool>,
    /// Playback position saved when evicted, restored on resume; negative = none.
    evicted_resume_position: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-defaultplaybackrate>
    default_playback_rate: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-playbackrate>
    playback_rate: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#attr-media-autoplay>
    autoplaying: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#delaying-the-load-event-flag>
    delaying_the_load_event_flag: DomRefCell<Option<LoadBlocker>>,
    /// <https://html.spec.whatwg.org/multipage/#list-of-pending-play-promises>
    pending_play_promises: DomRefCell<Vec<TracedPromise>>,
    /// Play promises which are soon to be fulfilled by a queued task.
    in_flight_play_promises_queue: DomRefCell<VecDeque<(BoxedSliceOfPromises, ErrorResult)>>,
    #[ignore_malloc_size_of = "servo_media"]
    #[no_trace]
    player: DomRefCell<Option<Arc<Mutex<dyn Player>>>>,
    #[ignore_malloc_size_of = "raw pointer bookkeeping only"]
    #[no_trace]
    player_memory_association: DomRefCell<Option<PlayerMemoryAssociation>>,
    #[conditional_malloc_size_of]
    #[no_trace]
    video_renderer: Arc<Mutex<MediaFrameRenderer>>,
    /// Image key of the frame layout damage was last fired for. Steady-state
    /// video frames update image contents under stable keys compositor-side,
    /// so per-frame damage is only needed when the key itself changes.
    #[no_trace]
    frame_dirty_key: Cell<Option<webrender_api::ImageKey>>,
    #[ignore_malloc_size_of = "servo_media"]
    #[no_trace]
    audio_renderer: DomRefCell<Option<Arc<Mutex<dyn AudioRenderer>>>>,
    #[conditional_malloc_size_of]
    #[no_trace]
    event_handler: RefCell<Option<Arc<Mutex<HTMLMediaElementEventHandler>>>>,
    /// <https://html.spec.whatwg.org/multipage/#show-poster-flag>
    show_poster: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-duration>
    duration: Cell<f64>,
    /// Count of upward duration revisions after the first finite value —
    /// live streams grow their duration continuously (twitch mirrors the
    /// broadcast length, ticking upward in real time) while VOD duration is
    /// set once and never revised. The only reliable live signal available:
    /// twitch sets a FINITE duration (measured 35442s), so duration infinity
    /// cannot detect liveness.
    duration_growth_count: Cell<u32>,
    /// Wall instant of the last backward pipeline reset initiation — the
    /// reset cooldown. The boot dance fires backward resets seconds apart;
    /// the first is survivable (measured: playback continues) but overlapping
    /// resets interrupt each other's re-plumbing ("seek gen=2 state settle
    /// timeout") and cascade into the terminal wedge. One reset per 15s
    /// bounds the damage; legit rewinds are singular user events.
    last_backward_reset: std::cell::Cell<Option<std::time::Instant>>,
    /// Set for the duration of a spec-mandated loop-restart seek so the MSE
    /// script-side seek gates do not suppress it. Those gates exist for
    /// player.js latency-management noise — live-edge catch-up and boot
    /// priming rewinds — but a loop restart is neither: it is the playback
    /// semantic itself (html spec, "reaches the end" step 1), and the
    /// boot-priming-rewind heuristic matches it exactly on any short clip
    /// (`time < 2.0 && duration < 60`), structurally breaking `loop` on
    /// MSE-backed media. Consumed-and-cleared at the top of `seek()`.
    loop_restart_seek: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#current-playback-position>
    current_playback_position: Cell<f64>,
    /// Absolute file offset of the next byte the demuxer expects: the fetch
    /// offset plus every byte successfully pushed into the player since.
    bytes_fed: Cell<u64>,
    /// Set when a need-data edge was consumed while a fetch was still
    /// in-flight (nothing to resume at that point). gst's need-data is
    /// edge-triggered on the queue full->empty transition: if the fetch is
    /// later Backoff-cancelled, no second edge will fire, so the cancel
    /// path itself must perform the resume refetch (measured: without this
    /// pairing, progressive playback starves permanently — multiqueue src
    /// tasks idle in gst_data_queue_pop, appsrc src idle, zero open
    /// connections, consumption frozen mid-stream).
    need_data_edge_consumed: Cell<bool>,
    /// <https://html.spec.whatwg.org/multipage/#official-playback-position>
    official_playback_position: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#default-playback-start-position>
    default_playback_start_position: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-volume>
    volume: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-seeking>
    seeking: Cell<bool>,
    /// The latest seek position (in seconds) is used to distinguish whether the seek request was
    /// initiated by a script or by the user agent itself, rather than by the media engine and to
    /// abort other running instance of the `seek` algorithm.
    current_seek_position: Cell<f64>,
    /// <https://html.spec.whatwg.org/multipage/#concept-media-muted-state>
    /// > Each media element has a muted state, which is either true, false,
    /// > or "default"; it is initially "default".
    /// We model "default" as None
    muted_state: Cell<Option<bool>>,
    /// Loading state from source, if any.
    load_state: Cell<LoadState>,
    source_children_pointer: DomRefCell<Option<SourceChildrenPointer>>,
    current_source_child: MutNullableDom<HTMLSourceElement>,
    /// URL of the media resource, if any.
    #[no_trace]
    resource_url: DomRefCell<Option<ServoUrl>>,
    /// Set when the resource fetch was deferred because the element is not
    /// connected to a document and playback was never requested. Insertion
    /// or a play() call re-runs resource selection.
    resource_deferred: Cell<bool>,
    /// Set once play() is first requested: playback-intent elements get their
    /// player even while detached (`new Audio(url).play()` pattern).
    playback_requested: Cell<bool>,
    /// URL of the media resource, if the resource is set through the src_object attribute and it
    /// is a blob.
    #[no_trace]
    blob_url: DomRefCell<Option<ServoUrl>>,
    /// Attached MediaSource, when this element's source is a MediaSource object URL.
    media_source: DomRefCell<Option<Dom<crate::dom::media::mediasource::MediaSource>>>,
    /// Cross-thread MSE association: set when attached through a serialized
    /// MediaSourceHandle whose MediaSource lives in another script thread.
    #[no_trace]
    #[ignore_malloc_size_of = "cross-thread shared core, Arc-owned"]
    mse_core: DomRefCell<Option<std::sync::Arc<crate::dom::media::core::MediaSourceCore>>>,
    /// <https://html.spec.whatwg.org/multipage/#dom-media-played>
    played: DomRefCell<TimeRangesContainer>,
    // https://html.spec.whatwg.org/multipage/#dom-media-audiotracks
    audio_tracks_list: MutNullableDom<AudioTrackList>,
    // https://html.spec.whatwg.org/multipage/#dom-media-videotracks
    video_tracks_list: MutNullableDom<VideoTrackList>,
    /// <https://html.spec.whatwg.org/multipage/#list-of-text-tracks>
    text_tracks_list: MutNullableDom<TextTrackList>,
    /// Time of last timeupdate notification.
    next_timeupdate_event: Cell<Instant>,
    /// Latest fetch request context.
    current_fetch_context: RefCell<Option<HTMLMediaElementFetchContext>>,
    /// Media controls id.
    /// In order to workaround the lack of privileged JS context, we secure the
    /// the access to the "privileged" document.servoGetMediaControls(id) API by
    /// keeping a whitelist of media controls identifiers.
    media_controls_id: DomRefCell<Option<String>>,
    /// <https://html.spec.whatwg.org/multipage/#did-perform-automatic-track-selection>
    did_perform_automatic_track_selection: Cell<bool>,
    /// Used to track the
    /// <https://html.spec.whatwg.org/multipage/#current-playback-position>
    /// when
    /// <https://html.spec.whatwg.org/multipage/#time-marches-on>
    /// was last invoked (if any)
    position_when_time_marches_on_ran: Cell<Option<f64>>,
    /// <https://html.spec.whatwg.org/multipage/#list-of-newly-introduced-cues>
    newly_introduced_cues: DomRefCell<Vec<Dom<TextTrackCue>>>,
    shadow_tree: DomRefCell<Option<ShadowTree>>,
}

/// <https://html.spec.whatwg.org/multipage/#dom-media-networkstate>
#[derive(Clone, Copy, JSTraceable, MallocSizeOf, PartialEq)]
#[repr(u8)]
pub(crate) enum NetworkState {
    Empty = HTMLMediaElementConstants::NETWORK_EMPTY as u8,
    Idle = HTMLMediaElementConstants::NETWORK_IDLE as u8,
    Loading = HTMLMediaElementConstants::NETWORK_LOADING as u8,
    NoSource = HTMLMediaElementConstants::NETWORK_NO_SOURCE as u8,
}

/// <https://html.spec.whatwg.org/multipage/#dom-media-readystate>
#[derive(Clone, Copy, Debug, JSTraceable, MallocSizeOf, PartialEq, PartialOrd)]
#[repr(u8)]
#[expect(clippy::enum_variant_names)] // Clippy warning silenced here because these names are from the specification.
pub(crate) enum ReadyState {
    HaveNothing = HTMLMediaElementConstants::HAVE_NOTHING as u8,
    HaveMetadata = HTMLMediaElementConstants::HAVE_METADATA as u8,
    HaveCurrentData = HTMLMediaElementConstants::HAVE_CURRENT_DATA as u8,
    HaveFutureData = HTMLMediaElementConstants::HAVE_FUTURE_DATA as u8,
    HaveEnoughData = HTMLMediaElementConstants::HAVE_ENOUGH_DATA as u8,
}

/// <https://html.spec.whatwg.org/multipage/#direction-of-playback>
#[derive(Clone, Copy, PartialEq)]
enum PlaybackDirection {
    Forwards,
    Backwards,
}

/// Used to determine whether the current playback position was changed
/// during normal playback or not in
/// <https://html.spec.whatwg.org/multipage/#time-marches-on>
#[derive(Clone, Copy, Default, MallocSizeOf, PartialEq)]
enum PlaybackPositionWasMoved {
    #[default]
    ExplicitMove,
    NormalPlayback,
}

/// Holds handles to all slots in the UA shadow tree
#[derive(Clone, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct ShadowTree {
    cue_container: Dom<Element>,
}

impl UAShadowRoot<ShadowTree> for HTMLMediaElement {
    fn store_for_shadow_tree(&self, cx: &mut JSContext, shadow_root: DomRoot<ShadowRoot>) {
        let root = self.create_element_in_ua_shadowroot(cx, local_name!("div"));
        root.SetClassName(cx, DOMString::from_static("root"));
        shadow_root
            .upcast::<Node>()
            .AppendChild(cx, root.upcast::<Node>())
            .unwrap();

        let cue_container = self.create_element_in_ua_shadowroot(cx, local_name!("div"));
        cue_container.SetClassName(cx, DOMString::from_static("cue-container"));
        root.upcast::<Node>()
            .AppendChild(cx, cue_container.upcast::<Node>())
            .unwrap();

        let script = self.create_element_in_ua_shadowroot(cx, local_name!("script"));
        // This is our hacky way to temporarily workaround the lack of a privileged
        // JS context.
        // The media controls UI accesses the document.servoGetMediaControls(id) API
        // to get an instance to the media controls ShadowRoot.
        // `id` needs to match the internally generated UUID assigned to a media element.
        let id = Uuid::new_v4().to_string();
        let document = self.owner_document();
        document.register_media_controls(&id, &shadow_root);
        let media_controls_script = MEDIA_CONTROL_JS.replace("@@@id@@@", &id);
        *self.media_controls_id.borrow_mut() = Some(id);
        script
            .upcast::<Node>()
            .set_text_content_for_element(cx, Some(DOMString::from(media_controls_script)));
        if let Err(e) = shadow_root
            .upcast::<Node>()
            .AppendChild(cx, script.upcast::<Node>())
        {
            warn!("Could not render media controls {:?}", e);
            return;
        }

        let style = self.create_element_in_ua_shadowroot(cx, local_name!("style"));

        style
            .upcast::<Node>()
            .set_text_content_for_element(cx, Some(DOMString::from(MEDIA_CONTROL_CSS)));

        if let Err(e) = shadow_root
            .upcast::<Node>()
            .AppendChild(cx, style.upcast::<Node>())
        {
            warn!("Could not render media controls {:?}", e);
        }

        let _ = self.shadow_tree.borrow_mut().insert(ShadowTree {
            cue_container: cue_container.as_traced(),
        });
    }

    fn borrow_for_shadow_tree(&self) -> Ref<'_, Option<ShadowTree>> {
        self.shadow_tree.borrow()
    }
}

impl HTMLMediaElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> Self {
        Self {
            htmlelement: HTMLElement::new_inherited(tag_name, prefix, document),
            network_state: Cell::new(NetworkState::Empty),
            ready_state: Cell::new(ReadyState::HaveNothing),
            advance_after_metadata: Cell::new(false),
            src_object: Default::default(),
            current_src: Default::default(),
            generation_id: Cell::new(0),
            fired_loadeddata_event: Cell::new(false),
            error: Default::default(),
            paused: Cell::new(true),
            evicted_offscreen: Cell::new(false),
            evicted_resume_position: Cell::new(-1.0),
            default_playback_rate: Cell::new(1.0),
            playback_rate: Cell::new(1.0),
            muted_state: Default::default(),
            load_state: Cell::new(LoadState::NotLoaded),
            source_children_pointer: DomRefCell::new(None),
            current_source_child: Default::default(),
            // FIXME(nox): Why is this initialised to true?
            autoplaying: Cell::new(true),
            delaying_the_load_event_flag: Default::default(),
            pending_play_promises: Default::default(),
            in_flight_play_promises_queue: Default::default(),
            player: Default::default(),
            player_memory_association: Default::default(),
            video_renderer: Arc::new(Mutex::new(MediaFrameRenderer::new(
                document.webview_id(),
                document.window().paint_api().clone(),
                document.window().get_player_context(),
            ))),
            frame_dirty_key: Cell::new(None),
            audio_renderer: Default::default(),
            event_handler: Default::default(),
            show_poster: Cell::new(true),
            duration: Cell::new(f64::NAN),
            duration_growth_count: Cell::new(0),
            last_backward_reset: std::cell::Cell::new(None),
            loop_restart_seek: Cell::new(false),
            current_playback_position: Cell::new(0.),
            bytes_fed: Cell::new(0),
            need_data_edge_consumed: Cell::new(false),
            official_playback_position: Cell::new(0.),
            default_playback_start_position: Cell::new(0.),
            volume: Cell::new(1.0),
            seeking: Cell::new(false),
            current_seek_position: Cell::new(f64::NAN),
            resource_url: DomRefCell::new(None),
            resource_deferred: Cell::new(false),
            playback_requested: Cell::new(false),
            media_source: DomRefCell::new(None),
            mse_core: DomRefCell::new(None),
            blob_url: DomRefCell::new(None),
            played: DomRefCell::new(TimeRangesContainer::default()),
            audio_tracks_list: Default::default(),
            video_tracks_list: Default::default(),
            text_tracks_list: Default::default(),
            next_timeupdate_event: Cell::new(Instant::now() + Duration::from_millis(250)),
            current_fetch_context: RefCell::new(None),
            media_controls_id: DomRefCell::new(None),
            did_perform_automatic_track_selection: Default::default(),
            position_when_time_marches_on_ran: Default::default(),
            newly_introduced_cues: Default::default(),
            shadow_tree: Default::default(),
        }
    }

    pub(crate) fn network_state(&self) -> NetworkState {
        self.network_state.get()
    }

    pub(crate) fn get_ready_state(&self) -> ReadyState {
        self.ready_state.get()
    }

    fn media_type_id(&self) -> HTMLMediaElementTypeId {
        match self.upcast::<Node>().type_id() {
            NodeTypeId::Element(ElementTypeId::HTMLElement(
                HTMLElementTypeId::HTMLMediaElement(media_type_id),
            )) => media_type_id,
            _ => unreachable!(),
        }
    }

    fn update_media_state(&self) {
        let is_playing = self
            .player
            .borrow()
            .as_ref()
            .is_some_and(|player| !player.lock().unwrap().paused());

        // Backend pipeline control must key off playback *intent*, not data
        // availability. The spec's potentially-playing concept excludes a
        // "blocked" media element (readyState <= HaveCurrentData), but blocked
        // is precisely when the pipeline must keep pulling data — pausing the
        // backend then deadlocks stream startup: no data flows because the
        // pipeline is paused, and the pipeline stays paused because no data
        // flows. Chromium/Firefox never gate the pipeline on buffered data;
        // starvation surfaces as waiting events, not pipeline state.
        let playback_intended = !self.paused.get() &&
            !self.ended_playback(LoopCondition::Included) &&
            self.error.get().is_none();

        if playback_intended && !is_playing {
            eprintln!(
                "[mse] update_media_state PLAY paused={} ended={} err={}",
                self.paused.get(),
                self.ended_playback(LoopCondition::Included),
                self.error.get().is_some()
            );
            if let Some(ref player) = *self.player.borrow() {
                let player = player.lock().unwrap();

                if let Err(error) = player.set_playback_rate(self.playback_rate.get()) {
                    warn!("Could not set the playback rate: {error:?}");
                }
                if let Err(error) = player.set_volume(self.volume.get()) {
                    warn!("Could not set the volume: {error:?}");
                }
                if let Err(error) = player.play() {
                    error!("Could not play media: {error:?}");
                }
            }
        } else if !playback_intended && is_playing {
            eprintln!(
                "[mse] update_media_state PAUSE paused={} ended={} err={}",
                self.paused.get(),
                self.ended_playback(LoopCondition::Included),
                self.error.get().is_some()
            );
            if let Some(ref player) = *self.player.borrow() {
                if let Err(error) = player.lock().unwrap().pause() {
                    error!("Could not pause player: {error:?}");
                }
            }
        }

        self.update_keep_alive();
    }

    /// <https://html.spec.whatwg.org/multipage/#playing-the-media-resource>
    /// > Media elements must not stop playing just because all references to them have been
    /// > removed; only once a media element is in a state where no further audio could ever be
    /// > played by that element may the element be garbage collected.
    fn should_keep_alive(&self) -> bool {
        let document = self.owner_document();
        if !document.is_active() || document.is_prompting_or_unloading() {
            return false;
        }

        if self.evicted_offscreen.get() {
            return true;
        }

        if self.in_error_state() {
            return false;
        }

        if self.ended_playback(LoopCondition::Included) {
            return false;
        }

        if !self.Paused() {
            return true;
        }

        if self.eligible_for_autoplay() {
            return true;
        }

        false
    }

    pub(crate) fn update_keep_alive(&self) {
        let document = self.owner_document();
        if self.should_keep_alive() {
            document.register_active_media_element(self);
        } else {
            document.unregister_active_media_element(self);
        }
    }

    pub(crate) fn clean_up_on_document_unload(&self, unloading_doc: &Document, no_gc: &NoGC) {
        if &*self.owner_document() != unloading_doc {
            return;
        }
        self.paused.set(true);
        if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() {
            current_fetch_context.cancel(CancelReason::Abort);
        }
        self.reset_media_player(no_gc);
    }

    /// Marks that element as delaying the load event or not.
    ///
    /// Nothing happens if the element was already delaying the load event and
    /// we pass true to that method again.
    ///
    /// <https://html.spec.whatwg.org/multipage/#delaying-the-load-event-flag>
    fn delay_load_event(&self, cx: &mut JSContext, delay: bool) {
        let blocker = &self.delaying_the_load_event_flag;

        if delay {
            if blocker.borrow().is_none() {
                *blocker.borrow_mut() =
                    Some(LoadBlocker::new(&self.owner_document(), LoadType::Media));
            }
        } else {
            LoadBlocker::terminate(cx, blocker);
        }
    }

    pub(crate) fn cue_container(&self, cx: &mut JSContext) -> DomRoot<Element> {
        self.shadow_tree(cx).cue_container.as_rooted()
    }

    /// <https://html.spec.whatwg.org/multipage/#time-marches-on>
    fn current_and_other_cues<'no_gc>(
        &self,
        no_gc: &'no_gc NoGC,
        text_tracks_list: &TextTrackList,
    ) -> (
        Vec<UnrootedDom<'no_gc, TextTrackCue>>,
        Vec<UnrootedDom<'no_gc, TextTrackCue>>,
    ) {
        // Step 1. Let current cues be a list of cues,
        // initialized to contain all the cues of all the hidden or
        // showing text tracks of the media element (not the disabled ones)
        // whose start times are less than or equal to the current playback position
        // and whose end times are greater than the current playback position.
        // Step 2. Let other cues be a list of cues, initialized to contain
        // all the cues of hidden and showing text tracks of the media element
        // that are not present in current cues.
        let current_playback_position = self.current_playback_position.get();
        text_tracks_list
            .iter(no_gc)
            .filter(|text_track| text_track.Mode() != TextTrackMode::Disabled)
            .flat_map(|text_track| text_track.cues(no_gc))
            .partition(|cue| {
                cue.start_time() <= current_playback_position &&
                    cue.end_time() > current_playback_position
            })
    }

    /// <https://html.spec.whatwg.org/multipage/#time-marches-on>
    fn time_marches_on(&self, cx: &mut JSContext, playback_was_moved: PlaybackPositionWasMoved) {
        let playback_was_moved_monotonic_increase =
            playback_was_moved == PlaybackPositionWasMoved::NormalPlayback;

        // Step 1. Let current cues be a list of cues, initialized to contain all the cues of all
        // the hidden or showing text tracks of the media element (not the disabled ones) whose
        // start times are less than or equal to the current playback position and whose end times
        // are greater than the current playback position.
        //
        // Step 2. Let other cues be a list of cues, initialized to contain all the cues of hidden
        // and showing text tracks of the media element that are not present in current cues.
        let text_tracks_list = self.TextTracks(cx);
        let (current_cues, other_cues) = self.current_and_other_cues(cx.no_gc(), &text_tracks_list);

        // Step 3. Let last time be the current playback position at the time this algorithm was
        // last run for this media element, if this is not the first time it has run.
        let current_playback_position = self.current_playback_position.get();
        let last_time = self.position_when_time_marches_on_ran.get();
        self.position_when_time_marches_on_ran
            .set(Some(current_playback_position));

        // Step 4. If the current playback position has, since the last time this algorithm was run,
        // only changed through its usual monotonic increase during normal playback, then let missed
        // cues be the list of cues in other cues whose start times are greater than or equal to
        // last time and whose end times are less than or equal to the current playback position.
        // Otherwise, let missed cues be an empty list.
        //
        // Step 5. Remove all the cues in missed cues that are also in the media element's list of
        // newly introduced cues, and then empty the element's list of newly introduced cues.
        let missed_cues =
            if playback_was_moved_monotonic_increase && let Some(last_time) = last_time {
                let newly_introduced_cues: Vec<DomRoot<TextTrackCue>> =
                    std::mem::take(&mut *self.newly_introduced_cues.safe_borrow_mut(cx.no_gc()))
                        .iter()
                        .map(|cue| cue.as_rooted())
                        .collect();
                other_cues
                    .iter()
                    .filter(|cue| {
                        cue.start_time() >= last_time &&
                            cue.end_time() <= current_playback_position &&
                            !newly_introduced_cues
                                .iter()
                                .any(|newly_cue| **newly_cue == ****cue)
                    })
                    .map(|cue| cue.as_rooted())
                    .collect()
            } else {
                self.newly_introduced_cues
                    .safe_borrow_mut(cx.no_gc())
                    .clear();
                vec![]
            };

        // Step 6. If the time was reached through the usual monotonic increase of the current
        // playback position during normal playback, and if the user agent has not fired a
        // timeupdate event at the element in the past 15 to 250ms and is not still running event
        // handlers for such an event, then the user agent must queue a media element task given the
        // media element to fire an event named timeupdate at the element.
        if playback_was_moved_monotonic_increase &&
            Instant::now() > self.next_timeupdate_event.get()
        {
            self.queue_media_element_task_to_fire_event(atom!("timeupdate"));
            self.next_timeupdate_event
                .set(Instant::now() + Duration::from_millis(250));
        }

        // Step 7. If all of the cues in current cues have their text track cue active flag set,
        // none of the cues in other cues have their text track cue active flag set, and missed cues
        // is empty, then return.
        if current_cues.iter().all(|cue| cue.is_active()) &&
            !other_cues.iter().any(|cue| cue.is_active()) &&
            missed_cues.is_empty()
        {
            return;
        }

        let current_cues: Vec<DomRoot<TextTrackCue>> =
            current_cues.iter().map(|cue| cue.as_rooted()).collect();
        let other_cues: Vec<DomRoot<TextTrackCue>> =
            other_cues.iter().map(|cue| cue.as_rooted()).collect();

        // Step 8. If the time was reached through the usual monotonic increase of the current
        // playback position during normal playback, and there are cues in other cues that have
        // their text track cue pause-on-exit flag set and that either have their text track cue
        // active flag set or are also in missed cues, then immediately pause the media element.
        if playback_was_moved_monotonic_increase &&
            other_cues.iter().any(|cue| {
                cue.PauseOnExit() &&
                    (cue.is_active() || missed_cues.iter().any(|missed_cue| missed_cue == cue))
            })
        {
            self.Pause(cx);
        }

        // Step 9. Let events be a list of tasks, initially empty. Each task in this list will be
        // associated with a text track, a text track cue, and a time, which are used to sort the
        // list before the tasks are queued. Let affected tracks be a list of text tracks, initially
        // empty. When the steps below say to prepare an event named event for a text track cue
        // target with a time time, the user agent must run these steps:
        let mut events: Vec<(f64, (Atom, DomRoot<TextTrackCue>))> = vec![];
        let no_gc = cx.no_gc();
        let mut affected_tracks = vec![];
        // https://html.spec.whatwg.org/multipage/#prepare-an-event
        let mut prepare_an_event =
            |time: f64, event: Atom, text_track_cue: DomRoot<TextTrackCue>| {
                // Step 1. Let track be the text track with which the text track cue target is associated.
                let track = text_track_cue
                    .get_text_track()
                    .expect("Must always have an associated text track");
                // Step 2. Create a task to fire an event named event at target.
                //
                // We create the task in the for-loops below

                // Step 3. Add the newly created task to events, associated with the time time,
                // the text track track, and the text track cue target.
                events.push((time, (event, text_track_cue)));
                // Step 4. Add track to affected tracks.
                affected_tracks.push(track.as_unrooted(no_gc));
            };

        // Step 10. For each text track cue in missed cues, prepare an event named enter for the
        // TextTrackCue object with the text track cue start time.
        for text_track_cue in &missed_cues {
            prepare_an_event(
                text_track_cue.start_time(),
                atom!("enter"),
                text_track_cue.clone(),
            );
        }

        // Step 11. For each text track cue in other cues that either has its text track cue active
        // flag set or is in missed cues, prepare an event named exit for the TextTrackCue object
        // with the later of the text track cue end time and the text track cue start time.
        for text_track_cue in &other_cues {
            if text_track_cue.is_active() || missed_cues.iter().any(|cue| cue == text_track_cue) {
                prepare_an_event(
                    text_track_cue.start_time().max(text_track_cue.end_time()),
                    atom!("exit"),
                    text_track_cue.clone(),
                );
            }
        }

        // Step 12. For each text track cue in current cues that does not have its text track cue
        // active flag set, prepare an event named enter for the TextTrackCue object with the text
        // track cue start time.
        for text_track_cue in &current_cues {
            if !text_track_cue.is_active() {
                prepare_an_event(
                    text_track_cue.start_time(),
                    atom!("enter"),
                    text_track_cue.clone(),
                );
            }
        }

        // Step 13. Sort the tasks in events in ascending time order (tasks with earlier times first).
        events.sort_by(|(a_time, _), (b_time, _)| a_time.total_cmp(b_time));

        // Step 14. Queue a media element task given the media element for each task in events,
        // in list order.
        for (_, (event, text_track_cue)) in events {
            let target = Trusted::new(&*text_track_cue);

            self.owner_global()
                .task_manager()
                .media_element_task_source()
                .queue(task!(queue_event: move |cx| {
                    target.root().upcast::<EventTarget>().fire_event(cx, event);
                }));
        }

        // Step 15. Sort affected tracks in the same order as the text tracks appear in the media
        // element's list of text tracks, and remove duplicates.
        let affected_tracks: Vec<DomRoot<TextTrack>> = text_tracks_list
            .iter(cx.no_gc())
            .filter(|text_track| affected_tracks.contains(text_track))
            .map(|text_track| text_track.as_rooted())
            .collect();

        // Step 16. For each text track in affected tracks, in the list order, queue a media element
        // task given the media element to fire an event named cuechange at the TextTrack object,
        // and, if the text track has a corresponding track element, to then fire an event named
        // cuechange at the track element as well.
        for text_track in &affected_tracks {
            let text_track = Trusted::new(&**text_track);

            self.owner_global()
                .task_manager()
                .media_element_task_source()
                .queue(task!(queue_event: move |cx| {
                    let text_track = text_track.root();
                    text_track.upcast::<EventTarget>().fire_event(cx, atom!("cuechange"));

                    if let Some(track_element) = text_track.associated_track() {
                        track_element.upcast::<EventTarget>().fire_event(cx, atom!("cuechange"));
                    }
                }));
        }

        // Step 17. Set the text track cue active flag of all the cues in the current cues,
        // and unset the text track cue active flag of all the cues in the other cues.
        for text_track_cue in current_cues {
            text_track_cue.set_active(true);
        }
        for text_track_cue in other_cues {
            text_track_cue.set_active(false);
        }

        // Step 18. Run the rules for updating the text track rendering of each of the text tracks
        // in affected tracks that are showing, providing the text track's text track language as
        // the fallback language if it is not the empty string. For example, for text tracks based
        // on WebVTT, the rules for updating the display of WebVTT text tracks. [WEBVTT]
        //
        // TODO(https://github.com/whatwg/html/issues/12994): Figure out how to pass in language
        // as well as handling multiple text tracks with different updating rules
        RulesForUpdatingTheTextTrackRendering::WebVTT.run(
            cx,
            self,
            affected_tracks,
            None,
            ShouldResetRenderingControls::No,
        );
    }

    /// <https://html.spec.whatwg.org/multipage/#internal-play-steps>
    /// Memory management: automatically pause video playback when the element is far
    /// outside the viewport, and resume playback when it approaches the viewport again.
    /// Hysteresis bands prevent pause/resume thrashing near the viewport edge; content
    /// inside or near the viewport is never affected.
    pub(crate) fn check_offscreen_eviction(&self, cx: &mut JSContext) {
        if !self.is::<HTMLVideoElement>() {
            return;
        }
        let rect = self.upcast::<Node>().border_box(cx).unwrap_or_default();
        let vh = f64::from(self.owner_window().InnerHeight());
        if vh <= 0.0 {
            return;
        }
        let top = rect.origin.y.to_f64_px();
        let bottom = top + rect.size.height.to_f64_px();

        if self.evicted_offscreen.get() {
            // Resume once the element re-enters the near-viewport band.
            if top < vh * 1.5 && bottom > -vh * 0.5 {
                self.evicted_offscreen.set(false);
                // Player was torn down on eviction; rebuild it from the resource.
                self.invoke_resource_selection_algorithm(cx);
                self.internal_play_steps(cx);
            }
            return;
        }

        if self.Paused() {
            return;
        }
        // Evict when the element is entirely beyond the far bands: pause, then
        // fully tear down the media pipeline — pausing alone does not release the
        // decoder/backend memory (measured: pause leaves per-player cost resident).
        if top > vh * 3.0 || bottom < -vh * 2.0 {
            self.evicted_offscreen.set(true);
            self.evicted_resume_position
                .set(self.current_playback_position.get());
            self.internal_pause_steps();
            let no_gc = cx.no_gc();
            self.reset_media_player(no_gc);
        }
    }

    fn internal_play_steps(&self, cx: &mut JSContext) {
        self.playback_requested.set(true);
        // Step 1. If the media element's networkState attribute has the value NETWORK_EMPTY, invoke
        // the media element's resource selection algorithm.
        // Feather: also re-run it when no player exists — the dormant-path
        // early returns above leave networkState at Idle, so the Empty check
        // alone would never rebuild the deferred player.
        if self.network_state.get() == NetworkState::Empty ||
            self.player.borrow().is_none()
        {
            self.invoke_resource_selection_algorithm(cx);
        }

        // Step 2. If the playback has ended and the direction of playback is forwards, seek to the
        // earliest possible position of the media resource.
        // Generally "ended" and "looping" are exclusive. Here, the loop attribute is ignored to
        // seek back to start in case loop was set after playback ended.
        // <https://github.com/whatwg/html/issues/4487>
        if self.ended_playback(LoopCondition::Ignored) &&
            self.direction_of_playback() == PlaybackDirection::Forwards
        {
            self.seek(
                self.earliest_possible_position(),
                /* approximate_for_speed */ false,
            );
        }

        let state = self.ready_state.get();

        // Step 3. If the media element's paused attribute is true, then:
        if self.Paused() {
            // Step 3.1. Change the value of paused to false.
            self.paused.set(false);

            // Step 3.2. If the show poster flag is true, set the element's show poster flag to
            // false and run the time marches on steps.
            if self.show_poster.get() {
                self.show_poster.set(false);
                self.time_marches_on(cx, PlaybackPositionWasMoved::NormalPlayback);
            }

            // Step 3.3. Queue a media element task given the media element to fire an event named
            // play at the element.
            self.queue_media_element_task_to_fire_event(atom!("play"));

            // Step 3.4. If the media element's readyState attribute has the value HAVE_NOTHING,
            // HAVE_METADATA, or HAVE_CURRENT_DATA, queue a media element task given the media
            // element to fire an event named waiting at the element. Otherwise, the media element's
            // readyState attribute has the value HAVE_FUTURE_DATA or HAVE_ENOUGH_DATA: notify about
            // playing for the element.
            match state {
                ReadyState::HaveNothing |
                ReadyState::HaveMetadata |
                ReadyState::HaveCurrentData => {
                    self.queue_media_element_task_to_fire_event(atom!("waiting"));
                },
                ReadyState::HaveFutureData | ReadyState::HaveEnoughData => {
                    self.notify_about_playing();
                },
            }
        }
        // Step 4. Otherwise, if the media element's readyState attribute has the value
        // HAVE_FUTURE_DATA or HAVE_ENOUGH_DATA, take pending play promises and queue a media
        // element task given the media element to resolve pending play promises with the
        // result.
        else if state == ReadyState::HaveFutureData || state == ReadyState::HaveEnoughData {
            self.take_pending_play_promises(Ok(()));

            let this = Trusted::new(self);
            let generation_id = self.generation_id.get();

            self.owner_global()
                .task_manager()
                .media_element_task_source()
                .queue(task!(resolve_pending_play_promises: move |cx| {
                    let this = this.root();
                    if generation_id != this.generation_id.get() {
                        return;
                    }

                    this.fulfill_in_flight_play_promises(cx, |_| {});
                }));
        }

        // Step 5. Set the media element's can autoplay flag to false.
        self.autoplaying.set(false);

        self.update_media_state();
    }

    /// <https://html.spec.whatwg.org/multipage/#internal-pause-steps>
    fn internal_pause_steps(&self) {
        // Step 1. Set the media element's can autoplay flag to false.
        self.autoplaying.set(false);

        // Step 2. If the media element's paused attribute is false, run the following steps:
        if !self.Paused() {
            // Step 2.1. Change the value of paused to true.
            self.paused.set(true);

            // Step 2.2. Take pending play promises and let promises be the result.
            self.take_pending_play_promises(Err(Error::Abort(Some(
                "Media element was paused".into(),
            ))));

            // Step 2.3. Queue a media element task given the media element and the following steps:
            let this = Trusted::new(self);
            let generation_id = self.generation_id.get();

            self.owner_global()
                .task_manager()
                .media_element_task_source()
                .queue(task!(internal_pause_steps: move |cx| {
                    let this = this.root();
                    if generation_id != this.generation_id.get() {
                        return;
                    }

                    this.fulfill_in_flight_play_promises(cx, |cx| {
                        // Step 2.3.1. Fire an event named timeupdate at the element.
                        this.upcast::<EventTarget>().fire_event(cx, atom!("timeupdate"));

                        // Step 2.3.2. Fire an event named pause at the element.
                        this.upcast::<EventTarget>().fire_event(cx, atom!("pause"));

                        // Step 2.3.3. Reject pending play promises with promises and an
                        // "AbortError" DOMException.
                        // Done after running this closure in `fulfill_in_flight_play_promises`.
                    });
                }));

            // Step 2.4. Set the official playback position to the current playback position.
            self.official_playback_position
                .set(self.current_playback_position.get());
        }

        self.update_media_state();
    }

    /// <https://html.spec.whatwg.org/multipage/#allowed-to-play>
    fn is_allowed_to_play(&self) -> bool {
        true
    }

    /// <https://html.spec.whatwg.org/multipage/#notify-about-playing>
    fn notify_about_playing(&self) {
        // Step 1. Take pending play promises and let promises be the result.
        self.take_pending_play_promises(Ok(()));

        // Step 2. Queue a media element task given the element and the following steps:
        let this = Trusted::new(self);
        let generation_id = self.generation_id.get();

        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(notify_about_playing: move |cx| {
                let this = this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                this.fulfill_in_flight_play_promises(cx, |cx| {
                    // Step 2.1. Fire an event named playing at the element.
                    this.upcast::<EventTarget>().fire_event(cx, atom!("playing"));

                    // Step 2.2. Resolve pending play promises with promises.
                    // Done after running this closure in `fulfill_in_flight_play_promises`.
                });
            }));
    }

    /// <https://html.spec.whatwg.org/multipage/#ready-states>
    fn change_ready_state(&self, cx: &mut JSContext, ready_state: ReadyState) {
        let old_ready_state = self.ready_state.get();
        let was_potentially_playing = self.is_potentially_playing();
        self.ready_state.set(ready_state);

        // > When the ready state of a media element whose networkState is not NETWORK_EMPTY changes,
        // > the user agent must follow the steps given below:
        if self.network_state.get() == NetworkState::Empty {
            return;
        }
        if old_ready_state == ready_state {
            return;
        }

        // Step 1. Apply the first applicable set of substeps from the following list:
        match (old_ready_state, ready_state) {
            // => "If the previous ready state was HAVE_NOTHING, and the new ready state is
            // HAVE_METADATA"
            (ReadyState::HaveNothing, ReadyState::HaveMetadata) => {
                // > Queue a media element task given the media element to fire an event named
                // > loadedmetadata at the element.
                self.queue_media_element_task_to_fire_event(atom!("loadedmetadata"));
                return;
            },
            // => "If the previous ready state was HAVE_METADATA and the new ready state is
            // HAVE_CURRENT_DATA or greater"
            (ReadyState::HaveMetadata, new) if new >= ReadyState::HaveCurrentData => {
                // > If this is the first time this occurs for this media element since the load()
                // > algorithm was last invoked, the user agent must queue a media element task given
                // > the media element to fire an event named loadeddata at the element.
                if !self.fired_loadeddata_event.get() {
                    self.fired_loadeddata_event.set(true);

                    let this = Trusted::new(self);
                    let generation_id = self.generation_id.get();

                    self.owner_global()
                        .task_manager()
                        .media_element_task_source()
                        .queue(task!(media_reached_current_data: move |cx| {
                            let this = this.root();
                            if generation_id != this.generation_id.get() {
                                return;
                            }

                            this.upcast::<EventTarget>().fire_event(cx, atom!("loadeddata"));
                            // Once the readyState attribute reaches HAVE_CURRENT_DATA, after the
                            // loadeddata event has been fired, set the element's
                            // delaying-the-load-event flag to false.
                            this.delay_load_event(cx, false);
                        }));
                }

                // > If the new ready state is HAVE_FUTURE_DATA or HAVE_ENOUGH_DATA,
                // > then the relevant steps below must then be run also.
                if new != ReadyState::HaveFutureData && new != ReadyState::HaveEnoughData {
                    return;
                }
            },
            _ => {},
        }
        match (old_ready_state, ready_state) {
            // => "If the previous ready state was HAVE_FUTURE_DATA or more,
            // and the new ready state is HAVE_CURRENT_DATA or less"
            (old, new)
                if old >= ReadyState::HaveFutureData && new <= ReadyState::HaveCurrentData =>
            {
                // > If the media element was potentially playing before its readyState
                // > attribute changed to a value lower than HAVE_FUTURE_DATA,
                // > and the element has not ended playback,
                // > and playback has not stopped due to errors,
                // > paused for user interaction, or paused for in-band content,
                // > the user agent must queue a media element task given the media element
                // > to fire an event named timeupdate at the element,
                // > and queue a media element task given the media element
                // > to fire an event named waiting at the element.
                if was_potentially_playing &&
                    !self.ended_playback(LoopCondition::Included) &&
                    self.error.get().is_none() &&
                    !self.is_paused_for_user_interaction() &&
                    !self.is_paused_for_in_band_content()
                {
                    self.queue_media_element_task_to_fire_event(atom!("timeupdate"));
                    self.queue_media_element_task_to_fire_event(atom!("waiting"));
                }
            },

            // => "If the previous ready state was HAVE_CURRENT_DATA or less,
            // and the new ready state is HAVE_FUTURE_DATA"
            (old, ReadyState::HaveFutureData) if old <= ReadyState::HaveCurrentData => {
                // > The user agent must queue a media element task given the media element to fire an
                // > event named canplay at the element.
                self.queue_media_element_task_to_fire_event(atom!("canplay"));

                // > If the element's paused attribute is false, the user agent must notify about playing
                // > for the element.
                if !self.Paused() {
                    self.notify_about_playing();
                }
            },

            // >= "If the new ready state is HAVE_ENOUGH_DATA"
            (_, ReadyState::HaveEnoughData) => {
                // > If the previous ready state was HAVE_CURRENT_DATA or less,
                // > the user agent must queue a media element task given the media element
                // > to fire an event named canplay at the element, and,
                // > if the element's paused attribute is false, notify about playing for the element.
                if old_ready_state <= ReadyState::HaveCurrentData {
                    self.queue_media_element_task_to_fire_event(atom!("canplay"));
                    if !self.Paused() {
                        self.notify_about_playing();
                    }
                }

                // > The user agent must queue a media element task given the media element to fire an
                // > event named canplaythrough at the element.
                self.queue_media_element_task_to_fire_event(atom!("canplaythrough"));

                // > If the element is not eligible for autoplay,
                // > then the user agent must abort these substeps.
                if !self.eligible_for_autoplay() {
                    self.update_media_state();
                    return;
                }

                // > The user agent may run the following substeps:
                if self.eligible_for_autoplay() {
                    // Step 1. Set the paused attribute to false.
                    self.paused.set(false);

                    // Step 2. If the element's show poster flag is true, set it to false and run the
                    // time marches on steps.
                    if self.show_poster.get() {
                        self.show_poster.set(false);
                        self.time_marches_on(cx, PlaybackPositionWasMoved::NormalPlayback);
                    }

                    // Step 3. Queue a media element task given the element to fire an event named play
                    // at the element.
                    self.queue_media_element_task_to_fire_event(atom!("play"));

                    // Step 4. Notify about playing for the element.
                    self.notify_about_playing();
                }

                // > Alternatively, if the element is a video element,
                // > the user agent may start observing whether the element intersects the viewport.
                // > When the element starts intersecting the viewport,
                // > if the element is still eligible for autoplay, run the substeps above.
                // > Optionally, when the element stops intersecting the viewport,
                // > if the can autoplay flag is still true and the autoplay attribute
                // > is still specified, run the following substeps:
                // TODO
            },

            _ => (),
        }

        self.update_media_state();
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn invoke_resource_selection_algorithm(&self, cx: &mut JSContext) {
        // Step 1. Set the element's networkState attribute to the NETWORK_NO_SOURCE value.
        self.network_state.set(NetworkState::NoSource);

        // Step 2. Set the element's show poster flag to true.
        self.show_poster.set(true);

        // Step 3. Set the media element's delaying-the-load-event flag to true (this delays the
        // load event).
        self.delay_load_event(cx, true);

        // Step 4. Await a stable state, allowing the task that invoked this algorithm to continue.
        // If the resource selection mode in the synchronous section is
        // "attribute", the URL of the resource to fetch is relative to the
        // media element's node document when the src attribute was last
        // changed, which is why we need to pass the base URL in the task
        // right here.
        let task = MediaElementMicrotask::ResourceSelection {
            elem: Dom::from_ref(self),
            generation_id: self.generation_id.get(),
            base_url: self.owner_document().base_url(),
        };

        // FIXME(nox): This will later call the resource_selection_algorithm_sync
        // method from below, if microtasks were trait objects, we would be able
        // to put the code directly in this method, without the boilerplate
        // indirections.
        ScriptThread::await_stable_state(cx, Box::new(task));
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn resource_selection_algorithm_sync(&self, cx: &mut JSContext, base_url: ServoUrl) {
        // TODO Step 5. If the media element's blocked-on-parser flag is false, then populate the
        // list of pending text tracks.
        // FIXME(ferjm): Implement blocked_on_parser logic
        // https://html.spec.whatwg.org/multipage/#blocked-on-parser
        // FIXME(nox): Maybe populate the list of pending text tracks.

        enum Mode {
            Object,
            Attribute(String),
            Children(DomRoot<HTMLSourceElement>),
        }

        // Step 6.
        let mode = if self.src_object.borrow().is_some() {
            // If the media element has an assigned media provider object, then let mode be object.
            Mode::Object
        } else if let Some(src) = self
            .upcast::<Element>()
            .get_attribute_string_value(&local_name!("src"))
        {
            // Otherwise, if the media element has no assigned media provider object but has a src
            // attribute, then let mode be attribute.
            Mode::Attribute(src)
        } else if let Some(source) = self
            .upcast::<Node>()
            .children_unrooted(cx.no_gc())
            .find_map(UnrootedDom::downcast::<HTMLSourceElement>)
        {
            // Otherwise, if the media element does not have an assigned media provider object and
            // does not have a src attribute, but does have a source element child, then let mode be
            // children and let candidate be the first such source element child in tree order.
            Mode::Children(source.as_rooted())
        } else {
            // Otherwise, the media element has no assigned media provider object and has neither a
            // src attribute nor a source element child:
            self.load_state.set(LoadState::NotLoaded);

            // Step 6.none.1. Set the networkState to NETWORK_EMPTY.
            self.network_state.set(NetworkState::Empty);

            // Step 6.none.2. Set the element's delaying-the-load-event flag to false. This stops
            // delaying the load event.
            self.delay_load_event(cx, false);

            // Step 6.none.3. End the synchronous section and return.
            return;
        };

        // Step 7. Set the media element's networkState to NETWORK_LOADING.
        self.network_state.set(NetworkState::Loading);

        // Step 8. Queue a media element task given the media element to fire an event named
        // loadstart at the media element.
        self.queue_media_element_task_to_fire_event(atom!("loadstart"));

        // Step 9. Run the appropriate steps from the following list:
        match mode {
            Mode::Object => {
                // => "If mode is object"
                self.load_from_src_object(cx);
            },
            Mode::Attribute(src) => {
                // => "If mode is attribute"
                self.load_from_src_attribute(cx, base_url, &src);
            },
            Mode::Children(source) => {
                // => "Otherwise (mode is children)""
                self.load_from_source_child(cx, &source);
            },
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn load_from_src_object(&self, cx: &JSContext) {
        self.load_state.set(LoadState::LoadingFromSrcObject);

        // Step 9.object.1. Set the currentSrc attribute to the empty string.
        self.current_src.lock().unwrap().clear();

        // Step 9.object.3. Run the resource fetch algorithm with the assigned media
        // provider object. If that algorithm returns without aborting this one, then the
        // load failed.
        // Note that the resource fetch algorithm itself takes care of the cleanup in case
        // of failure itself.
        self.resource_fetch_algorithm(cx, Resource::Object);
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn load_from_src_attribute(&self, cx: &JSContext, base_url: ServoUrl, src: &str) {
        self.load_state.set(LoadState::LoadingFromSrcAttribute);

        // Step 9.attribute.1. If the src attribute's value is the empty string, then end
        // the synchronous section, and jump down to the failed with attribute step below.
        if src.is_empty() {
            self.queue_dedicated_media_source_failure_steps();
            return;
        }

        // Step 9.attribute.2. Let urlRecord be the result of encoding-parsing a URL given
        // the src attribute's value, relative to the media element's node document when the
        // src attribute was last changed.
        let Ok(url_record) = self
            .owner_document()
            .encoding_parse_a_url_with_base(src, &base_url)
        else {
            self.queue_dedicated_media_source_failure_steps();
            return;
        };

        // Step 9.attribute.3. If urlRecord is not failure, then set the currentSrc
        // attribute to the result of applying the URL serializer to urlRecord.
        *self.current_src.lock().unwrap() = url_record.as_str().into();

        // Step 9.attribute.5. If urlRecord is not failure, then run the resource fetch
        // algorithm with urlRecord. If that algorithm returns without aborting this one,
        // then the load failed.
        // Note that the resource fetch algorithm itself takes care
        // of the cleanup in case of failure itself.
        self.resource_fetch_algorithm(cx, Resource::Url(url_record));
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn load_from_source_child(&self, cx: &JSContext, source: &HTMLSourceElement) {
        self.load_state.set(LoadState::LoadingFromSourceChild);

        // Step 9.children.1. Let pointer be a position defined by two adjacent nodes in the media
        // element's child list, treating the start of the list (before the first child in the list,
        // if any) and end of the list (after the last child in the list, if any) as nodes in their
        // own right. One node is the node before pointer, and the other node is the node after
        // pointer. Initially, let pointer be the position between the candidate node and the next
        // node, if there are any, or the end of the list, if it is the last node.
        *self.source_children_pointer.borrow_mut() =
            Some(SourceChildrenPointer::new(source, false));

        let element = source.upcast::<Element>();

        // Step 9.children.2. Process candidate: If candidate does not have a src attribute, or if
        // its src attribute's value is the empty string, then end the synchronous section, and jump
        // down to the failed with elements step below.
        let Some(src) = element
            .get_attribute_string_value(&local_name!("src"))
            .filter(|value| !value.is_empty())
        else {
            self.load_from_source_child_failure_steps(cx, source);
            return;
        };

        // Step 9.children.3. If candidate has a media attribute whose value does not match the
        // environment, then end the synchronous section, and jump down to the failed with elements
        // step below.
        if let Some(media) = element.get_attribute_string_value(&local_name!("media")) &&
            !MediaList::matches_environment(&element.owner_document(), &media)
        {
            self.load_from_source_child_failure_steps(cx, source);
            return;
        }

        // Step 9.children.4. Let urlRecord be the result of encoding-parsing a URL given
        // candidate's src attribute's value, relative to candidate's node document when the src
        // attribute was last changed.
        let Ok(url_record) = source.owner_document().encoding_parse_a_url(&src) else {
            // Step 9.children.5. If urlRecord is failure, then end the synchronous section,
            // and jump down to the failed with elements step below.
            self.load_from_source_child_failure_steps(cx, source);
            return;
        };

        // Step 9.children.6. If candidate has a type attribute whose value, when parsed as a MIME
        // type (including any codecs described by the codecs parameter, for types that define that
        // parameter), represents a type that the user agent knows it cannot render, then end the
        // synchronous section, and jump down to the failed with elements step below.
        if let Some(type_) = element.get_attribute_string_value(&local_name!("type")) &&
            can_play_type_static(&type_) == SupportsMediaType::No
        {
            self.load_from_source_child_failure_steps(cx, source);
            return;
        }

        // Reset the media player before loading the next source child.
        self.reset_media_player(cx.no_gc());

        self.current_source_child.set(Some(source));

        // Step 9.children.7. Set the currentSrc attribute to the result of applying the URL
        // serializer to urlRecord.
        *self.current_src.lock().unwrap() = url_record.as_str().into();

        // Step 9.children.9. Run the resource fetch algorithm with urlRecord. If that
        // algorithm returns without aborting this one, then the load failed.
        // Note that the resource fetch algorithm itself takes care
        // of the cleanup in case of failure itself.
        self.resource_fetch_algorithm(cx, Resource::Url(url_record));
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn load_from_source_child_failure_steps(&self, cx: &JSContext, source: &HTMLSourceElement) {
        // Step 9.children.10. Failed with elements: Queue a media element task given the media
        // element to fire an event named error at candidate.
        let trusted_this = Trusted::new(self);
        let trusted_source = Trusted::new(source);
        let generation_id = self.generation_id.get();

        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(queue_error_event: move |cx| {
                let this = trusted_this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                let source = trusted_source.root();
                source.upcast::<EventTarget>().fire_event(cx, atom!("error"));
            }));

        // Step 9.children.11. Await a stable state.
        let task = MediaElementMicrotask::SelectNextSourceChild {
            elem: Dom::from_ref(self),
            generation_id: self.generation_id.get(),
        };

        ScriptThread::await_stable_state(cx, Box::new(task));
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn select_next_source_child(&self, cx: &mut JSContext) {
        // Step 9.children.12. Forget the media element's media-resource-specific tracks.
        self.AudioTracks(cx).clear();
        self.VideoTracks(cx).clear();

        // Step 9.children.13. Find next candidate: Let candidate be null.
        let mut source_candidate = None;

        // Step 9.children.14. Search loop: If the node after pointer is the end of the list, then
        // jump to the waiting step below.
        // Step 9.children.15. If the node after pointer is a source element, let candidate be that
        // element.
        // Step 9.children.16. Advance pointer so that the node before pointer is now the node that
        // was after pointer, and the node after pointer is the node after the node that used to be
        // after pointer, if any.
        if let Some(ref source_children_pointer) = *self.source_children_pointer.borrow() {
            // Note that shared implementation between opaque types from
            // `inclusively_following_siblings` and `following_siblings` if not possible due to
            // precise capturing.
            if source_children_pointer.inclusive {
                for next_sibling in source_children_pointer
                    .source_before_pointer
                    .upcast::<Node>()
                    .inclusively_following_siblings()
                {
                    if let Some(next_source) = DomRoot::downcast::<HTMLSourceElement>(next_sibling)
                    {
                        source_candidate = Some(next_source);
                        break;
                    }
                }
            } else {
                for next_sibling in source_children_pointer
                    .source_before_pointer
                    .upcast::<Node>()
                    .following_siblings()
                {
                    if let Some(next_source) = DomRoot::downcast::<HTMLSourceElement>(next_sibling)
                    {
                        source_candidate = Some(next_source);
                        break;
                    }
                }
            };
        }

        // Step 9.children.17. If candidate is null, jump back to the search loop step. Otherwise,
        // jump back to the process candidate step.
        if let Some(source_candidate) = source_candidate {
            self.load_from_source_child(cx, &source_candidate);
            return;
        }

        self.load_state.set(LoadState::WaitingForSource);

        *self.source_children_pointer.borrow_mut() = None;

        // Step 9.children.18. Waiting: Set the element's networkState attribute to the
        // NETWORK_NO_SOURCE value.
        self.network_state.set(NetworkState::NoSource);

        // Step 9.children.19. Set the element's show poster flag to true.
        self.show_poster.set(true);

        // Step 9.children.20. Queue a media element task given the media element to set the
        // element's delaying-the-load-event flag to false. This stops delaying the load event.
        let this = Trusted::new(self);
        let generation_id = self.generation_id.get();

        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(queue_delay_load_event: move |cx| {
                let this = this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                this.delay_load_event(cx, false);
            }));

        // Step 9.children.22. Wait until the node after pointer is a node other than the end of the
        // list. (This step might wait forever.)
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn resource_selection_algorithm_failure_steps(&self, cx: &JSContext) {
        match self.load_state.get() {
            LoadState::LoadingFromSrcObject => {
                // Step 9.object.4. Failed with media provider: Reaching this step indicates that
                // the media resource failed to load. Take pending play promises and queue a media
                // element task given the media element to run the dedicated media source failure
                // steps with the result.
                self.queue_dedicated_media_source_failure_steps();
            },
            LoadState::LoadingFromSrcAttribute => {
                // Step 9.attribute.6. Failed with attribute: Reaching this step indicates that the
                // media resource failed to load or that urlRecord is failure. Take pending play
                // promises and queue a media element task given the media element to run the
                // dedicated media source failure steps with the result.
                self.queue_dedicated_media_source_failure_steps();
            },
            LoadState::LoadingFromSourceChild => {
                // Step 9.children.10. Failed with elements: Queue a media element task given the
                // media element to fire an event named error at candidate.
                if let Some(source) = self.current_source_child.take() {
                    self.load_from_source_child_failure_steps(cx, &source);
                }
            },
            _ => {},
        }
    }

    fn fetch_request(&self, cx: &JSContext, offset: Option<u64>, seek_lock: Option<SeekLock>) {
        // MSE: data arrives via appendBuffer, never the network.
        if self.is_mse_backed() {
            return;
        }
        if self.resource_url.borrow().is_none() && self.blob_url.borrow().is_none() {
            error!("Missing request url");
            if let Some(seek_lock) = seek_lock {
                seek_lock.unlock(/* successful seek */ false);
            }
            self.resource_selection_algorithm_failure_steps(cx);
            return;
        }

        let document = self.owner_document();
        let destination = match self.media_type_id() {
            HTMLMediaElementTypeId::HTMLAudioElement => Destination::Audio,
            HTMLMediaElementTypeId::HTMLVideoElement => Destination::Video,
        };
        let mut headers = HeaderMap::new();
        // A zero-offset fetch is an ordinary full-object GET. Sending
        // `Range: bytes=0-` turns loop restarts into partial-content
        // transactions that HTTP caches generally cannot reuse.
        if offset.unwrap_or(0) != 0 &&
            let Ok(range_header_value) = RangeHeader::bytes(offset.unwrap_or(0)..)
        {
            headers.typed_insert(range_header_value);
        }
        let url = match self.resource_url.borrow().as_ref() {
            Some(url) => url.clone(),
            None => self.blob_url.borrow().as_ref().unwrap().clone(),
        };

        let cors_setting = cors_setting_for_element(self.upcast());
        let global = self.global();
        let url_with_blob_claim = ensure_blob_referenced_by_url_is_kept_alive(&global, url.clone());
        let request = create_a_potential_cors_request_with_claim(
            Some(document.webview_id()),
            url_with_blob_claim,
            destination,
            cors_setting,
            None,
            global.get_referrer(),
        )
        .with_global_scope(&global)
        .headers(headers)
        .referrer_policy(referrer_policy_for_element(self.upcast()));

        let mut current_fetch_context = self.current_fetch_context.borrow_mut();
        if let Some(ref mut current_fetch_context) = *current_fetch_context {
            current_fetch_context.cancel(CancelReason::Abort);
        }

        *current_fetch_context = Some(HTMLMediaElementFetchContext::new(
            request.id,
            global.core_resource_thread(),
        ));
        // The byte stream the demuxer sees restarts at the fetch offset:
        // every push from this fetch continues contiguously from there.
        self.bytes_fed.set(offset.unwrap_or(0));
        let listener =
            HTMLMediaElementFetchListener::new(self, request.id, url, offset.unwrap_or(0));

        self.owner_document().fetch_background(request, listener);

        // Since we cancelled the previous fetch, from now on the media element
        // will only receive response data from the new fetch that's been
        // initiated. This means the player can resume operation, since all subsequent data
        // pushes will originate from the new seek offset.
        if let Some(seek_lock) = seek_lock {
            seek_lock.unlock(/* successful seek */ true);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#eligible-for-autoplay>
    fn eligible_for_autoplay(&self) -> bool {
        // its can autoplay flag is true;
        self.autoplaying.get() &&

        // its paused attribute is true;
        self.Paused() &&

        // it has an autoplay attribute specified;
        self.Autoplay() &&

        // its node document's active sandboxing flag set does not have the sandboxed automatic
        // features browsing context flag set; and
        {
            let document = self.owner_document();

            !document.has_active_sandboxing_flag(
                SandboxingFlagSet::SANDBOXED_AUTOMATIC_FEATURES_BROWSING_CONTEXT_FLAG,
            )
        }

        // its node document is allowed to use the "autoplay" feature.
        // TODO: Feature policy: https://html.spec.whatwg.org/iframe-embed-object.html#allowed-to-use
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-resource>
    fn resource_fetch_algorithm(&self, cx: &JSContext, resource: Resource) {
        // MSE attach must happen before the player is created: the player's
        // stream type (and therefore its source element) depends on it.
        if let Resource::Url(ref url) = resource &&
            let Ok(id) = net_traits::blob_url_store::parse_blob_url(url) &&
            let Some(media_source) = self.owner_global().get_media_source(&id)
        {
            self.attach_media_source(&media_source);
            return;
        }

        // Defer player creation and fetching for elements that are neither
        // connected to a document nor playback-requested. Framework
        // render/hydration churn creates media elements that are never
        // inserted or played, and eagerly spawning a decoder-backed player
        // per element multiplies memory and thread cost for elements nobody
        // will ever see. Step 5.remote.1 of the resource fetch algorithm
        // explicitly permits the user agent to not attempt the fetch until
        // it is needed. The network state stays untouched so that insertion
        // into the document or a play() call re-runs resource selection and
        // reaches this algorithm again with the same resource.
        if matches!(resource, Resource::Url(_)) &&
            !self.upcast::<Node>().is_connected() &&
            !self.playback_requested.get()
        {
            self.resource_deferred.set(true);
            return;
        }
        self.resource_deferred.set(false);

        // Feather: `preload="none"` elements that have not been asked to play
        // stay fully dormant — no decoder-backed player, no backend init.
        // The early return below already avoids fetching the resource; the
        // player itself is the expensive half (first player construction
        // force-loads the entire media backend). A later play() re-runs
        // resource selection (internal_play_steps re-invokes it whenever the
        // player is absent) and reaches this algorithm again.
        let player_deferred = matches!(resource, Resource::Url(_)) &&
            self.Preload() == "none" &&
            !self.playback_requested.get() &&
            !self.autoplaying.get();
        if !player_deferred &&
            let Err(e) = self.create_media_player(&resource)
        {
            error!("Create media player error {:?}", e);
            self.resource_selection_algorithm_failure_steps(cx);
            return;
        }

        // Steps 1-2.
        // Unapplicable, the `resource` variable already conveys which mode
        // is in use.

        // Step 3.
        // FIXME(nox): Remove all media-resource-specific text tracks.

        // Step 5. Run the appropriate steps from the following list:
        match resource {
            Resource::Url(url) => {
                // Step 5.remote.1. Optionally, run the following substeps. This is the expected
                // behavior if the user agent intends to not attempt to fetch the resource until the
                // user requests it explicitly (e.g. as a way to implement the preload attribute's
                // none keyword).
                if self.Preload() == "none" && !self.autoplaying.get() {
                    // Step 5.remote.1.1. Set the networkState to NETWORK_IDLE.
                    self.network_state.set(NetworkState::Idle);

                    // Step 5.remote.1.2. Queue a media element task given the media element to fire
                    // an event named suspend at the element.
                    self.queue_media_element_task_to_fire_event(atom!("suspend"));

                    // Step 5.remote.1.3. Queue a media element task given the media element to set
                    // the element's delaying-the-load-event flag to false. This stops delaying the
                    // load event.
                    let this = Trusted::new(self);
                    let generation_id = self.generation_id.get();

                    self.owner_global()
                        .task_manager()
                        .media_element_task_source()
                        .queue(task!(queue_delay_load_event: move |cx| {
                            let this = this.root();
                            if generation_id != this.generation_id.get() {
                                return;
                            }

                            this.delay_load_event(cx, false);
                        }));

                    // TODO Steps 5.remote.1.4. Wait for the task to be run.
                    // FIXME(nox): Somehow we should wait for the task from previous
                    // step to be ran before continuing.

                    // TODO Steps 5.remote.1.5-5.remote.1.7.
                    // FIXME(nox): Wait for an implementation-defined event and
                    // then continue with the normal set of steps instead of just
                    // returning.
                    return;
                }

                // MSE: a blob object URL minted for a MediaSource attaches the
                // source instead of being fetched over the network.
                *self.resource_url.borrow_mut() = Some(url);

                // Steps 5.remote.2-5.remote.8
                self.fetch_request(cx, None, None);
            },
            Resource::Object => {
                if let Some(ref src_object) = *self.src_object.borrow() {
                    match src_object {
                        SrcObject::Blob(blob) => {
                            let blob_url = URL::CreateObjectURL(
                                &self.global(),
                                crate::dom::bindings::codegen::UnionTypes::BlobOrMediaSource::Blob(
                                    DomRoot::from_ref(&**blob),
                                ),
                            );
                            *self.blob_url.borrow_mut() =
                                Some(ServoUrl::parse(&blob_url.str()).expect("infallible"));
                            self.fetch_request(cx, None, None);
                        },
                        SrcObject::MediaSourceHandle(handle) => {
                            self.attach_media_source_core(handle.core());
                        },
                        SrcObject::MediaStream(stream) => {
                            let tracks = &*stream.get_tracks();
                            for (pos, track) in tracks.iter().enumerate() {
                                if self
                                    .player
                                    .borrow()
                                    .as_ref()
                                    .unwrap()
                                    .lock()
                                    .unwrap()
                                    .set_stream(&track.id(), pos == tracks.len() - 1)
                                    .is_err()
                                {
                                    self.resource_selection_algorithm_failure_steps(cx);
                                }
                            }
                        },
                    }
                }
            },
        }
    }

    /// Queues a task to run the [dedicated media source failure steps][steps].
    ///
    /// [steps]: https://html.spec.whatwg.org/multipage/#dedicated-media-source-failure-steps
    fn queue_dedicated_media_source_failure_steps(&self) {
        let this = Trusted::new(self);
        let generation_id = self.generation_id.get();
        self.take_pending_play_promises(Err(Error::NotSupported(Some(
            "Media source is not supported".into(),
        ))));
        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(dedicated_media_source_failure_steps: move |cx| {
                let this = this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                this.fulfill_in_flight_play_promises(cx, |cx| {
                    // Step 1. Set the error attribute to the result of creating a MediaError with
                    // MEDIA_ERR_SRC_NOT_SUPPORTED.
                    this.error.set(Some(&*MediaError::new(
                        cx,
                        &this.owner_window(),
                        MEDIA_ERR_SRC_NOT_SUPPORTED)));

                    // Step 2. Forget the media element's media-resource-specific tracks.
                    this.AudioTracks(cx).clear();
                    this.VideoTracks(cx).clear();

                    // Step 3. Set the element's networkState attribute to the NETWORK_NO_SOURCE
                    // value.
                    this.network_state.set(NetworkState::NoSource);

                    // Step 4. Set the element's show poster flag to true.
                    this.show_poster.set(true);

                    // Step 5. Fire an event named error at the media element.
                    this.upcast::<EventTarget>().fire_event(cx, atom!("error"));

                    if let Some(ref player) = *this.player.borrow()
                        && let Err(error) = player.lock().unwrap().stop() {
                            error!("Could not stop player: {error:?}");
                        }

                    // Step 6. Reject pending play promises with promises and a "NotSupportedError"
                    // DOMException.
                    // Done after running this closure in `fulfill_in_flight_play_promises`.
                });

                // Step 7. Set the element's delaying-the-load-event flag to false. This stops
                // delaying the load event.
                this.delay_load_event(cx, false);

                this.update_keep_alive();
            }));
    }

    fn in_error_state(&self) -> bool {
        self.error.get().is_some()
    }

    /// <https://html.spec.whatwg.org/multipage/#potentially-playing>
    fn is_potentially_playing(&self) -> bool {
        // > A media element is said to be potentially playing when
        // > its paused attribute is false, the element has not ended playback,
        // > playback has not stopped due to errors,
        // > and the element is not a blocked media element.
        !self.paused.get() &&
            !self.ended_playback(LoopCondition::Included) &&
            self.error.get().is_none() &&
            !self.is_blocked_media_element()
    }

    /// <https://html.spec.whatwg.org/multipage/#blocked-media-element>
    fn is_blocked_media_element(&self) -> bool {
        self.ready_state.get() <= ReadyState::HaveCurrentData ||
            self.is_paused_for_user_interaction() ||
            self.is_paused_for_in_band_content()
    }

    /// <https://html.spec.whatwg.org/multipage/#paused-for-user-interaction>
    fn is_paused_for_user_interaction(&self) -> bool {
        // FIXME: we will likely be able to fill this placeholder once (if) we
        //        implement the MediaSession API.
        false
    }

    /// <https://html.spec.whatwg.org/multipage/#paused-for-in-band-content>
    fn is_paused_for_in_band_content(&self) -> bool {
        // FIXME: we will likely be able to fill this placeholder once (if) we
        //        implement https://github.com/servo/servo/issues/22314
        false
    }

    /// <https://html.spec.whatwg.org/multipage/#media-element-load-algorithm>
    /// MSE attach: bind this element to a MediaSource instead of fetching.
    /// <https://w3c.github.io/media-source/#mediasource-attach>
    fn attach_media_source(&self, media_source: &crate::dom::media::mediasource::MediaSource) {
        *self.media_source.borrow_mut() = Some(Dom::from_ref(media_source));
        media_source.attach_to_media_element();
        media_source.set_media_element(self);
        // MSE plays through the same servosrc-backed push player as
        // progressive media; bytes arrive from appendBuffer instead of fetch.
        if self.player.borrow().is_none() {
            let _ = self.create_media_player(&Resource::Url(
                servo_url::ServoUrl::parse("servomse://mse").expect("infallible"),
            ));
        }
        // Per spec the element goes to NETWORK_IDLE once attached; data
        // arrives via appendBuffer rather than the network.
        self.network_state.set(NetworkState::Idle);
        self.ready_state.set(ReadyState::HaveNothing);
    }

    /// Whether this element is playing media-source-backed content (either
    /// same-thread blob-url attach or cross-thread handle attach).
    pub(crate) fn is_mse_backed(&self) -> bool {
        self.media_source.borrow().is_some() || self.mse_core.borrow().is_some()
    }

    /// Attach through a serialized MediaSourceHandle: the MediaSource object
    /// lives in another script thread (MSE-in-workers), so all interaction
    /// goes through the shared core — bytes flow straight into the player
    /// from the worker, and control events (attach/seek/detach) are posted
    /// back into the owner's event loop as tasks.
    fn attach_media_source_core(&self, core: std::sync::Arc<crate::dom::media::core::MediaSourceCore>) {
        // The player must exist before the core advertises it: the worker
        // starts appending the moment its sourceopen handler runs.
        // The core must be visible before player creation: the stream-type
        // detection reads is_mse_backed() and a progressive player cannot
        // consume pushed MSE bytes.
        *self.mse_core.borrow_mut() = Some(core.clone());
        if self.player.borrow().is_none() {
            let _ = self.create_media_player(&Resource::Url(
                servo_url::ServoUrl::parse("servomse://mse").expect("infallible"),
            ));
        }
        if let Some(ref player) = *self.player.borrow() {
            *core.player.lock().unwrap() = Some(player.clone());
        }
        core.attached.store(true, std::sync::atomic::Ordering::SeqCst);

        // Notify the owning thread: the MediaSource transitions to open and
        // sourceopen fires there, which is what the page's append logic waits
        // for. Posted as a task because the DOM state machine is thread-affine.
        if let Some(ref task_source) = *core.owner_task_source.lock().unwrap() {
            let id = core.id;
            task_source.queue_unconditionally(task!(mse_handle_attach: move |cx| {
                let mut realm = js::realm::CurrentRealm::assert(cx);
                let global = crate::dom::globalscope::GlobalScope::from_current_realm(&mut realm);
                if let Some(ms) = global.get_media_source(&id) {
                    ms.attach_to_media_element();
                }
            }));
        }

        self.network_state.set(NetworkState::Idle);
        self.ready_state.set(ReadyState::HaveNothing);
    }

    /// Push MSE-appended bytes into the push player.
    pub(crate) fn push_media_source_data(&self, track: u64, total_tracks: u64, bytes: Vec<u8>) -> bool {
        if let Some(ref player) = *self.player.borrow() {
            return player
                .lock()
                .unwrap()
                .push_data_track(track, total_tracks, bytes)
                .is_ok();
        }
        false
    }

    /// Route a track resequence into the live element player. In the
    /// element-attached configuration the shared-core player handle is
    /// vacant; sending discontinuity resequences only through that core
    /// queues them forever while bytes continue through this element path.
    pub(crate) fn resequence_media_source_track(&self, track: u64) {
        if let Some(ref player) = *self.player.borrow() {
            let _ = player.lock().unwrap().resequence_track(track);
        }
    }

    /// Continuation-rebase position mapping: the element's own player is
    /// the live one — the shared-core player handle is vacant in the
    /// element-attached configuration, which is why the shift must route
    /// exactly where push_media_source_data routes.
    pub(crate) fn set_mse_stream_shift(&self, shift: f64) {
        if let Some(ref player) = *self.player.borrow() {
            player.lock().unwrap().set_mse_stream_shift(shift);
        }
    }

    pub(crate) fn push_media_source_eos(&self) {
        if let Some(ref player) = *self.player.borrow() {
            let _ = player.lock().unwrap().end_of_stream();
        }
    }

    fn detach_media_source(&self) {
        if let Some(ms) = self.media_source.borrow_mut().take() {
            ms.clear_media_element();
            ms.detach_from_media_element();
        }
        if let Some(core) = self.mse_core.borrow_mut().take() {
            core.attached.store(false, std::sync::atomic::Ordering::SeqCst);
            core.player.lock().unwrap().take();
            if let Some(ref task_source) = *core.owner_task_source.lock().unwrap() {
                let id = core.id;
                task_source.queue_unconditionally(task!(mse_handle_detach: move |cx| {
                    let mut realm = js::realm::CurrentRealm::assert(cx);
                    let global = crate::dom::globalscope::GlobalScope::from_current_realm(&mut realm);
                    if let Some(ms) = global.get_media_source(&id) {
                        ms.detach_from_media_element();
                    }
                }));
            }
        }
    }

    fn media_element_load_algorithm(&self, cx: &mut JSContext) {
        self.detach_media_source();
        // Reset the flag that signals whether loadeddata was ever fired for
        // this invokation of the load algorithm.
        self.fired_loadeddata_event.set(false);

        // TODO Step 1. Set this element's is currently stalled to false.

        // Step 2. Abort any already-running instance of the resource selection algorithm for this
        // element.
        self.generation_id.set(self.generation_id.get() + 1);

        self.load_state.set(LoadState::NotLoaded);
        *self.source_children_pointer.borrow_mut() = None;
        self.current_source_child.set(None);

        // Step 3. Let pending tasks be a list of all tasks from the media element's media element
        // event task source in one of the task queues.

        // Step 4. For each task in pending tasks that would resolve pending play promises or reject
        // pending play promises, immediately resolve or reject those promises in the order the
        // corresponding tasks were queued.
        while !self.in_flight_play_promises_queue.borrow().is_empty() {
            self.fulfill_in_flight_play_promises(cx, |_| ());
        }

        // Step 5. Remove each task in pending tasks from its task queue.
        // Note that each media element's pending event and callback is scheduled with associated
        // generation id and will be aborted eventually (from Step 2).

        let network_state = self.network_state.get();

        // Step 6. If the media element's networkState is set to NETWORK_LOADING or NETWORK_IDLE,
        // queue a media element task given the media element to fire an event named abort at the
        // media element.
        if network_state == NetworkState::Loading || network_state == NetworkState::Idle {
            self.queue_media_element_task_to_fire_event(atom!("abort"));
        }

        // Reset the media player for any previously playing media resource (see Step 11).
        self.reset_media_player(cx.no_gc());

        // Step 7. If the media element's networkState is not set to NETWORK_EMPTY, then:
        if network_state != NetworkState::Empty {
            // Step 7.1. Queue a media element task given the media element to fire an event named
            // emptied at the media element.
            self.queue_media_element_task_to_fire_event(atom!("emptied"));

            // Step 7.2. If a fetching process is in progress for the media element, the user agent
            // should stop it.
            if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() {
                current_fetch_context.cancel(CancelReason::Abort);
            }

            // TODO Step 7.3. If the media element's assigned media provider object is a MediaSource
            // object, then detach it.

            // Step 7.4. Forget the media element's media-resource-specific tracks.
            self.AudioTracks(cx).clear();
            self.VideoTracks(cx).clear();

            // Step 7.5. If readyState is not set to HAVE_NOTHING, then set it to that state.
            if self.ready_state.get() != ReadyState::HaveNothing {
                self.change_ready_state(cx, ReadyState::HaveNothing);
            }

            // Step 7.6. If the paused attribute is false, then:
            if !self.Paused() {
                // Step 7.6.1. Set the paused attribute to true.
                self.paused.set(true);

                // Step 7.6.2. Take pending play promises and reject pending play promises with the
                // result and an "AbortError" DOMException.
                self.take_pending_play_promises(Err(Error::Abort(Some(
                    "Playback interrupted by new resource load".into(),
                ))));
                self.fulfill_in_flight_play_promises(cx, |_| ());
            }

            // Step 7.7. If seeking is true, set it to false.
            self.seeking.set(false);

            self.current_seek_position.set(f64::NAN);

            // Step 7.8. Set the current playback position to 0.
            // Set the official playback position to 0.
            // If this changed the official playback position, then queue a media element task given
            // the media element to fire an event named timeupdate at the media element.
            self.current_playback_position.set(0.);
            if self.official_playback_position.get() != 0. {
                self.queue_media_element_task_to_fire_event(atom!("timeupdate"));
            }
            self.official_playback_position.set(0.);

            // TODO Step 7.9. Set the timeline offset to Not-a-Number (NaN).

            // Step 7.10. Update the duration attribute to Not-a-Number (NaN).
            self.duration.set(f64::NAN);
        }

        // Step 8. Set the playbackRate attribute to the value of the defaultPlaybackRate attribute.
        self.playback_rate.set(self.default_playback_rate.get());

        // Step 9. Set the error attribute to null and the can autoplay flag to true.
        self.error.set(None);
        self.autoplaying.set(true);

        // Step 10. Invoke the media element's resource selection algorithm.
        self.invoke_resource_selection_algorithm(cx);

        // Step 11. Note: Playback of any previously playing media resource for this element stops.
        self.update_keep_alive();
    }

    /// Queue a media element task given the media element to fire an event at the media element.
    /// <https://html.spec.whatwg.org/multipage/#queue-a-media-element-task>
    fn queue_media_element_task_to_fire_event(&self, name: Atom) {
        let this = Trusted::new(self);
        let generation_id = self.generation_id.get();

        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(queue_event: move |cx| {
                let this = this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                this.upcast::<EventTarget>().fire_event(cx, name);
            }));
    }

    /// Appends a promise to the list of pending play promises.
    fn push_pending_play_promise(&self, promise: &RootedPromise) {
        self.pending_play_promises
            .borrow_mut()
            .push(promise.to_traced());
    }

    /// Takes the pending play promises.
    ///
    /// The result with which these promises will be fulfilled is passed here
    /// and this method returns nothing because we actually just move the
    /// current list of pending play promises to the
    /// `in_flight_play_promises_queue` field.
    ///
    /// Each call to this method must be followed by a call to
    /// `fulfill_in_flight_play_promises`, to actually fulfill the promises
    /// which were taken and moved to the in-flight queue.
    fn take_pending_play_promises(&self, result: ErrorResult) {
        self.in_flight_play_promises_queue.borrow_mut().push_back((
            std::mem::take(&mut *self.pending_play_promises.borrow_mut()).into(),
            result,
        ));
    }

    /// Fulfills the next in-flight play promises queue after running a closure.
    ///
    /// See the comment on `take_pending_play_promises` for why this method
    /// does not take a list of promises to fulfill. Callers cannot just pop
    /// the front list off of `in_flight_play_promises_queue` and later fulfill
    /// the promises because that would mean putting
    /// `#[cfg_attr(crown, expect(crown::unrooted_must_root))]` on even more functions, potentially
    /// hiding actual safety bugs.
    fn fulfill_in_flight_play_promises<F>(&self, cx: &mut JSContext, f: F)
    where
        F: FnOnce(&mut JSContext),
    {
        let (promises, result) = self
            .in_flight_play_promises_queue
            .borrow_mut()
            .pop_front()
            .map(|(promises, result)| {
                let promises: Vec<RootedPromise> =
                    promises.iter().map(|promise| promise.root(cx)).collect();
                (promises, result)
            })
            .expect("there should be at least one list of in flight play promises");
        f(cx);
        for promise in &promises {
            match result {
                Ok(ref value) => promise.resolve_native(cx, value),
                Err(ref error) => promise.reject_error(cx, error.clone()),
            }
        }
    }

    pub(crate) fn handle_source_child_insertion(
        &self,
        cx: &mut JSContext,
        source: &HTMLSourceElement,
    ) {
        // <https://html.spec.whatwg.org/multipage/#the-source-element:html-element-insertion-steps>
        // Step 2. If parent is a media element that has no src attribute and whose networkState has
        // the value NETWORK_EMPTY, then invoke that media element's resource selection algorithm.
        if self.upcast::<Element>().has_attribute(&local_name!("src")) {
            return;
        }

        if self.network_state.get() == NetworkState::Empty {
            self.invoke_resource_selection_algorithm(cx);
            return;
        }

        // <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
        // Step 9.children.22. Wait until the node after pointer is a node other than the end of the
        // list. (This step might wait forever.)
        if self.load_state.get() != LoadState::WaitingForSource {
            return;
        }

        self.load_state.set(LoadState::LoadingFromSourceChild);

        *self.source_children_pointer.borrow_mut() = Some(SourceChildrenPointer::new(source, true));

        // Step 9.children.23. Await a stable state.
        let task = MediaElementMicrotask::SelectNextSourceChildAfterWait {
            elem: Dom::from_ref(self),
            generation_id: self.generation_id.get(),
        };

        ScriptThread::await_stable_state(cx, Box::new(task));
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-algorithm>
    fn select_next_source_child_after_wait(&self, cx: &mut JSContext) {
        // Step 9.children.24. Set the element's delaying-the-load-event flag back to true (this
        // delays the load event again, in case it hasn't been fired yet).
        self.delay_load_event(cx, true);

        // Step 9.children.25. Set the networkState back to NETWORK_LOADING.
        self.network_state.set(NetworkState::Loading);

        // Step 9.children.26. Jump back to the find next candidate step above.
        self.select_next_source_child(cx);
    }

    /// <https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list>
    /// => "If the media data cannot be fetched at all, due to network errors..."
    /// => "If the media data can be fetched but is found by inspection to be in an unsupported
    /// format, or can otherwise not be rendered at all"
    fn media_data_processing_failure_steps(&self, cx: &JSContext) {
        // Step 1. The user agent should cancel the fetching process.
        if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() {
            current_fetch_context.cancel(CancelReason::Error);
        }

        // Step 2. Abort this subalgorithm, returning to the resource selection algorithm.
        self.resource_selection_algorithm_failure_steps(cx);
    }

    /// <https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list>
    /// => "If the connection is interrupted after some media data has been received..."
    /// => "If the media data is corrupted"
    fn media_data_processing_fatal_steps(&self, cx: &mut JSContext, error: u16) {
        *self.source_children_pointer.borrow_mut() = None;
        self.current_source_child.set(None);

        // Step 1. The user agent should cancel the fetching process.
        if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() {
            current_fetch_context.cancel(CancelReason::Error);
        }

        // Step 2. Set the error attribute to the result of creating a MediaError with
        // MEDIA_ERR_NETWORK/MEDIA_ERR_DECODE.
        self.error
            .set(Some(&*MediaError::new(cx, &self.owner_window(), error)));

        // Step 3. Set the element's networkState attribute to the NETWORK_IDLE value.
        self.network_state.set(NetworkState::Idle);

        // Step 4. Set the element's delaying-the-load-event flag to false. This stops delaying
        // the load event.
        self.delay_load_event(cx, false);

        // Step 5. Fire an event named error at the media element.
        self.upcast::<EventTarget>().fire_event(cx, atom!("error"));

        // Step 6. Abort the overall resource selection algorithm.
        self.update_keep_alive();
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-seek>
    fn seek(&self, time: f64, _approximate_for_speed: bool) {
        // Consume the loop-restart marker first thing: it must not leak into
        // a later unrelated seek even when this one returns early.
        let is_loop_restart = self.loop_restart_seek.replace(false);

        // Step 1. Set the media element's show poster flag to false.
        self.show_poster.set(false);

        // Step 2. If the media element's readyState is HAVE_NOTHING, return.
        if self.ready_state.get() == ReadyState::HaveNothing {
            return;
        }

        // Step 3. If the element's seeking IDL attribute is true, then another instance of this
        // algorithm is already running. Abort that other instance of the algorithm without waiting
        // for the step that it is running to complete.
        self.current_seek_position.set(f64::NAN);

        // Step 4. Set the seeking IDL attribute to true.
        self.seeking.set(true);

        // Step 5. If the seek was in response to a DOM method call or setting of an IDL attribute,
        // then continue the script. The remainder of these steps must be run in parallel.

        // Step 6. If the new playback position is later than the end of the media resource, then
        // let it be the end of the media resource instead.
        let time = f64::min(time, self.Duration());

        // Step 7. If the new playback position is less than the earliest possible position, let it
        // be that position instead.
        let time = f64::max(time, self.earliest_possible_position());

        // Step 8. If the (possibly now changed) new playback position is not in one of the ranges
        // given in the seekable attribute, then let it be the position in one of the ranges given
        // in the seekable attribute that is the nearest to the new playback position. If there are
        // no ranges given in the seekable attribute, then set the seeking IDL attribute to false
        // and return.
        let seekable = self.seekable();

        if seekable.is_empty() {
            self.seeking.set(false);
            return;
        }

        let mut nearest_seekable_position = 0.0;
        let mut in_seekable_range = false;
        let mut nearest_seekable_distance = f64::MAX;
        for i in 0..seekable.len() {
            let start = seekable.start(i).unwrap().abs();
            let end = seekable.end(i).unwrap().abs();
            if time >= start && time <= end {
                nearest_seekable_position = time;
                in_seekable_range = true;
                break;
            } else if time < start {
                let distance = start - time;
                if distance < nearest_seekable_distance {
                    nearest_seekable_distance = distance;
                    nearest_seekable_position = start;
                }
            } else {
                let distance = time - end;
                if distance < nearest_seekable_distance {
                    nearest_seekable_distance = distance;
                    nearest_seekable_position = end;
                }
            }
        }
        let time = if in_seekable_range {
            time
        } else {
            nearest_seekable_position
        };

        // Step 9. If the approximate-for-speed flag is set, adjust the new playback position to a
        // value that will allow for playback to resume promptly. If new playback position before
        // this step is before current playback position, then the adjusted new playback position
        // must also be before the current playback position. Similarly, if the new playback
        // position before this step is after current playback position, then the adjusted new
        // playback position must also be after the current playback position.
        // TODO: Note that servo-media with gstreamer does not support inaccurate seeking for now.

        // MSE: the flush+reset in the player genuinely discards all pipelined
        // media, so the SourceBuffer buffered indexes must be cleared and the
        // next append must re-feed the init segment (deviation from spec, which
        // keeps buffered across seeks — impossible in a push pipeline). This has
        // to happen before the seeking event so handlers observe empty ranges.
        let is_mse = self.is_mse_backed();
        // Microseek passthrough alignment (sec1zt563): the player layer skips
        // the flush+reset for small forward catch-up corrections (delta in
        // (0, 1s)) because the continuous decode stream already carries the
        // target — nothing is discarded. The script-side refeed machinery
        // must make the SAME decision: re-feeding retained bytes into a
        // pipeline that was never reset injects overlapping already-consumed
        // media (init segment + old clusters mid-stream), scrambling demuxer
        // timestamps — measured on YouTube VOD as playback-position stalls
        // escalating through the player's recovery seeks into a terminal
        // wedge. Presentation-time delta equals the player's stream-time
        // delta because the position offset cancels.
        // Extended to ALL forward seeks (sec1zt565): forward content is either
        // in flight or arrives through normal appends — re-feeding retained
        // bytes only duplicates already-consumed media into the live stream.
        let delta_is_forward = time - self.current_playback_position.get() >= 0.0;
        let mut backward_suppressed = false;
        // Loop restarts bypass every suppression gate: they are the spec's
        // playback semantic, not player noise, and suppressing one freezes
        // the element at the stream end with paused=false forever (measured:
        // an 8s looping clip stuck at t=8.0, rs=4, frozen — the backward
        // seek to 0 declared an unsatisfiable boot-priming rewind).
        let microseek_passthrough = is_mse && !is_loop_restart && {
            if delta_is_forward {
                // Forward-leap refeed (sec-win23): micro forward seeks ride
                // the passthrough — decode chews the small gap at 11x — but
                // a leap past tens of seconds of un-consumed bytes cannot be
                // chewed: the byte stream carries the priming-to-live-edge
                // discontinuity in append order, the demuxer wedges on it in
                // a push pipeline, and the presenter starves permanently
                // (measured: every boot where the discontinuity reanchor
                // fired froze; every boot without it played clean — the
                // freeze lottery IS the leap). Chrome discards and refetches
                // on the same seeks for free. The refeed-forward path is the
                // proven backward machinery in the other direction: flush the
                // pipeline, refeed init + retained fragments from the target,
                // decode starts at the live edge with no discontinuity in
                // what the demuxer sees. 30s is beyond any plausible latency
                // catch-up chew (~3s at 11x decode) and far below any real
                // live-edge leap. The shared reset cooldown keeps the boot
                // dance from cascading repeated resets.
                let leap_delta = time - self.current_playback_position.get();
                if leap_delta > 30.0 {
                    let in_cooldown = self
                        .last_backward_reset
                        .get()
                        .map(|t| t.elapsed().as_secs() < 15)
                        .unwrap_or(false);
                    if in_cooldown {
                        eprintln!(
                            "[mse] forward leap target={} within reset cooldown — passthrough",
                            time
                        );
                        true
                    } else {
                        eprintln!(
                            "[mse] forward leap target={} pos={} delta={:.1} — refeed-forward path",
                            time,
                            self.current_playback_position.get(),
                            leap_delta
                        );
                        false
                    }
                } else {
                    true
                }
            } else {
                // Unsatisfiable-backward gate (sec-win15): a backward seek
                // whose target precedes the entire buffered window cannot be
                // satisfied — there is nothing to re-feed, so the pipeline
                // reset is pure destruction. This is exactly the twitch
                // live boot dance: player.js targets 0.33 while the live
                // window sits at [3400..3520]; the reset+refeed destroyed a
                // healthy pipeline, the rebase machinery then split the
                // stream into two namespaces, and playback wedged into the
                // terminal pause. In chrome the same seek is a cheap no-op
                // because data is chunk-indexed; treating it as a passthrough
                // here preserves the running pipeline, and the inverted
                // position truth (sec-win14) honestly reports where playback
                // actually is so the player's live-edge logic converges.
                // Live-stream passthrough (sec-win16): in a live stream
                // (duration NaN/infinite) no backward seek is ever worth the
                // pipeline reset. Player.js's live-edge bookkeeping fires
                // backward seeks into the tiny priming range or below the
                // sliding window as part of normal operation — they are
                // latency-management noise, not user intent — and each one
                // currently destroys a healthy pipeline via reset+refeed at
                // the most fragile moment. Chrome rides the same dance
                // because its seeks are free; ours are destructive. Live
                // playback is by definition at the frontier: passthrough
                // keeps the pipeline continuous and the inverted position
                // truth reports where playback actually is. VOD backward
                // seeks (finite duration) keep the reset+refeed path —
                // rewind is a real user feature there — and the
                // unsatisfiable-window gate still guards the case where even
                // VOD data cannot be re-fed.
                let is_live = {
                    let d = self.duration.get();
                    !d.is_finite() || self.duration_growth_count.get() >= 2
                };
                let in_cooldown = self
                    .last_backward_reset
                    .get()
                    .map(|t| t.elapsed().as_secs() < 15)
                    .unwrap_or(false);
                if in_cooldown {
                    eprintln!(
                        "[mse] backward seek target={} within reset cooldown — passthrough",
                        time
                    );
                }
                // Belt-and-braces (sec-win21e): a backward jump of more
                // than a minute into the first two seconds of the timeline
                // is never legitimate — no live or VOD player rewinds a
                // minute-plus to watch two seconds of priming. Independent
                // of the range index AND of core attachment — the boot
                // escape happened because mse_core was not yet attached
                // when the fatal seek landed (measured: target 0.333
                // pos=1461 executed the refeed on the merged binary).
                let deep_backward_into_start = time < 2.0 &&
                    self.current_playback_position.get() - time > 60.0;
                // Boot priming rewind (sec-win21f): a backward seek landing
                // in the first two seconds of a stream whose total duration
                // is still under a minute is never user intent — nobody
                // rewinds a minute of a minute-long clip, and nobody rewinds
                // anything seconds after opening a live stream. It is the
                // priming-dance artifact, and its reset+refeed re-plumbing
                // flap is what triggers player.js's stall detection into the
                // terminal pause-fight (measured: target=0 pos=1.68 refeeded
                // at boot in the frozen boots AND the clean ones — the flap
                // is the lottery). Tiny clips lose nothing user-visible: the
                // rewind target is content they are already watching.
                let d = self.duration.get();
                let boot_priming_rewind = time < 2.0 && d.is_finite() && d < 60.0 &&
                    self.current_playback_position.get() < 120.0;
                let unsatisfiable = is_live || in_cooldown || deep_backward_into_start ||
                    boot_priming_rewind || self
                    .mse_core
                    .borrow()
                    .as_ref()
                    .map(|core| {
                        let ranges = core.buffered_ranges();
                        let earliest = ranges
                            .iter()
                            .map(|(start, _)| *start)
                            .fold(f64::INFINITY, f64::min);
                        if !earliest.is_finite() || time < earliest - 0.5 {
                            return true;
                        }
                        // Boot-shaped live signature: the buffered layout
                        // is a tiny isolated priming segment far behind a
                        // distant frontier — the gap shape no VOD ever
                        // boots with. A backward seek into the priming
                        // segment is player.js latency noise, and the
                        // reset+refeed it triggers both destroys the
                        // pipeline AND arms the continuation-rebase
                        // machinery whose shift inflation is the boot
                        // freeze's compounding half. 300s is far beyond
                        // any legitimate rewind granularity that a 0.4s
                        // priming segment could satisfy.
                        let frontier = ranges
                            .iter()
                            .map(|(_, end)| *end)
                            .fold(0.0f64, f64::max);
                        let target_segment_end = ranges
                            .iter()
                            .find(|(start, end)| time >= *start - 0.5 && time <= *end + 0.5)
                            .map(|(_, end)| *end)
                            .unwrap_or(0.0);
                        let target_segment_start = ranges
                            .iter()
                            .find(|(start, end)| time >= *start - 0.5 && time <= *end + 0.5)
                            .map(|(start, _)| *start)
                            .unwrap_or(0.0);
                        // Boot-priming shape (sec-win21d): the 300s threshold
                        // cannot fire at boot because the frontier is still
                        // small when the fatal backward seek lands (measured:
                        // target 0.266 executed the refeed with frontier under
                        // 30s, position collapsed into the priming namespace,
                        // the pause spiral followed). The honest signature is
                        // the segment shape, not the gap size: live priming
                        // is a sub-2s isolated segment at the very start of
                        // the timeline with disjoint content after it. No VOD
                        // ever boots with that layout, and no legitimate rewind
                        // target lives in a segment whose entire extent is
                        // under two seconds — there is nothing to watch there.
                        // Bootstrap refinement: disjointness cannot be
                        // required — player.js targets the live edge
                        // speculatively from playlist timing BEFORE any
                        // live-edge content exists in the index, so the
                        // fatal backward seek lands when priming is the
                        // ONLY segment (measured: target 0.333 executed the
                        // refeed with frontier == the priming end itself).
                        // The sub-2s start-segment shape alone is safe: in
                        // VOD the segment containing the first seconds is
                        // part of a large contiguous buffered range whose
                        // end is far beyond 2s, so it never matches.
                        let priming_shape = target_segment_start < 1.0 &&
                            target_segment_end < 2.0;
                        frontier - target_segment_end > 300.0 || priming_shape
                    })
                    .unwrap_or(false);
                if unsatisfiable {
                    eprintln!(
                        "[mse] backward seek target={} unsatisfiable (live or precedes retained window) — passthrough",
                        time
                    );
                    backward_suppressed = true;
                }
                unsatisfiable
            }
        };
        if microseek_passthrough {
            eprintln!(
                "[mse] script-side forward-seek passthrough target={} pos={} — no refeed",
                time,
                self.current_playback_position.get()
            );
        } else if is_mse {
            eprintln!(
                "[mse] script-side BACKWARD seek target={} pos={} — refeed path (dur={} growth={})",
                time,
                self.current_playback_position.get(),
                self.duration.get(),
                self.duration_growth_count.get()
            );
            self.last_backward_reset.set(Some(std::time::Instant::now()));
        }
        let prev_position = self.current_playback_position.get();

        // Step 10. Queue a media element task given the media element to fire an event named
        // seeking at the element.
        self.queue_media_element_task_to_fire_event(atom!("seeking"));

        // Step 11. Set the current playback position to the new playback position.
        // Suppressed backward seeks excepted (sec-win21g): the suppression
        // contract is that the seek is a complete no-op — playback rides the
        // live edge undisturbed. Adopting the target anyway teleported the
        // observable position into the priming range while the pipeline kept
        // presenting live-edge content: player.js's world model incohered,
        // it paused, position flow stopped, and the element froze at the
        // hallucinated target permanently (measured on twitch post-ad boot:
        // vt snap-back 3080->2.1 with zero executed backward seeks in the
        // engine log — the 2.1 was exactly a suppressed seek's target).
        if !backward_suppressed {
            self.current_playback_position.set(time);
        }

        // Seek the player BEFORE notifying MediaSource / SourceBuffer refeed so
        // `advance_push_generation()` increments the MSE push generation first
        // and the initial replay chunk is never invalidated as pre-seek data.
        // Direction coherence (sec-win13): the forward/backward decision is
        // made exactly once here against the position truth the page
        // observes and passed down — the player layer's own re-computation
        // used mse_last_reported, which lags across seeks, and the layers
        // disagreeing produced reset-without-refeed / refeed-without-reset
        // pairings that wedge playback. Suppressed backward seeks skip the
        // player entirely (sec-win17): even the passthrough reanchor was
        // poison for namespace-hopping live seeks. Suppression implies
        // microseek_passthrough, so the refeed notifications below are
        // skipped consistently — the seek is a complete no-op and playback
        // rides the live edge undisturbed.
        if !backward_suppressed &&
            let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player
                .lock()
                .unwrap()
                .seek_with_direction(time, !microseek_passthrough)
        {
            error!("Could not seek player: {error:?}");
        }

        if !microseek_passthrough {
            if let Some(ref ms) = *self.media_source.borrow() {
                ms.notify_seek_from(time, prev_position);
            }
        }
        if let Some(ref core) = *self.mse_core.borrow() &&
            !microseek_passthrough
        {
            // The MediaSource lives in another thread: post the seek
            // notification into its event loop, where the refeed machinery
            // runs. Re-fed bytes flow back into this element's player through
            // the shared core without any further involvement here.
            if let Some(ref task_source) = *core.owner_task_source.lock().unwrap() {
                let id = core.id;
                task_source.queue_unconditionally(task!(mse_handle_seek: move |cx| {
                    let mut realm = js::realm::CurrentRealm::assert(cx);
                    let global = crate::dom::globalscope::GlobalScope::from_current_realm(&mut realm);
                    if let Some(ms) = global.get_media_source(&id) {
                        ms.notify_seek(time);
                    }
                }));
            }
        }

        if is_mse {
            // The spec's step 12 waits until data for the new position is
            // available and decoded. In MSE that data arrives only when the
            // page chooses to append it, so completion can't be data-driven;
            // queue seek completion directly. Apps append on the seeking event
            // and playback resumes as the re-fed stream reaches the demuxer.
            // The position-driven completion path (seek_end via stable state)
            // still exists underneath and is a harmless no-op once seeking is
            // already false.
            let this = Trusted::new(self);
            let generation_id = self.generation_id.get();
            self.owner_global()
                .task_manager()
                .media_element_task_source()
                .queue(task!(mse_seek_complete: move |cx| {
                    let this = this.root();
                    if generation_id != this.generation_id.get() {
                        return;
                    }
                    this.seek_end(cx);
                }));
        }

        self.current_seek_position.set(time);

        // Step 12. Wait until the user agent has established whether or not the media data for the
        // new playback position is available, and, if it is, until it has decoded enough data to
        // play back that position.
        // The rest of the steps are handled when the media engine signals a ready state change or
        // otherwise satisfies seek completion and signals a position change.
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-seek>
    fn seek_end(&self, cx: &mut JSContext) {
        // Any time the user agent provides a stable state, the official playback position must be
        // set to the current playback position.
        self.official_playback_position
            .set(self.current_playback_position.get());

        // Step 14. Set the seeking IDL attribute to false.
        self.seeking.set(false);

        self.current_seek_position.set(f64::NAN);

        // Step 15. Run the time marches on steps.
        self.time_marches_on(cx, PlaybackPositionWasMoved::ExplicitMove);

        // Step 16. Queue a media element task given the media element to fire an event named
        // timeupdate at the element.
        self.queue_media_element_task_to_fire_event(atom!("timeupdate"));

        // Step 17. Queue a media element task given the media element to fire an event named seeked
        // at the element.
        self.queue_media_element_task_to_fire_event(atom!("seeked"));
    }

    /// <https://html.spec.whatwg.org/multipage/#poster-frame>
    pub(crate) fn set_poster_frame(&self, no_gc: &NoGC, image: Option<Arc<RasterImage>>) {
        if pref!(media_testing_enabled) && image.is_some() {
            self.queue_media_element_task_to_fire_event(atom!("postershown"));
        }

        self.video_renderer.lock().unwrap().set_poster_frame(image);

        self.upcast::<Node>().dirty(no_gc, NodeDamage::Other);
    }

    fn player_id(&self) -> Option<usize> {
        self.player
            .borrow()
            .as_ref()
            .map(|player| player.lock().unwrap().get_id())
    }

    fn create_media_player(&self, resource: &Resource) -> Result<(), ()> {
        let stream_type = match *resource {
            Resource::Object => {
                if let Some(ref src_object) = *self.src_object.borrow() {
                    match src_object {
                        SrcObject::MediaStream(_) => StreamType::Stream,
                        SrcObject::MediaSourceHandle(_) => StreamType::MediaSource,
                        _ => StreamType::Seekable,
                    }
                } else {
                    return Err(());
                }
            },
            _ => {
                if self.is_mse_backed() {
                    StreamType::MediaSource
                } else {
                    StreamType::Seekable
                }
            },
        };

        let window = self.owner_window();

        let video_renderer: Option<Arc<Mutex<dyn VideoFrameRenderer>>> = match self.media_type_id()
        {
            HTMLMediaElementTypeId::HTMLAudioElement => None,
            HTMLMediaElementTypeId::HTMLVideoElement => Some(self.video_renderer.clone()),
        };

        let audio_renderer = self.audio_renderer.borrow().as_ref().cloned();

        let pipeline_id = window.pipeline_id();
        let client_context_id =
            ClientContextId::build(pipeline_id.namespace_id.0, pipeline_id.index.0.get());

        // This player id will be set later when we have a player.
        // The callback will be the only valid user after this function.
        let shared_player_id = Arc::new(OnceLock::new());

        let event_handler = Arc::new(Mutex::new(HTMLMediaElementEventHandler::new(self)));
        let weak_event_handler = Arc::downgrade(&event_handler);
        *self.event_handler.borrow_mut() = Some(event_handler);

        let task_source = self
            .owner_global()
            .task_manager()
            .media_element_task_source()
            .to_sendable();

        let shared_player_id_clone = shared_player_id.clone();
        // Latest-wins coalescing for frame-update tasks: the task payload is
        // frame-data-free (execution reads the renderer's current frame), so
        // a queued but unexecuted frame task already represents the newest
        // frame and queueing another is pure waste. On a saturated script
        // thread these tasks pile up unboundedly otherwise.
        let frame_task_pending = Arc::new(std::sync::atomic::AtomicBool::new(false));
        // Latest presentation timestamp, updated on every frame event before
        // the coalescing decision: a coalesced-away event still represents a
        // real presentation newer than the queued task's payload, and the
        // task reads the renderer's newest frame — the timestamp must be the
        // newest frame's too, or callbacks pair latest dimensions with a
        // stale frame's presentation time.
        let latest_frame_wall = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let action_callback = generic_channel::GenericCallback::new(move |message| {
            let event = message.unwrap();
            let weak_event_handler = weak_event_handler.clone();

            // Frame-task flood measurement (SERVO_SCRIPTPROF): count queued
            // vs executed VideoFrameUpdated tasks. The queued count is the
            // inflow rate; the executed count tracks how many the loop
            // actually processes; both feed the coalescing design verdict.
            let is_frame_update = matches!(event, PlayerEvent::VideoFrameUpdated(_));
            if is_frame_update {
                FRAME_TASKS_QUEUED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if let PlayerEvent::VideoFrameUpdated(wall) = event {
                    latest_frame_wall.store(
                        wall.to_bits(),
                        std::sync::atomic::Ordering::Release,
                    );
                }
                if frame_task_pending.swap(true, std::sync::atomic::Ordering::AcqRel) {
                    FRAME_TASKS_COALESCED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    return;
                }
            }

            let shared_player_id_clone = shared_player_id_clone.clone();
            let frame_task_pending_task = frame_task_pending.clone();
            let latest_frame_wall_task = latest_frame_wall.clone();
            task_source.queue(task!(handle_player_event: move |cx| {
                trace!("HTMLMediaElement event: {event:?}");

                if is_frame_update {
                    frame_task_pending_task.store(false, std::sync::atomic::Ordering::Release);
                    FRAME_TASKS_EXECUTED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                }
                let event = if is_frame_update {
                    PlayerEvent::VideoFrameUpdated(f64::from_bits(
                        latest_frame_wall_task.load(std::sync::atomic::Ordering::Acquire),
                    ))
                } else {
                    event
                };

                let Some(event_handler) = weak_event_handler.upgrade() else {
                    return;
                };

                if let Some(shared_player_id) = shared_player_id_clone.get() {
                    event_handler.lock().unwrap().handle_player_event(cx, *shared_player_id, event);
                } else {
                    error!("Player Action without ID being assigned yet.");
                }
            }));
        })
        .unwrap();
        let player = ServoMedia::get().create_player(
            &client_context_id,
            stream_type,
            action_callback,
            video_renderer,
            audio_renderer,
            Box::new(window.get_player_context()),
        );

        let player_id = {
            let player_guard = player.lock().unwrap();

            // We flag the media to enable download buffering when it's supposed to be big and
            // that happens heuristically for videos with preload="auto" and audio that loops.
            let is_video = matches!(
                self.media_type_id(),
                HTMLMediaElementTypeId::HTMLVideoElement
            );
            let should_enable_download_buffering = if is_video {
                self.Preload() == "auto"
            } else {
                self.Loop()
            };
            if let Err(error) =
                player_guard.set_download_buffering_enabled(should_enable_download_buffering)
            {
                warn!("Could not set download buffering: {error:?}");
            }

            if let Err(error) = player_guard.set_mute(self.is_muted()) {
                warn!("Could not set mute state: {error:?}");
            }

            let id = player_guard.get_id();
            if shared_player_id.set(id).is_err() {
                error!("Error setting player id. Already set?");
            }
            id
        };

        *self.player.borrow_mut() = Some(player);
        self.register_player_memory_association();

        let weak_video_renderer = Arc::downgrade(&self.video_renderer);

        self.video_renderer
            .lock()
            .unwrap()
            .setup(player_id, weak_video_renderer);

        Ok(())
    }

    /// Rough estimate of the native memory a media player can retain (decoder
    /// state plus buffered/decoded frames), reported to the JS engine so that
    /// unreachable media elements create enough garbage-collection pressure to
    /// actually be collected. Without this, detached media elements keep their
    /// players — and the pipelines' buffered frames — alive indefinitely
    /// because the collector sees no reason to run.
    const ESTIMATED_PLAYER_BYTES: usize = 32 * 1024 * 1024;

    fn register_player_memory_association(&self) {
        let jsobject = self.reflector().get_jsobject().get();
        *self.player_memory_association.borrow_mut() =
            PlayerMemoryAssociation::new(jsobject, Self::ESTIMATED_PLAYER_BYTES);
    }

    fn reset_media_player(&self, no_gc: &NoGC) {
        if self.player.borrow().is_none() {
            return;
        }

        if let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().stop()
        {
            error!("Could not stop player: {error:?}");
        }

        *self.player.borrow_mut() = None;
        self.player_memory_association.borrow_mut().take();
        self.video_renderer.lock().unwrap().reset();
        *self.event_handler.borrow_mut() = None;

        if let Some(video_element) = self.downcast::<HTMLVideoElement>() {
            video_element.set_natural_dimensions(no_gc, None, None);
        }
    }

    pub(crate) fn set_audio_track(&self, idx: usize, enabled: bool) {
        if let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().set_audio_track(idx as i32, enabled)
        {
            warn!("Could not set audio track {error:?}");
        }
    }

    pub(crate) fn set_video_track(&self, idx: usize, enabled: bool) {
        if let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().set_video_track(idx as i32, enabled)
        {
            warn!("Could not set video track: {error:?}");
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#direction-of-playback>
    fn direction_of_playback(&self) -> PlaybackDirection {
        // If the element's playbackRate is positive or zero, then the direction of playback is
        // forwards. Otherwise, it is backwards.
        if self.playback_rate.get() >= 0. {
            PlaybackDirection::Forwards
        } else {
            PlaybackDirection::Backwards
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#ended-playback>
    fn ended_playback(&self, loop_condition: LoopCondition) -> bool {
        // A media element is said to have ended playback when:

        // The element's readyState attribute is HAVE_METADATA or greater, and
        if self.ready_state.get() < ReadyState::HaveMetadata {
            return false;
        }

        let playback_position = self.current_playback_position.get();

        match self.direction_of_playback() {
            // Either: The current playback position is the end of the media resource, and the
            // direction of playback is forwards, and the media element does not have a loop
            // attribute specified.
            PlaybackDirection::Forwards => {
                playback_position >= self.Duration() &&
                    (loop_condition == LoopCondition::Ignored || !self.Loop())
            },
            // Or: The current playback position is the earliest possible position, and the
            // direction of playback is backwards.
            PlaybackDirection::Backwards => playback_position <= self.earliest_possible_position(),
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#reaches-the-end>
    fn end_of_playback_in_forwards_direction(&self, cx: &mut JSContext) {
        // When the current playback position reaches the end of the media resource when the
        // direction of playback is forwards, then the user agent must follow these steps:

        // Step 1. If the media element has a loop attribute specified, then seek to the earliest
        // posible position of the media resource and return.
        if self.Loop() {
            if self.is_mse_backed() {
                // MSE loop restart through full pipeline rebuild (sec-media-loop):
                // every in-place backward-seek mechanism is measured dead in a
                // pipeline that reached terminal EOS — plain continuation dies
                // to the demuxer wipe, resequence injection is non-adoptable,
                // appsrc recreation is not-linked, and resuming playback
                // re-instantiates the source element losing every pushed byte
                // (probe-verified across four independent harness runs). The
                // rebuild path is the proven progressive-loop recovery: fresh
                // pipeline, fresh demuxer, clean parse by construction. The
                // source buffers retain every fragment script-side; the
                // re-attach refeed machinery replays them into the new
                // pipeline, and playback restarts through the normal steps.
                self.media_element_load_algorithm(cx);
                self.internal_play_steps(cx);
                return;
            }
            // Progressive loop restart through the same rebuild: the cheap
            // in-place seek is measured dead here too — the loop-restart seek
            // reaches the player and is forwarded to gstplay verbatim
            // (instrumented: seek_directed time=0.00 backward=true once per
            // iteration), but a pipeline that reached terminal EOS silently
            // never executes it. The watchdog re-play then visibly loops the
            // decode while the byte stream never repositions, leaving every
            // position truth ill-defined — currentTime pins at zero forever
            // on any looping progressive video. The rebuild is heavier per
            // iteration (the resource is re-fetched into a fresh pipeline)
            // but correct, and looping progressive clips are short by nature.
            self.media_element_load_algorithm(cx);
            self.internal_play_steps(cx);
            return;
        }

        // Step 2. As defined above, the ended IDL attribute starts returning true once the event
        // loop returns to step 1.

        // Step 3. Queue a media element task given the media element and the following steps:
        let this = Trusted::new(self);
        let generation_id = self.generation_id.get();

        self.owner_global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(reaches_the_end_steps: move |cx| {
                let this = this.root();
                if generation_id != this.generation_id.get() {
                    return;
                }

                // Step 3.1. Fire an event named timeupdate at the media element.
                this.upcast::<EventTarget>().fire_event(cx, atom!("timeupdate"));

                // Step 3.2. If the media element has ended playback, the direction of playback is
                // forwards, and paused is false, then:
                if this.ended_playback(LoopCondition::Included) &&
                    this.direction_of_playback() == PlaybackDirection::Forwards &&
                    !this.Paused() {
                    // Step 3.2.1. Set the paused attribute to true.
                    this.paused.set(true);

                    // Step 3.2.2. Fire an event named pause at the media element.
                    this.upcast::<EventTarget>().fire_event(cx, atom!("pause"));

                    // Step 3.2.3. Take pending play promises and reject pending play promises with
                    // the result and an "AbortError" DOMException.
                    this.take_pending_play_promises(Err(Error::Abort(Some("Media playback finished".into()))));
                    this.fulfill_in_flight_play_promises(cx, |_| ());
                }

                // Step 3.3. Fire an event named ended at the media element.
                this.upcast::<EventTarget>().fire_event(cx, atom!("ended"));

                this.update_keep_alive();
            }));

        // <https://html.spec.whatwg.org/multipage/#dom-media-have_current_data>
        self.change_ready_state(cx, ReadyState::HaveCurrentData);
    }

    /// <https://html.spec.whatwg.org/multipage/#reaches-the-end>
    fn end_of_playback_in_backwards_direction(&self) {
        // When the current playback position reaches the earliest possible position of the media
        // resource when the direction of playback is backwards, then the user agent must only queue
        // a media element task given the media element to fire an event named timeupdate at the
        // element.
        if self.current_playback_position.get() <= self.earliest_possible_position() {
            self.queue_media_element_task_to_fire_event(atom!("timeupdate"));
            self.update_keep_alive();
        }
    }

    fn playback_end(&self, cx: &mut JSContext) {
        // Abort the following steps of the end of playback if seeking is in progress.
        if self.seeking.get() {
            return;
        }

        match self.direction_of_playback() {
            PlaybackDirection::Forwards => self.end_of_playback_in_forwards_direction(cx),
            PlaybackDirection::Backwards => self.end_of_playback_in_backwards_direction(),
        }
    }

    fn playback_error(&self, cx: &mut JSContext, error: &str) {
        error!("Player error: {:?}", error);

        // A progressive push-mode seek after natural EOF can lose qtdemux's
        // movie index before appsrc restarts the byte fetch. gst reports that
        // translation failure as a seek error. It is recoverable for a loop
        // restart because the target is always the earliest position.
        if self.Loop() && !self.is_mse_backed() && error.starts_with("Failed to seek") {
            // Rebuild through the complete media load state machine;
            // progressive loops whose demuxer retained its index continue to
            // use the cheap in-place seek path and never reach this branch.
            self.media_element_load_algorithm(cx);
            self.internal_play_steps(cx);
            return;
        }

        // If we have already flagged an error condition while processing
        // the network response, we should silently skip any observable
        // errors originating while decoding the erroneous response.
        if self.in_error_state() {
            return;
        }

        // <https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list>
        if self.ready_state.get() == ReadyState::HaveNothing {
            // => "If the media data can be fetched but is found by inspection to be in an
            // unsupported format, or can otherwise not be rendered at all"
            self.media_data_processing_failure_steps(cx);
        } else {
            // => "If the media data is corrupted"
            self.media_data_processing_fatal_steps(cx, MEDIA_ERR_DECODE);
        }
    }

    fn playback_metadata_updated(
        &self,
        cx: &mut JSContext,
        metadata: &servo_media::player::metadata::Metadata,
    ) {
        // The following steps should be run once on the initial `metadata` signal from the media
        // engine.
        if self.ready_state.get() != ReadyState::HaveNothing {
            return;
        }

        // Restore the saved position when rebuilding after an offscreen eviction.
        if self.evicted_resume_position.get() >= 0.0 {
            let position = self.evicted_resume_position.get();
            self.evicted_resume_position.set(-1.0);
            self.seek(position, /* approximate_for_speed */ false);
        }

        // https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list
        // => "If the media resource is found to have an audio track"
        for (i, _track) in metadata.audio_tracks.iter().enumerate() {
            let audio_track_list = self.AudioTracks(cx);

            // Step 1. Create an AudioTrack object to represent the audio track.
            let kind = match i {
                0 => DOMString::from_static("main"),
                _ => DOMString::new(),
            };

            let audio_track = AudioTrack::new(
                cx,
                self.global().as_window(),
                DOMString::new(),
                kind,
                DOMString::new(),
                DOMString::new(),
                Some(&*audio_track_list),
            );

            // Steps 2. Update the media element's audioTracks attribute's AudioTrackList object
            // with the new AudioTrack object.
            audio_track_list.add(&audio_track);

            // Step 3. Let enable be unknown.
            // Step 4. If either the media resource or the URL of the current media resource
            // indicate a particular set of audio tracks to enable, or if the user agent has
            // information that would facilitate the selection of specific audio tracks to
            // improve the user's experience, then: if this audio track is one of the ones to
            // enable, then set enable to true, otherwise, set enable to false.
            if let Some(servo_url) = self.resource_url.borrow().as_ref() {
                let fragment = MediaFragmentParser::from(servo_url);
                if let Some(id) = fragment.id() &&
                    audio_track.id() == id
                {
                    audio_track_list.set_enabled(audio_track_list.len() - 1, true);
                }

                if fragment.tracks().contains(&audio_track.kind().into()) {
                    audio_track_list.set_enabled(audio_track_list.len() - 1, true);
                }
            }

            // Step 5. If enable is still unknown, then, if the media element does not yet have an
            // enabled audio track, then set enable to true, otherwise, set enable to false.
            // Step 6. If enable is true, then enable this audio track, otherwise, do not enable
            // this audio track.
            if audio_track_list.enabled_index().is_none() {
                audio_track_list.set_enabled(audio_track_list.len() - 1, true);
            }

            // Step 7. Fire an event named addtrack at this AudioTrackList object, using TrackEvent,
            // with the track attribute initialized to the new AudioTrack object.
            let event = TrackEvent::new(
                cx,
                self.global().as_window(),
                atom!("addtrack"),
                false,
                false,
                &Some(VideoTrackOrAudioTrackOrTextTrack::AudioTrack(audio_track)),
            );

            event
                .upcast::<Event>()
                .fire(cx, audio_track_list.upcast::<EventTarget>());
        }

        // => "If the media resource is found to have a video track"
        for (i, _track) in metadata.video_tracks.iter().enumerate() {
            let video_track_list = self.VideoTracks(cx);

            // Step 1. Create a VideoTrack object to represent the video track.
            let kind = match i {
                0 => DOMString::from_static("main"),
                _ => DOMString::new(),
            };

            let video_track = VideoTrack::new(
                cx,
                self.global().as_window(),
                DOMString::new(),
                kind,
                DOMString::new(),
                DOMString::new(),
                Some(&*video_track_list),
            );

            // Steps 2. Update the media element's videoTracks attribute's VideoTrackList object
            // with the new VideoTrack object.
            video_track_list.add(&video_track);

            // Step 3. Let enable be unknown.
            // Step 4. If either the media resource or the URL of the current media resource
            // indicate a particular set of video tracks to enable, or if the user agent has
            // information that would facilitate the selection of specific video tracks to
            // improve the user's experience, then: if this video track is the first such video
            // track, then set enable to true, otherwise, set enable to false.
            if let Some(track) = video_track_list.item(0) &&
                let Some(servo_url) = self.resource_url.borrow().as_ref()
            {
                let fragment = MediaFragmentParser::from(servo_url);
                if let Some(id) = fragment.id() {
                    if track.id() == id {
                        video_track_list.set_selected(0, true);
                    }
                } else if fragment.tracks().contains(&track.kind().into()) {
                    video_track_list.set_selected(0, true);
                }
            }

            // Step 5. If enable is still unknown, then, if the media element does not yet have a
            // selected video track, then set enable to true, otherwise, set enable to false.
            // Step 6. If enable is true, then select this track and unselect any previously
            // selected video tracks, otherwise, do not select this video track. If other tracks are
            // unselected, then a change event will be fired.
            if video_track_list.selected_index().is_none() {
                video_track_list.set_selected(video_track_list.len() - 1, true);
            }

            // Step 7. Fire an event named addtrack at this VideoTrackList object, using TrackEvent,
            // with the track attribute initialized to the new VideoTrack object.
            let event = TrackEvent::new(
                cx,
                self.global().as_window(),
                atom!("addtrack"),
                false,
                false,
                &Some(VideoTrackOrAudioTrackOrTextTrack::VideoTrack(video_track)),
            );

            event
                .upcast::<Event>()
                .fire(cx, video_track_list.upcast::<EventTarget>());
        }

        // => "Once enough of the media data has been fetched to determine the duration..."

        // TODO Step 1. Establish the media timeline for the purposes of the current playback
        // position and the earliest possible position, based on the media data.

        // TODO Step 2. Update the timeline offset to the date and time that corresponds to the zero
        // time in the media timeline established in the previous step, if any. If no explicit time
        // and date is given by the media resource, the timeline offset must be set to Not-a-Number
        // (NaN).

        // Step 3. Set the current playback position and the official playback position to the
        // earliest possible position.
        let earliest_possible_position = self.earliest_possible_position();
        self.current_playback_position
            .set(earliest_possible_position);
        self.official_playback_position
            .set(earliest_possible_position);

        // Step 4. Update the duration attribute with the time of the last frame of the resource, if
        // known, on the media timeline established above. If it is not known (e.g. a stream that is
        // in principle infinite), update the duration attribute to the value positive Infinity.
        // Note: The user agent will queue a media element task given the media element to fire an
        // event named durationchange at the element at this point.
        self.duration.set(
            metadata
                .duration
                .map_or(f64::INFINITY, |duration| duration.as_secs_f64()),
        );
        self.queue_media_element_task_to_fire_event(atom!("durationchange"));

        // Step 5. For video elements, set the videoWidth and videoHeight attributes, and queue a
        // media element task given the media element to fire an event named resize at the media
        // element.
        if let Some(video_element) = self.downcast::<HTMLVideoElement>() {
            video_element.set_natural_dimensions(
                cx.no_gc(),
                Some(metadata.width),
                Some(metadata.height),
            );
            self.queue_media_element_task_to_fire_event(atom!("resize"));
        }

        // Step 6. Set the readyState attribute to HAVE_METADATA.
        self.change_ready_state(cx, ReadyState::HaveMetadata);

        // The backend's paused/playing state change may have been signalled
        // before this metadata update; the HaveEnoughData advancement it would
        // have caused is replayed now so the element does not stall at
        // HAVE_METADATA forever.
        if self.advance_after_metadata.replace(false) {
            self.change_ready_state(cx, ReadyState::HaveEnoughData);
        }

        // Step 7. Let jumped be false.
        let mut jumped = false;

        // Step 8. If the media element's default playback start position is greater than zero, then
        // seek to that time, and let jumped be true.
        if self.default_playback_start_position.get() > 0. {
            self.seek(
                self.default_playback_start_position.get(),
                /* approximate_for_speed */ false,
            );
            jumped = true;
        }

        // Step 9. Set the media element's default playback start position to zero.
        self.default_playback_start_position.set(0.);

        // Step 10. Let the initial playback position be 0.
        // Step 11. If either the media resource or the URL of the current media resource indicate a
        // particular start time, then set the initial playback position to that time and, if jumped
        // is still false, seek to that time.
        if let Some(servo_url) = self.resource_url.borrow().as_ref() {
            let fragment = MediaFragmentParser::from(servo_url);
            if let Some(initial_playback_position) = fragment.start() &&
                initial_playback_position > 0. &&
                initial_playback_position < self.duration.get() &&
                !jumped
            {
                self.seek(
                    initial_playback_position,
                    /* approximate_for_speed */ false,
                )
            }
        }

        // Step 12. If there is no enabled audio track, then enable an audio track. This will cause
        // a change event to be fired.
        // Step 13. If there is no selected video track, then select a video track. This will cause
        // a change event to be fired.
        // Note that these steps are already handled by the earlier media track processing.

        let global = self.global();
        let window = global.as_window();

        // Update the media session metadata title with the obtained metadata.
        window.Navigator(cx).MediaSession(cx).update_title(
            metadata
                .title
                .clone()
                .unwrap_or(window.get_url().into_string()),
        );
    }

    fn playback_duration_changed(&self, duration: Option<Duration>) {
        let duration = duration.map_or(f64::INFINITY, |duration| duration.as_secs_f64());

        if self.duration.get() == duration {
            return;
        }

        // Live-detection (sec-win16): upward revisions of an already-finite
        // duration mean the media timeline is still growing — the stream is
        // live. Two or more revisions required so a one-off VOD duration
        // refinement cannot false-positive.
        let prev = self.duration.get();
        if prev.is_finite() && duration.is_finite() && duration > prev + 0.5 {
            self.duration_growth_count
                .set(self.duration_growth_count.get() + 1);
        }

        self.duration.set(duration);

        // When the length of the media resource changes to a known value (e.g. from being unknown
        // to known, or from a previously established length to a new length), the user agent must
        // queue a media element task given the media element to fire an event named durationchange
        // at the media element.
        // <https://html.spec.whatwg.org/multipage/#offsets-into-the-media-resource:media-resource-22>
        self.queue_media_element_task_to_fire_event(atom!("durationchange"));

        // If the duration is changed such that the current playback position ends up being greater
        // than the time of the end of the media resource, then the user agent must also seek to the
        // time of the end of the media resource.
        if self.current_playback_position.get() > duration {
            self.seek(duration, /* approximate_for_speed */ false);
        }
    }

    fn playback_video_frame_updated(&self, cx: &mut JSContext, presented_wall: f64) {
        frame_prof_maybe_dump();
        let no_gc = &cx.no_gc();
        let Some(video_element) = self.downcast::<HTMLVideoElement>() else {
            return;
        };

        // Whenever the natural width or natural height of the video changes (including, for
        // example, because the selected video track was changed), if the element's readyState
        // attribute is not HAVE_NOTHING, the user agent must queue a media element task given
        // the media element to fire an event named resize at the media element.
        // <https://html.spec.whatwg.org/multipage/#concept-video-intrinsic-width>

        // The event for the prerolled frame from media engine could reached us before the media
        // element HAVE_METADATA ready state so subsequent steps will be cancelled.
        if self.ready_state.get() == ReadyState::HaveNothing {
            return;
        }

        if let Some(frame) = self.video_renderer.lock().unwrap().current_frame() {
            if video_element.set_natural_dimensions(
                no_gc,
                Some(frame.width as u32),
                Some(frame.height as u32),
            ) {
                self.queue_media_element_task_to_fire_event(atom!("resize"));
            } else {
                // Steady-state frame contents update under stable image keys
                // through painter resource transactions, so the display list
                // only needs rebuilding when the key itself changes (first
                // frame, format/size re-key). Per-frame damage would force a
                // restyle plus layout invalidation for every decoded frame
                // without changing anything layout can observe.
                if self.frame_dirty_key.get() != Some(frame.image_key) {
                    FRAME_DIRTIES.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    self.frame_dirty_key.set(Some(frame.image_key));
                    self.upcast::<Node>().dirty(no_gc, NodeDamage::Other);
                }
            }
        }

        // rVFC + getVideoPlaybackQuality feed: one call per presented frame.
        // Players (twitch, youtube) measure presentation smoothness through
        // these APIs — with them absent the player concludes a permanent
        // stall and fires pause-recovery cycles (measured on live twitch).
        let media_time: f64 = *self.CurrentTime();
        video_element.on_frame_presented(cx, media_time, presented_wall);
    }

    fn playback_need_data(&self, cx: &JSContext) {
        // The media engine signals that the source needs more data. If we already have a valid
        // fetch request, we do nothing. Otherwise, if we have no request and the previous request
        // was cancelled because we got an EnoughData event, we restart fetching where we left.
        // Compute the resume decision in a narrow scope: fetch_request
        // borrows the fetch context mutably, so it must not run while this
        // immutable borrow is still live.
        let backoff_cancelled = self
            .current_fetch_context
            .borrow()
            .as_ref()
            .is_some_and(|current_fetch_context| {
                current_fetch_context.cancel_reason() == &Some(CancelReason::Backoff)
            });
        if backoff_cancelled {
            // Byte-accurate resume: the demuxer's position never moved
            // during the backoff — only the feed paused — so the correct
            // resume is a fetch restart at the exact byte offset where
            // pushing stopped, with no seek at all. The old time-seek-by-
            // playback-position actively broke the feed: need-data never
            // re-fired after it, wedging playback once the buffered burst
            // drained (measured: buffering 0% -> buffering-pause at the
            // exact moment the initial burst ran out).
            self.need_data_edge_consumed.set(false);
            eprintln!("[mse] need-data: byte-resume refetch at {}", self.bytes_fed.get());
            self.fetch_request(cx, Some(self.bytes_fed.get()), None);
            // The fresh data source starts locked (the lock exists to hold
            // pushes until first need-data primes the pipeline). A resume
            // refetch happens precisely BECAUSE the pipeline is already
            // primed and starving — and need-data is edge-triggered, so no
            // second edge will ever arrive to perform the fallthrough
            // unlock. Leaving it locked starves playback permanently with
            // bytes queued in memory (measured: server serves the 206, zero
            // pushes, consumption frozen mid-stream).
            if let Some(ctx) = self.current_fetch_context.borrow().as_ref() {
                ctx.data_source().borrow_mut().set_locked(false);
            }
            return;
        }
        if self
            .current_fetch_context
            .borrow()
            .as_ref()
            .is_some_and(|current_fetch_context| current_fetch_context.cancel_reason().is_some())
        {
            return;
        }

        // Fallthrough: a need-data edge is being consumed without a
        // refetch (fetch still in-flight or queue drain only). If this
        // fetch is Backoff-cancelled later, gst will not re-fire the edge —
        // the cancel path must pair the resume itself.
        self.need_data_edge_consumed.set(true);
        if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() &&
            let Err(e) = {
                let mut data_source = current_fetch_context.data_source().borrow_mut();
                data_source.set_locked(false);
                data_source.process_into_player_from_queue(self.player.borrow().as_ref().unwrap(), &self.bytes_fed)
            }
        {
            // If we are pushing too much data and we know that we can
            // restart the download later from where we left, we cancel
            // the current request. Otherwise, we continue the request
            // assuming that we may drop some frames.
            if e == PlayerError::EnoughData {
                eprintln!("[mse] need-data drain: push hit EnoughData — backoff-cancel");
                current_fetch_context.cancel(CancelReason::Backoff);
            }
        }
    }

    fn playback_enough_data(&self, cx: &JSContext) {
        // The media engine signals that the source has enough data and asks us to stop pushing bytes
        // to avoid excessive buffer queueing, so we cancel the ongoing fetch request if we are able
        // to restart it from where we left. Otherwise, we continue the current fetch request,
        // assuming that some frames will be dropped.
        //
        // Never backoff-cancel before first data reaches the demuxer: the
        // resume path re-seeks by playback position rather than resuming the
        // byte stream, and at startup the position is still zero — over real
        // network latency the initial fill overflows the player queue before
        // the demuxer finishes probing, and cancel-then-reseek-to-zero
        // livelocks playback permanently in a cancel-refetch storm.
        let mut cancelled_for_backoff = false;
        if let Some(ref mut current_fetch_context) = *self.current_fetch_context.borrow_mut() &&
            current_fetch_context.is_seekable()
        {
            eprintln!("[mse] enough-data: backoff-cancel (edge_consumed={})", self.need_data_edge_consumed.get());
            current_fetch_context.cancel(CancelReason::Backoff);
            cancelled_for_backoff = true;
        }
        // Pairing requirement: every Backoff cancel must eventually be
        // matched by a resume refetch. Normally the next need-data edge
        // does that, but if the edge already fired while the fetch was
        // still in-flight (events cross in the task queue), it is consumed
        // and gst will not emit another — refetch now or starve forever.
        if cancelled_for_backoff && self.need_data_edge_consumed.replace(false) {
            eprintln!("[mse] enough-data: PAIRED resume refetch at {}", self.bytes_fed.get());
            self.fetch_request(cx, Some(self.bytes_fed.get()), None);
            // Same unlock requirement as the need-data resume path: the
            // pipeline is already primed, no future need-data edge is
            // guaranteed, so the fresh data source must not stay locked.
            if let Some(ctx) = self.current_fetch_context.borrow().as_ref() {
                ctx.data_source().borrow_mut().set_locked(false);
            }
        }
    }

    fn playback_position_changed(&self, cx: &mut JSContext, position: f64) {
        // Progressive backends can continue reporting pipeline clock time
        // after natural EOF while loop recovery is being rebuilt. That time
        // is not media presentation time: no frames beyond duration exist.
        // Preserve the media-element invariant that finite progressive
        // currentTime never runs past the end of the resource. MSE/live
        // positions use their own presentation-time truth and are exempt.
        let position = if !self.is_mse_backed() && self.duration.get().is_finite() {
            position.min(self.duration.get())
        } else {
            position
        };
        // Abort the following steps of the current time update if seeking is in progress.
        // MSE exception: the seeking gate exists for seekable-file semantics where
        // the engine's position is indeterminate mid-seek. Servo MSE seeks are
        // byte-oriented — forward seeks are passthroughs and backward seeks are
        // reset+refeed — but in both cases the pipeline never stops presenting
        // frames whose media time IS the position truth (sec-win14 inversion).
        // Gating that truth on seek completion deadlocks live playback: player.js
        // seek dances keep seeking latched (each new seek cancels the previous
        // completion task via the generation check), currentTime freezes at the
        // last seek target, player.js stall-detection pauses, and the pause
        // spiral wedges the stream permanently (measured on twitch boot: vt
        // frozen at the exact last seek target while the pipeline presented
        // 52k frames at a healthy advancing position).
        if self.seeking.get() && !self.is_mse_backed() {
            return;
        }

        let _ = self
            .played
            .borrow_mut()
            .add(self.current_playback_position.get(), position);
        self.current_playback_position.set(position);
        self.official_playback_position.set(position);
        // https://html.spec.whatwg.org/multipage/#playing-the-media-resource
        // > When the current playback position of a media element changes (e.g. due to playback or seeking),
        // > the user agent must run the time marches on steps.
        // > To support use cases that depend on the timing accuracy of cue event firing,
        // > such as synchronizing captions with shot changes in a video,
        // > user agents should fire cue events as close as possible to their position on the media timeline,
        // > and ideally within 20 milliseconds.
        // > If the current playback position changes while the steps are running,
        // > then the user agent must wait for the steps to complete, and then must immediately rerun the steps.
        // > These steps are thus run as often as possible or needed.
        self.time_marches_on(cx, PlaybackPositionWasMoved::NormalPlayback);

        let media_position_state =
            MediaPositionState::new(self.duration.get(), self.playback_rate.get(), position);
        debug!(
            "Sending media session event set position state {:?}",
            media_position_state
        );
        self.send_media_session_event(
            cx,
            MediaSessionEvent::SetPositionState(media_position_state),
        );
    }

    fn playback_seek_done(&self, cx: &JSContext, position: f64) {
        // If the seek was initiated by script or by the user agent itself continue with the
        // following steps, otherwise abort.
        let delta = (position - self.current_seek_position.get()).abs();
        if !self.seeking.get() || delta > SEEK_POSITION_THRESHOLD {
            return;
        }

        // <https://html.spec.whatwg.org/multipage/#dom-media-seek>
        // Step 13. Await a stable state.
        let task = MediaElementMicrotask::Seeked {
            elem: Dom::from_ref(self),
            generation_id: self.generation_id.get(),
        };

        ScriptThread::await_stable_state(cx, Box::new(task));
    }

    fn playback_state_changed(&self, cx: &mut JSContext, state: &PlaybackState) {
        let mut media_session_playback_state = MediaSessionPlaybackState::None_;
        match *state {
            PlaybackState::Paused => {
                media_session_playback_state = MediaSessionPlaybackState::Paused;
                if self.ready_state.get() == ReadyState::HaveMetadata {
                    self.change_ready_state(cx, ReadyState::HaveEnoughData);
                } else if self.ready_state.get() == ReadyState::HaveNothing {
                    self.advance_after_metadata.set(true);
                } else if self.ready_state.get() < ReadyState::HaveEnoughData {
                    // Data availability recovered while paused: readiness is
                    // about buffered data, not play state — players waiting on
                    // canplay before resuming deadlock without this.
                    self.change_ready_state(cx, ReadyState::HaveEnoughData);
                }
            },
            PlaybackState::Playing => {
                media_session_playback_state = MediaSessionPlaybackState::Playing;
                if self.ready_state.get() == ReadyState::HaveMetadata {
                    self.change_ready_state(cx, ReadyState::HaveEnoughData);
                } else if self.ready_state.get() == ReadyState::HaveNothing {
                    self.advance_after_metadata.set(true);
                } else if self.ready_state.get() < ReadyState::HaveEnoughData {
                    // Recovery from a starvation downgrade: re-fire the
                    // readiness events. Player state machines (twitch boot
                    // dance, stall recovery) wait on canplay after buffering —
                    // without re-firing they deadlock paused (measured live:
                    // frozen boots revive fully on a single manual play()).
                    self.change_ready_state(cx, ReadyState::HaveEnoughData);
                }
            },
            PlaybackState::Buffering => {
                // Starvation: downgrade so the transition machinery fires
                // waiting (and canplay re-fires on recovery). Without the
                // downgrade readyState sticks at HaveEnoughData forever and
                // no recovery event ever fires again.
                if self.ready_state.get() > ReadyState::HaveCurrentData {
                    self.change_ready_state(cx, ReadyState::HaveCurrentData);
                }
                // Do not send the media session playback state change event
                // in this case as a None_ state is expected to clean up the
                // session.
                return;
            },
            _ => {},
        };
        debug!(
            "Sending media session event playback state changed to {:?}",
            media_session_playback_state
        );
        self.send_media_session_event(
            cx,
            MediaSessionEvent::PlaybackStateChange(media_session_playback_state),
        );
    }

    fn seekable(&self) -> TimeRangesContainer {
        if let Some(ref ms) = *self.media_source.borrow() {
            // MSE with a finite duration: every position is reachable by feeding
            // data on demand, so the whole presentation is seekable — matching
            // Chrome/Firefox behavior (YouTube seeks rely on this; clamping
            // targets against the ever-shifting buffered union breaks backward
            // seeks and re-feeding entirely). Live (infinite duration) falls
            // back to the buffered union.
            let duration = self.Duration();
            if duration.is_finite() && duration > 0.0 {
                let mut ranges = TimeRangesContainer::default();
                let _ = ranges.add(0.0, duration);
                return ranges;
            }
            return ms.buffered_value();
        }
        let mut seekable = TimeRangesContainer::default();
        if let Some(ref player) = *self.player.borrow() {
            let ranges = player.lock().unwrap().seekable();
            for range in ranges {
                let _ = seekable.add(range.start, range.end);
            }
        }
        seekable
    }

    /// <https://html.spec.whatwg.org/multipage/#earliest-possible-position>
    fn earliest_possible_position(&self) -> f64 {
        self.seekable()
            .start(0)
            .unwrap_or_else(|_| self.current_playback_position.get())
    }

    fn render_controls(&self, cx: &mut JSContext) {
        if self.borrow_for_shadow_tree().is_some() {
            // Bail out if we are already showing the controls.
            return;
        }
        let _ = self.shadow_tree(cx);

        // https://html.spec.whatwg.org/multipage/#embedded-content-rendering-rules:rules-for-updating-the-text-track-rendering
        // > When the user agent starts exposing a user interface for a video element,
        // > the user agent should run the rules for updating the text track rendering
        // > of each of the text tracks in the video element's list of text tracks
        // > that are showing and whose text track kind is one of subtitles or captions
        // > (e.g., for text tracks based on WebVTT,
        // > the rules for updating the display of WebVTT text tracks). [WEBVTT]
        self.run_rules_for_updating_the_text_track_rendering_for_current_tracks(cx);
    }

    fn remove_controls(&self, cx: &mut JSContext) {
        if let Some(id) = self.media_controls_id.borrow_mut().take() {
            // We also rerun this when removing controls, even if time marches on
            // hasn't run yet. That way, existing cues that are rendered will be
            // repositioned accordingly
            self.run_rules_for_updating_the_text_track_rendering_for_current_tracks(cx);
            self.owner_document().unregister_media_controls(&id);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#embedded-content-rendering-rules:rules-for-updating-the-text-track-rendering>
    fn run_rules_for_updating_the_text_track_rendering_for_current_tracks(
        &self,
        cx: &mut JSContext,
    ) {
        if let Some(text_track_list) = self.text_tracks_list.get() {
            RulesForUpdatingTheTextTrackRendering::WebVTT.run(
                cx,
                self,
                text_track_list
                    .iter(cx.no_gc())
                    .map(|text_track| text_track.as_rooted())
                    .collect(),
                None,
                ShouldResetRenderingControls::Yes,
            );
        }
    }

    /// Gets the video frame at the current playback position.
    pub(crate) fn get_current_frame(&self) -> Option<VideoFrame> {
        self.video_renderer
            .lock()
            .unwrap()
            .current_frame_holder()
            .map(|holder| holder.get_frame())
    }

    /// Gets the current frame of the video element to present, if any.
    /// <https://html.spec.whatwg.org/multipage/#the-video-element:the-video-element-7>
    pub(crate) fn get_current_frame_to_present(&self) -> Option<MediaFrame> {
        let (current_frame, poster_frame) = {
            let renderer = self.video_renderer.lock().unwrap();
            (renderer.current_frame(), renderer.poster_frame())
        };

        // If the show poster flag is set (or there is no current video frame to
        // present) AND there is a poster frame, present that.
        if (self.show_poster.get() || current_frame.is_none()) && poster_frame.is_some() {
            return poster_frame;
        }

        current_frame
    }

    pub(crate) fn show_poster(&self) -> bool {
        self.show_poster.get()
    }

    pub(crate) fn current_src_url(&self) -> Option<ServoUrl> {
        // This is read from the layout thread (HTMLMediaData construction)
        // while the script thread can write it concurrently. A std Mutex
        // serializes the two instead of panicking, which is what the previous
        // AtomicRefCell did on contention — the ebay-class
        // `atomic_refcell: already immutably borrowed` crash.
        let src = self.current_src.lock().unwrap().clone();
        ServoUrl::parse(&src).ok()
    }

    /// By default the audio is rendered through the audio sink automatically
    /// selected by the servo-media Player instance. However, in some cases, like
    /// the WebAudio MediaElementAudioSourceNode, we need to set a custom audio
    /// renderer.
    pub(crate) fn set_audio_renderer(
        &self,
        cx: &mut JSContext,
        audio_renderer: Option<Arc<Mutex<dyn AudioRenderer>>>,
    ) {
        *self.audio_renderer.borrow_mut() = audio_renderer;

        let had_player = {
            if let Some(ref player) = *self.player.borrow() {
                if let Err(error) = player.lock().unwrap().stop() {
                    error!("Could not stop player: {error:?}");
                }
                true
            } else {
                false
            }
        };

        if had_player {
            self.media_element_load_algorithm(cx);
        }
    }

    fn send_media_session_event(&self, cx: &mut JSContext, event: MediaSessionEvent) {
        let global = self.global();
        let media_session = global.as_window().Navigator(cx).MediaSession(cx);

        media_session.register_media_instance(self);

        media_session.send_event(event);
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-load-resource>
    pub(crate) fn origin_is_clean(&self) -> bool {
        // Step 5.local (media provider object).
        if self.src_object.borrow().is_some() {
            // The resource described by the current media resource, if any,
            // contains the media data. It is CORS-same-origin.
            return true;
        }

        // Step 5.remote (URL record).
        if self.resource_url.borrow().is_some() {
            // Update the media data with the contents
            // of response's unsafe response obtained in this fashion.
            // Response can be CORS-same-origin or CORS-cross-origin;
            if let Some(ref current_fetch_context) = *self.current_fetch_context.borrow() {
                return current_fetch_context.origin_is_clean();
            }
        }

        true
    }

    /// <https://html.spec.whatwg.org/multipage/#list-of-newly-introduced-cues>
    pub(crate) fn add_newly_added_cue(&self, cx: &mut JSContext, cue: &TextTrackCue) {
        // > Whenever a text track cue is added to the list of cues of a text track
        // > that is in the list of text tracks for a media element,
        // > that cue must be added to the media element's list of newly introduced cues.
        self.newly_introduced_cues
            .borrow_mut()
            .push(Dom::from_ref(cue));
        // > When a media element's list of newly introduced cues has new cues added
        // > while the media element's show poster flag is not set,
        // > then the user agent must run the time marches on steps.
        if !self.show_poster.get() {
            self.time_marches_on(cx, PlaybackPositionWasMoved::ExplicitMove);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#list-of-newly-introduced-cues>
    pub(crate) fn was_added_to_list_of_text_tracks(&self, cx: &mut JSContext, track: &TextTrack) {
        // > Whenever a text track is added to the list of text tracks for a media element,
        // all of the cues in that text track's list of cues must be added to
        // the media element's list of newly introduced cues.
        let has_new_cues = {
            let cues = track.cues(cx.no_gc());
            for cue in &cues {
                self.newly_introduced_cues
                    .borrow_mut()
                    .push(cue.deref().clone());
            }
            !cues.is_empty()
        };
        // > When a media element's list of newly introduced cues has new cues added
        // > while the media element's show poster flag is not set,
        // > then the user agent must run the time marches on steps.
        if has_new_cues && !self.show_poster.get() {
            self.time_marches_on(cx, PlaybackPositionWasMoved::ExplicitMove);
        }

        // https://html.spec.whatwg.org/multipage/#sourcing-out-of-band-text-tracks
        // > When a text track corresponding to a track element is added to a media element's list of text tracks,
        // > the user agent must queue a media element task given the media element to
        // > run the following steps for the media element:
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(track_event_queue: move |cx| {
                let element = this.root();
                // Step 1. If the element's blocked-on-parser flag is true, then return.
                // TODO
                // Step 2. If the element's did-perform-automatic-track-selection flag is true, then return.
                if element.did_perform_automatic_track_selection.get() {
                    return;
                }
                // Step 3. Honor user preferences for automatic text track selection for this element.
                element.honor_user_preferences_for_automatic_text_track_selection(cx);
            }));
    }

    /// <https://html.spec.whatwg.org/multipage/#honor-user-preferences-for-automatic-text-track-selection>
    fn honor_user_preferences_for_automatic_text_track_selection(&self, cx: &mut JSContext) {
        // Step 1. Perform automatic text track selection for subtitles and captions.
        self.perform_automatic_text_track_selection(
            cx,
            vec![TextTrackKind::Subtitles, TextTrackKind::Captions],
        );
        // Step 2. Perform automatic text track selection for descriptions.
        self.perform_automatic_text_track_selection(cx, vec![TextTrackKind::Descriptions]);
        // Step 3. If there are any text tracks in the media element's list of
        // text tracks whose text track kind is chapters or metadata that correspond to
        // track elements with a default attribute set whose text track mode is set to disabled,
        // then set the text track mode of all such tracks to hidden.
        // TODO
        // Step 4. Set the element's did-perform-automatic-track-selection flag to true.
        self.did_perform_automatic_track_selection.set(true);
    }

    /// <https://html.spec.whatwg.org/multipage/#perform-automatic-text-track-selection>
    fn perform_automatic_text_track_selection(
        &self,
        cx: &mut JSContext,
        text_track_kinds: Vec<TextTrackKind>,
    ) {
        // Step 1. Let candidates be a list consisting of the text tracks in the media element's
        // list of text tracks whose text track kind is one of the kinds that were passed to the algorithm,
        // if any, in the order given in the list of text tracks.
        let Some(text_tracks_list) = self.text_tracks_list.get() else {
            return;
        };
        let candidates: Vec<DomRoot<TextTrack>> = text_tracks_list
            .iter(cx.no_gc())
            .filter(|track| text_track_kinds.contains(&track.Kind()))
            .map(|track| track.as_rooted())
            .collect();
        // Step 2. If candidates is empty, then return.
        if candidates.is_empty() {
            return;
        }
        // Step 3. If any of the text tracks in candidates have a text track mode set to showing, return.
        if candidates
            .iter()
            .any(|candidate| candidate.Mode() == TextTrackMode::Showing)
        {
            return;
        }
        // Step 4. If the user has expressed an interest in having a track from candidates enabled
        // based on its text track kind, text track language, and text track label,
        // then set its text track mode to showing.
        // Otherwise, if there are any text tracks in candidates that correspond to track elements with
        // a default attribute set whose text track mode is set to disabled,
        // then set the text track mode of the first such track to showing.
        if let Some(default_candidate) = candidates.iter().find(|candidate| {
            candidate.associated_track().is_some_and(|track| {
                track
                    .upcast::<Element>()
                    .has_attribute(&local_name!("default"))
            }) && candidate.Mode() == TextTrackMode::Disabled
        }) {
            default_candidate.set_text_track_mode(cx, TextTrackMode::Showing);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#concept-media-muted>
    fn is_muted(&self) -> bool {
        // > A media element is muted if any of the following are true:
        // > * The direction of playback is backwards.
        self.direction_of_playback() == PlaybackDirection::Backwards
        // > * Its muted state is true.
        || self.muted_state.get().unwrap_or_else(|| {
            // > * Its muted state is "default" and it has a muted content attribute.
            self.upcast::<Element>()
                    .has_attribute(&local_name!("muted"))
            // > * Its playbackRate is so low or so high that
            // > * the user agent cannot play audio usefully.
            // TODO
        })
    }
}

impl HTMLMediaElementMethods<crate::DomTypeHolder> for HTMLMediaElement {
    /// <https://html.spec.whatwg.org/multipage/#dom-media-networkstate>
    fn NetworkState(&self) -> u16 {
        self.network_state.get() as u16
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-readystate>
    fn ReadyState(&self) -> u16 {
        self.ready_state.get() as u16
    }

    // https://html.spec.whatwg.org/multipage/#dom-media-autoplay
    make_bool_getter!(Autoplay, "autoplay");
    // https://html.spec.whatwg.org/multipage/#dom-media-autoplay
    make_bool_setter!(SetAutoplay, "autoplay");

    // https://html.spec.whatwg.org/multipage/#attr-media-loop
    make_bool_getter!(Loop, "loop");
    // https://html.spec.whatwg.org/multipage/#attr-media-loop
    make_bool_setter!(SetLoop, "loop");

    // https://html.spec.whatwg.org/multipage/#dom-media-defaultmuted
    make_bool_getter!(DefaultMuted, "muted");
    // https://html.spec.whatwg.org/multipage/#dom-media-defaultmuted
    make_bool_setter!(SetDefaultMuted, "muted");

    // https://html.spec.whatwg.org/multipage/#dom-media-controls
    make_bool_getter!(Controls, "controls");
    // https://html.spec.whatwg.org/multipage/#dom-media-controls
    make_bool_setter!(SetControls, "controls");

    // https://html.spec.whatwg.org/multipage/#dom-media-src
    make_url_getter!(Src, "src");

    // https://html.spec.whatwg.org/multipage/#dom-media-src
    make_url_setter!(SetSrc, "src");

    /// <https://html.spec.whatwg.org/multipage/#dom-media-crossOrigin>
    fn GetCrossOrigin(&self) -> Option<DOMString> {
        reflect_cross_origin_attribute(self.upcast::<Element>())
    }
    /// <https://html.spec.whatwg.org/multipage/#dom-media-crossOrigin>
    fn SetCrossOrigin(&self, cx: &mut JSContext, value: Option<DOMString>) {
        set_cross_origin_attribute(cx, self.upcast::<Element>(), value);
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-muted>
    fn Muted(&self) -> bool {
        // > The muted getter steps are to return true if this is muted; otherwise false.
        self.is_muted()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-muted>
    fn SetMuted(&self, _cx: &mut JSContext, value: bool) {
        // > The muted setter steps are to set the muted state of this to the given value.
        // https://html.spec.whatwg.org/multipage/#set-the-muted-state
        let idl_value_changed = self.Muted() != value;

        // Step 1. If element's muted state equals value, then return.
        if self.muted_state.get() == Some(value) {
            return;
        }

        // Step 2. Set element's muted state to value.
        self.muted_state.set(Some(value));

        if let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().set_mute(value)
        {
            warn!("Could not set mute state: {error:?}");
        }

        // Step 3. If element is not allowed to play,
        // then run the internal pause steps for element.
        if !self.is_allowed_to_play() {
            self.internal_pause_steps();
        }

        // It's implicit in the spec, but since this is an IDL setter, this
        // should only run when the value actually changed. We still need
        // to update the internal muted state, but we only should fire the
        // volumechange event when there was actually a difference in the
        // computed value of the IDL attribute.
        if idl_value_changed {
            // Step 4. Queue a media element task given element to
            // fire an event named volumechange at element.
            self.queue_media_element_task_to_fire_event(atom!("volumechange"));
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-srcobject>
    fn GetSrcObject(&self) -> Option<MediaStreamOrMediaSourceHandleOrBlob> {
        (*self.src_object.borrow())
            .as_ref()
            .map(|src_object| match src_object {
                SrcObject::Blob(blob) => MediaStreamOrMediaSourceHandleOrBlob::Blob(DomRoot::from_ref(blob)),
                SrcObject::MediaStream(stream) => {
                    MediaStreamOrMediaSourceHandleOrBlob::MediaStream(DomRoot::from_ref(stream))
                },
                SrcObject::MediaSourceHandle(handle) => {
                    MediaStreamOrMediaSourceHandleOrBlob::MediaSourceHandle(DomRoot::from_ref(
                        handle,
                    ))
                },
            })
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-srcobject>
    fn SetSrcObject(&self, cx: &mut JSContext, value: Option<MediaStreamOrMediaSourceHandleOrBlob>) {
        *self.src_object.borrow_mut() = value.map(|value| value.into());
        self.media_element_load_algorithm(cx);
    }

    // https://html.spec.whatwg.org/multipage/#attr-media-preload
    // > The attribute's missing value default and invalid value default are both implementation-defined,
    // though the Metadata state is suggested as a compromise between reducing server load and providing
    // an optimal user experience.
    make_enumerated_getter!(
        Preload,
        "preload",
        "none" | "metadata" | "auto",
        missing => "metadata",
        invalid => "metadata"
    );

    // https://html.spec.whatwg.org/multipage/#attr-media-preload
    make_setter!(SetPreload, "preload");

    /// <https://html.spec.whatwg.org/multipage/#dom-media-currentsrc>
    fn CurrentSrc(&self) -> USVString {
        USVString(self.current_src.lock().unwrap().clone())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-load>
    fn Load(&self, cx: &mut JSContext) {
        self.media_element_load_algorithm(cx);
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-navigator-canplaytype>
    fn CanPlayType(&self, type_: DOMString) -> CanPlayTypeResult {
        match can_play_type_static(&type_.str()) {
            SupportsMediaType::No => CanPlayTypeResult::_empty,
            SupportsMediaType::Maybe => CanPlayTypeResult::Maybe,
            SupportsMediaType::Probably => CanPlayTypeResult::Probably,
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-error>
    fn GetError(&self) -> Option<DomRoot<MediaError>> {
        self.error.get()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-play>
    fn Play(&self, cx: &mut CurrentRealm) -> RootedPromise {
        let promise = Promise::new_in_realm(cx);

        // TODO Step 1. If the media element is not allowed to play, then return a promise rejected
        // with a "NotAllowedError" DOMException.

        // Step 2. If the media element's error attribute is not null and its code is
        // MEDIA_ERR_SRC_NOT_SUPPORTED, then return a promise rejected with a "NotSupportedError"
        // DOMException.
        if self
            .error
            .get()
            .is_some_and(|e| e.Code() == MEDIA_ERR_SRC_NOT_SUPPORTED)
        {
            promise.reject_error(
                cx,
                Error::NotSupported(Some("Media element source not supported".into())),
            );
            return promise;
        }

        // Step 3. Let promise be a new promise and append promise to the list of pending play
        // promises.
        self.push_pending_play_promise(&promise);

        // Step 4. Run the internal play steps for the media element.
        self.internal_play_steps(cx);

        // Step 5. Return promise.
        promise
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-pause>
    fn Pause(&self, cx: &mut JSContext) {
        // Step 1. If the media element's networkState attribute has the value NETWORK_EMPTY, invoke
        // the media element's resource selection algorithm.
        if self.network_state.get() == NetworkState::Empty {
            self.invoke_resource_selection_algorithm(cx);
        }

        // Step 2. Run the internal pause steps for the media element.
        self.internal_pause_steps();
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-paused>
    fn Paused(&self) -> bool {
        self.paused.get()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-defaultplaybackrate>
    fn GetDefaultPlaybackRate(&self) -> Fallible<Finite<f64>> {
        Ok(Finite::wrap(self.default_playback_rate.get()))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-defaultplaybackrate>
    fn SetDefaultPlaybackRate(&self, _cx: &mut JSContext, value: Finite<f64>) -> ErrorResult {
        // If the given value is not supported by the user agent, then throw a "NotSupportedError"
        // DOMException.
        let min_allowed = -64.0;
        let max_allowed = 64.0;
        if *value < min_allowed || *value > max_allowed {
            return Err(Error::NotSupported(Some(
                "Playback rate value must be between -64.0 and 64.0".into(),
            )));
        }

        if self.default_playback_rate.get() == *value {
            return Ok(());
        }

        self.default_playback_rate.set(*value);

        // The user agent must queue a media element task given the media element to fire an event
        // named ratechange at the media element.
        self.queue_media_element_task_to_fire_event(atom!("ratechange"));

        Ok(())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-playbackrate>
    fn GetPlaybackRate(&self) -> Fallible<Finite<f64>> {
        Ok(Finite::wrap(self.playback_rate.get()))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-playbackrate>
    fn SetPlaybackRate(&self, _cx: &mut JSContext, value: Finite<f64>) -> ErrorResult {
        // The attribute is mutable: on setting, the user agent must follow these steps:

        // Step 1. If the given value is not supported by the user agent, then throw a
        // "NotSupportedError" DOMException.
        let min_allowed = -64.0;
        let max_allowed = 64.0;
        if *value < min_allowed || *value > max_allowed {
            return Err(Error::NotSupported(Some(
                "Playback rate value must be between -64.0 and 64.0".into(),
            )));
        }

        if self.playback_rate.get() == *value {
            return Ok(());
        }

        // Step 2. Set playbackRate to the new value, and if the element is potentially playing,
        // change the playback speed.
        self.playback_rate.set(*value);

        if self.is_potentially_playing() &&
            let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().set_playback_rate(*value)
        {
            warn!("Could not set the playback rate: {error:?}");
        }

        // The user agent must queue a media element task given the media element to fire an event
        // named ratechange at the media element.
        self.queue_media_element_task_to_fire_event(atom!("ratechange"));

        Ok(())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-duration>
    fn Duration(&self) -> f64 {
        if let Some(ref ms) = *self.media_source.borrow() {
            // MSE: the duration is whatever the page set on the MediaSource.
            return ms.duration_value();
        }
        if let Some(ref core) = *self.mse_core.borrow() {
            // Worker-MSE: duration mirrored cross-thread into the shared core.
            let d = core.duration();
            if !d.is_nan() {
                return d;
            }
        }
        self.duration.get()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-currenttime>
    fn CurrentTime(&self) -> Finite<f64> {
        Finite::wrap(if self.default_playback_start_position.get() != 0. {
            self.default_playback_start_position.get()
        } else if self.seeking.get() && !self.is_mse_backed() {
            // Note that the other browsers do the similar (by checking `seeking` value or clamp the
            // `official` position to the earliest possible position, the duration, and the seekable
            // ranges.
            // <https://github.com/whatwg/html/issues/11773>
            self.current_seek_position.get()
        } else {
            // MSE exception (sec-win21c): the frozen-seek-position readback
            // exists for seekable-file semantics where the engine position
            // is indeterminate mid-seek. Servo MSE never performs pipeline
            // seeks — position truth is presented frames, continuous across
            // every seek variant — so the official position is always the
            // honest value, and reading back the frozen seek target is pure
            // corruption: player.js dances latch the seeking flag (each new
            // seek cancels the previous completion task), currentTime then
            // froze at the exact last target forever (measured live: vt
            // pinned at 17.1 == the boot target while the pipeline presented
            // thousands of frames 100 seconds ahead), stall detection fired,
            // and the pause spiral wedged the stream.
            self.official_playback_position.get()
        })
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-currenttime>
    fn SetCurrentTime(&self, _cx: &mut JSContext, time: Finite<f64>) {
        if self.ready_state.get() == ReadyState::HaveNothing {
            self.default_playback_start_position.set(*time);
        } else {
            self.official_playback_position.set(*time);
            self.seek(*time, /* approximate_for_speed */ false);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-seeking>
    fn Seeking(&self) -> bool {
        self.seeking.get()
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-ended>
    fn Ended(&self) -> bool {
        self.ended_playback(LoopCondition::Included) &&
            self.direction_of_playback() == PlaybackDirection::Forwards
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-fastseek>
    fn FastSeek(&self, time: Finite<f64>) {
        self.seek(*time, /* approximate_for_speed */ true);
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-played>
    fn Played(&self, cx: &mut JSContext) -> DomRoot<TimeRanges> {
        TimeRanges::new(cx, &self.global(), self.played.borrow().clone())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-seekable>
    fn Seekable(&self, cx: &mut JSContext) -> DomRoot<TimeRanges> {
        TimeRanges::new(cx, &self.global(), self.seekable())
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-buffered>
    fn Buffered(&self, cx: &mut JSContext) -> DomRoot<TimeRanges> {
        // MSE: buffered is the union of the active source buffers' ranges.
        if let Some(ref ms) = *self.media_source.borrow() {
            return TimeRanges::new(cx, &self.global(), ms.buffered_value());
        }
        if let Some(ref core) = *self.mse_core.borrow() {
            // Worker-MSE: ranges mirrored cross-thread into the shared core.
            let mut mirrored = TimeRangesContainer::default();
            for (start, end) in core.buffered_ranges() {
                let _ = mirrored.add(start, end);
            }
            return TimeRanges::new(cx, &self.global(), mirrored);
        }
        let mut buffered = TimeRangesContainer::default();
        if let Some(ref player) = *self.player.borrow() {
            let ranges = player.lock().unwrap().buffered();
            for range in ranges {
                let _ = buffered.add(range.start, range.end);
            }
        }
        TimeRanges::new(cx, &self.global(), buffered)
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-audiotracks>
    fn AudioTracks(&self, cx: &mut JSContext) -> DomRoot<AudioTrackList> {
        let window = self.owner_window();
        self.audio_tracks_list
            .or_init(|| AudioTrackList::new(cx, &window, &[], Some(self)))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-videotracks>
    fn VideoTracks(&self, cx: &mut JSContext) -> DomRoot<VideoTrackList> {
        let window = self.owner_window();
        self.video_tracks_list
            .or_init(|| VideoTrackList::new(cx, &window, &[], Some(self)))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-texttracks>
    fn TextTracks(&self, cx: &mut JSContext) -> DomRoot<TextTrackList> {
        // > The textTracks attribute of media elements must return a
        // > TextTrackList object representing the TextTrack objects of
        // > the text tracks in the media element's list of text tracks,
        // > in the same order as in the list of text tracks.
        let window = self.owner_window();
        self.text_tracks_list
            .or_init(|| TextTrackList::new(cx, self, &window, &[]))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-addtexttrack>
    fn AddTextTrack(
        &self,
        cx: &mut JSContext,
        kind: TextTrackKind,
        label: DOMString,
        language: DOMString,
    ) -> DomRoot<TextTrack> {
        let window = self.owner_window();
        // Step 1. Create a new TextTrack object.
        // Step 2. Create a new text track corresponding to the new object,
        // and set its text track kind to kind, its text track label to label,
        // its text track language to language, its text track readiness state
        // to the text track loaded state, its text track mode to the text
        // track hidden mode, and its text track list of cues to an empty list.
        let track = TextTrack::new(
            cx,
            &window,
            DOMString::new(),
            kind,
            label,
            language,
            TextTrackMode::Hidden,
            None,
        );
        // Step 3. Add the new text track to the media element's list of text tracks.
        // Step 4. Queue a media element task given the media element to fire an event
        // named addtrack at the media element's textTracks attribute's TextTrackList object,
        // using TrackEvent, with the track attribute initialized to
        // the new text track's TextTrack object.
        self.TextTracks(cx).add(cx, &track);
        // Step 5. Return the new TextTrack object.
        DomRoot::from_ref(&track)
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-volume>
    fn GetVolume(&self) -> Fallible<Finite<f64>> {
        Ok(Finite::wrap(self.volume.get()))
    }

    /// <https://html.spec.whatwg.org/multipage/#dom-media-volume>
    fn SetVolume(&self, _cx: &mut JSContext, value: Finite<f64>) -> ErrorResult {
        // If the new value is outside the range 0.0 to 1.0 inclusive, then, on setting, an
        // "IndexSizeError" DOMException must be thrown instead.
        let minimum_volume = 0.0;
        let maximum_volume = 1.0;
        if *value < minimum_volume || *value > maximum_volume {
            return Err(Error::IndexSize(Some(
                "Volume value must be between 0.0 and 1.0".into(),
            )));
        }

        if self.volume.get() == *value {
            return Ok(());
        }

        self.volume.set(*value);

        if let Some(ref player) = *self.player.borrow() &&
            let Err(error) = player.lock().unwrap().set_volume(*value)
        {
            warn!("Could not set the volume: {error:?}");
        }

        // The user agent must queue a media element task given the media element to fire an event
        // named volumechange at the media element.
        self.queue_media_element_task_to_fire_event(atom!("volumechange"));

        // Then, if the media element is not allowed to play, the user agent must run the internal
        // pause steps for the media element.
        if !self.is_allowed_to_play() {
            self.internal_pause_steps();
        }

        Ok(())
    }
}

impl VirtualMethods for HTMLMediaElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<HTMLElement>() as &dyn VirtualMethods)
    }

    fn attribute_mutated(
        &self,
        cx: &mut JSContext,
        attr: AttrRef<'_>,
        mutation: AttributeMutation,
    ) {
        self.super_type()
            .unwrap()
            .attribute_mutated(cx, attr, mutation);

        match *attr.local_name() {
            local_name!("src") => {
                // <https://html.spec.whatwg.org/multipage/#location-of-the-media-resource>
                // If a src attribute of a media element is set or changed, the user agent must invoke
                // the media element's media element load algorithm (Removing the src attribute does
                // not do this, even if there are source elements present).
                if !mutation.is_removal() {
                    self.media_element_load_algorithm(cx);
                }
            },
            local_name!("autoplay") | local_name!("loop") => {
                self.update_keep_alive();
            },
            local_name!("controls") => {
                if mutation.new_value(attr).is_some() {
                    self.render_controls(cx);
                } else {
                    self.remove_controls(cx);
                }
            },
            _ => (),
        };
    }

    fn bind_to_tree(&self, cx: &mut JSContext, context: &BindContext) {
        self.super_type().unwrap().bind_to_tree(cx, context);

        // A resource fetch deferred while the element was detached starts
        // for real once the element enters a document.
        if context.tree_connected && self.resource_deferred.get() {
            self.resource_deferred.set(false);
            self.invoke_resource_selection_algorithm(cx);
        }
    }

    /// <https://html.spec.whatwg.org/multipage/#playing-the-media-resource:remove-an-element-from-a-document>
    fn unbind_from_tree(&self, cx: &mut JSContext, context: &UnbindContext) {
        self.super_type().unwrap().unbind_from_tree(cx, context);

        self.remove_controls(cx);

        // Step 1. Await a stable state, allowing the task that removed the media element from the Document to continue.
        // The synchronous section consists of all the remaining steps of this algorithm.
        // (Steps in the synchronous section are marked with ⌛.)
        if context.tree_connected {
            let task = MediaElementMicrotask::PauseIfNotInDocument {
                elem: Dom::from_ref(self),
            };
            ScriptThread::await_stable_state(cx, Box::new(task));
        }
    }

    fn adopting_steps(&self, cx: &mut JSContext, old_doc: &Document) {
        self.super_type().unwrap().adopting_steps(cx, old_doc);

        old_doc.unregister_active_media_element(self);
        self.update_keep_alive();

        // Note that media control id should be adopting between documents so "privileged"
        // document.servoGetMediaControls(id) API is keeping access to the whitelist of media
        // controls identifiers.
        if let Some(id) = &*self.media_controls_id.borrow() {
            let Some(shadow_root) = self.upcast::<Element>().shadow_root() else {
                error!("Missing media controls shadow root");
                return;
            };

            old_doc.unregister_media_controls(id);
            self.owner_document()
                .register_media_controls(id, &shadow_root);
        }
    }
}

#[derive(JSTraceable, MallocSizeOf)]
pub(crate) enum MediaElementMicrotask {
    ResourceSelection {
        elem: Dom<HTMLMediaElement>,
        generation_id: u32,
        #[no_trace]
        base_url: ServoUrl,
    },
    PauseIfNotInDocument {
        elem: Dom<HTMLMediaElement>,
    },
    Seeked {
        elem: Dom<HTMLMediaElement>,
        generation_id: u32,
    },
    SelectNextSourceChild {
        elem: Dom<HTMLMediaElement>,
        generation_id: u32,
    },
    SelectNextSourceChildAfterWait {
        elem: Dom<HTMLMediaElement>,
        generation_id: u32,
    },
}

impl MicrotaskRunnable for MediaElementMicrotask {
    fn handler(&self, cx: &mut JSContext) {
        let mut realm = match self {
            &MediaElementMicrotask::ResourceSelection { ref elem, .. } |
            &MediaElementMicrotask::PauseIfNotInDocument { ref elem } |
            &MediaElementMicrotask::Seeked { ref elem, .. } |
            &MediaElementMicrotask::SelectNextSourceChild { ref elem, .. } |
            &MediaElementMicrotask::SelectNextSourceChildAfterWait { ref elem, .. } => {
                enter_auto_realm(cx, &**elem)
            },
        };
        let cx = &mut realm;
        match self {
            &MediaElementMicrotask::ResourceSelection {
                ref elem,
                generation_id,
                ref base_url,
            } => {
                if generation_id == elem.generation_id.get() {
                    elem.resource_selection_algorithm_sync(cx, base_url.clone());
                }
            },
            // https://html.spec.whatwg.org/multipage/#playing-the-media-resource:remove-an-element-from-a-document
            MediaElementMicrotask::PauseIfNotInDocument { elem } => {
                // Step 2. ⌛ If the media element is in a document, return.
                if elem.upcast::<Node>().is_connected() {
                    return;
                }
                // Step 3. ⌛ Run the internal pause steps for the media element.
                elem.internal_pause_steps();
                // After the spec-mandated pause the element can never produce
                // output again unless script re-attaches and re-plays it, at
                // which point the player is rebuilt through the resource
                // selection algorithm (the same machinery the offscreen
                // eviction path already uses). Tearing the player down here
                // releases the decoder pipeline deterministically instead of
                // depending on the JS collector finalizing the element — GC
                // may not run for arbitrarily long on an idle page, and every
                // paused-detached player otherwise retains its full pipeline
                // (measured: ~35MB per churned 320x180 video element).
                let no_gc = cx.no_gc();
                elem.reset_media_player(no_gc);
            },
            &MediaElementMicrotask::Seeked {
                ref elem,
                generation_id,
            } => {
                if generation_id == elem.generation_id.get() {
                    elem.seek_end(cx);
                }
            },
            &MediaElementMicrotask::SelectNextSourceChild {
                ref elem,
                generation_id,
            } => {
                if generation_id == elem.generation_id.get() {
                    elem.select_next_source_child(cx);
                }
            },
            &MediaElementMicrotask::SelectNextSourceChildAfterWait {
                ref elem,
                generation_id,
            } => {
                if generation_id == elem.generation_id.get() {
                    elem.select_next_source_child_after_wait(cx);
                }
            },
        }
    }
}

enum Resource {
    Object,
    Url(ServoUrl),
}

#[derive(Debug, MallocSizeOf, PartialEq)]
enum DataBuffer {
    Payload(Vec<u8>),
    EndOfStream,
}

#[derive(MallocSizeOf)]
struct BufferedDataSource {
    /// During initial setup and seeking (including clearing the buffer queue
    /// and resetting the end-of-stream state), the data source should be locked and
    /// any request for processing should be ignored until the media player informs us
    /// via the NeedData event that it is ready to accept incoming data.
    locked: Cell<bool>,
    /// Temporary storage for incoming data.
    buffers: VecDeque<DataBuffer>,
}

impl BufferedDataSource {
    fn new() -> BufferedDataSource {
        BufferedDataSource {
            locked: Cell::new(true),
            buffers: VecDeque::default(),
        }
    }

    fn set_locked(&self, locked: bool) {
        self.locked.set(locked)
    }

    fn add_buffer_to_queue(&mut self, buffer: DataBuffer) {
        debug_assert_ne!(
            self.buffers.back(),
            Some(&DataBuffer::EndOfStream),
            "The media backend not expects any further data after end of stream"
        );

        self.buffers.push_back(buffer);
    }

    fn process_into_player_from_queue(
        &mut self,
        player: &Arc<Mutex<dyn Player>>,
        bytes_fed: &Cell<u64>,
    ) -> Result<(), PlayerError> {
        // Early out if any request for processing should be ignored.
        if self.locked.get() {
            return Ok(());
        }

        // A buffer is only removed from the deque after a successful push:
        // when the player rejects one (queue full — EnoughData), it stays at
        // the front so no bytes are lost. Dropping it would leave a
        // permanent hole in the byte stream fed to the demuxer, which then
        // re-seeks to recover the missing range — over network latency this
        // never converges and livelocks playback in a cancel-refetch storm.
        loop {
            {
                let player = player.lock().unwrap();
                match self.buffers.front() {
                    Some(DataBuffer::Payload(payload)) => {
                        if let Err(error) = player.push_data(payload.clone()) {
                            return Err(error);
                        }
                        bytes_fed.set(bytes_fed.get() + payload.len() as u64);
                    },
                    Some(DataBuffer::EndOfStream) => {
                        if let Err(error) = player.end_of_stream() {
                            return Err(error);
                        }
                    },
                    None => break,
                }
            }
            self.buffers.pop_front();
        }

        Ok(())
    }

    fn reset(&mut self) {
        self.locked.set(true);
        self.buffers.clear();
    }
}

/// Indicates the reason why a fetch request was cancelled.
#[derive(Debug, MallocSizeOf, PartialEq)]
enum CancelReason {
    /// We were asked to stop pushing data to the player.
    Backoff,
    /// An error ocurred while fetching the media data.
    Error,
    /// The fetching process is aborted by the user.
    Abort,
}

#[derive(MallocSizeOf)]
pub(crate) struct HTMLMediaElementFetchContext {
    /// The fetch request id.
    request_id: RequestId,
    /// Some if the request has been cancelled.
    cancel_reason: Option<CancelReason>,
    /// Indicates whether the fetched stream is seekable.
    is_seekable: bool,
    /// Indicates whether the fetched stream is origin clean.
    origin_clean: bool,
    /// The buffered data source which to be processed by media backend.
    data_source: RefCell<BufferedDataSource>,
    /// Fetch controller. Allows cancelling the current fetch request by
    /// manually calling its .cancel() method or automatically on Drop.
    fetch_controller: FetchController,
}

impl HTMLMediaElementFetchContext {
    fn new(
        request_id: RequestId,
        core_resource_thread: CoreResourceThread,
    ) -> HTMLMediaElementFetchContext {
        HTMLMediaElementFetchContext {
            request_id,
            cancel_reason: None,
            is_seekable: false,
            origin_clean: true,
            data_source: RefCell::new(BufferedDataSource::new()),
            fetch_controller: FetchController::new(request_id, false, core_resource_thread),
        }
    }

    fn request_id(&self) -> RequestId {
        self.request_id
    }

    fn is_seekable(&self) -> bool {
        self.is_seekable
    }

    fn set_seekable(&mut self, seekable: bool) {
        self.is_seekable = seekable;
    }

    fn origin_is_clean(&self) -> bool {
        self.origin_clean
    }

    fn set_origin_clean(&mut self, origin_clean: bool) {
        self.origin_clean = origin_clean;
    }

    fn data_source(&self) -> &RefCell<BufferedDataSource> {
        &self.data_source
    }

    fn cancel(&mut self, reason: CancelReason) {
        if self.cancel_reason.is_some() {
            return;
        }
        self.cancel_reason = Some(reason);
        self.data_source.borrow_mut().reset();
        self.fetch_controller.abort();
    }

    fn cancel_reason(&self) -> &Option<CancelReason> {
        &self.cancel_reason
    }
}

struct HTMLMediaElementFetchListener {
    /// The element that initiated the request.
    element: Trusted<HTMLMediaElement>,
    /// The generation of the media element when this fetch started.
    generation_id: u32,
    /// The fetch request id.
    request_id: RequestId,
    /// Time of last progress notification.
    next_progress_event: Instant,
    /// Url for the resource.
    url: ServoUrl,
    /// Expected content length of the media asset being fetched or played.
    expected_content_length: Option<u64>,
    /// Actual content length of the media asset was fetched.
    fetched_content_length: u64,
    /// Discarded content length from the network for the ongoing
    /// request if range requests are not supported. Seek requests set it
    /// to the required position (in bytes).
    content_length_to_discard: u64,
}

impl FetchResponseListener for HTMLMediaElementFetchListener {
    fn process_request_body(&mut self, _: &GlobalScope, _: RequestId) {}

    fn process_response(
        &mut self,
        cx: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        metadata: Result<FetchMetadata, NetworkError>,
    ) {
        let element = self.element.root();

        let (metadata, cors_status) = match metadata {
            Ok(fetch_metadata) => {
                let cors_status = fetch_metadata.cors_status();
                (Some(fetch_metadata.into()), cors_status)
            },
            Err(_) => (None, CorsStatus::Safe),
        };

        // Same stale-fetch guard as in process_response_chunk: a late response
        // from the cancelled fetch must not mutate the new fetch context's
        // state (is_seekable in particular) nor drive error paths for a
        // resource that is being refetched.
        if let Some(ref current_fetch_context) = *element.current_fetch_context.borrow() &&
            current_fetch_context.request_id != self.request_id
        {
            return;
        }

        let (status_is_success, is_seekable) =
            metadata
                .as_ref()
                .map_or((false, false), |metadata: &Metadata| {
                    let status = &metadata.status;
                    let accepts_bytes = metadata
                        .headers
                        .as_ref()
                        .and_then(|headers| headers.typed_get::<AcceptRanges>())
                        .is_some_and(|accept_ranges| accept_ranges.is_bytes());
                    (
                        status.is_success(),
                        *status == StatusCode::PARTIAL_CONTENT || accepts_bytes,
                    )
                });

        // <https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list>
        if !status_is_success {
            if element.ready_state.get() == ReadyState::HaveNothing {
                // => "If the media data cannot be fetched at all, due to network errors..."
                element.media_data_processing_failure_steps(cx);
            } else {
                // => "If the connection is interrupted after some media data has been received..."
                element.media_data_processing_fatal_steps(cx, MEDIA_ERR_NETWORK);
            }
            return;
        }

        if let Some(ref mut current_fetch_context) = *element.current_fetch_context.borrow_mut() {
            current_fetch_context.set_seekable(is_seekable);
            current_fetch_context.set_origin_clean(cors_status == CorsStatus::Safe);
        }

        if let Some(metadata) = metadata.as_ref() &&
            let Some(headers) = metadata.headers.as_ref()
        {
            // For range requests we get the size of the media asset from the Content-Range
            // header. Otherwise, we get it from the Content-Length header.
            let content_length = if let Some(content_range) = headers.typed_get::<ContentRange>() {
                content_range.bytes_len()
            } else {
                headers
                    .typed_get::<ContentLength>()
                    .map(|content_length| content_length.0)
            };

            // We only set the expected input size if it changes.
            if content_length != self.expected_content_length &&
                let Some(content_length) = content_length
            {
                self.expected_content_length = Some(content_length);
            }
        }

        // Explicit media player initialization with live/seekable source.
        if let Err(e) = element
            .player
            .borrow()
            .as_ref()
            .unwrap()
            .lock()
            .unwrap()
            .set_seekable(is_seekable)
        {
            warn!("Could not set player seekable {:?}", e);
        }

        if let Some(expected_content_length) = self.expected_content_length &&
            let Err(e) = element
                .player
                .borrow()
                .as_ref()
                .unwrap()
                .lock()
                .unwrap()
                .set_input_size(expected_content_length)
        {
            warn!("Could not set player input size {:?}", e);
        }
    }

    fn process_response_chunk(
        &mut self,
        _: &mut JSContext,
        _: &GlobalScope,
        _: RequestId,
        chunk: Bytes,
    ) {
        let element = self.element.root();

        // Drop chunks from a stale fetch: cancellation is best-effort and
        // in-flight chunks of the cancelled fetch still arrive here after a
        // new fetch context has been installed (seek refetch). Without this
        // guard they would be pushed into the player labeled at the new
        // seek offset — byte-position mislabeling that corrupts the demuxer
        // and, over real network latency, livelocks playback in a
        // cancel-refetch storm.
        if let Some(ref current_fetch_context) = *element.current_fetch_context.borrow() &&
            current_fetch_context.request_id != self.request_id
        {
            return;
        }

        self.fetched_content_length += chunk.len() as u64;

        // If an error was received previously, we skip processing the payload.
        if let Some(ref mut current_fetch_context) = *element.current_fetch_context.borrow_mut() {
            if let Some(CancelReason::Backoff) = current_fetch_context.cancel_reason() {
                return;
            }

            // Discard chunk of the response body if fetch context doesn't support range requests.
            let payload =
                if !current_fetch_context.is_seekable() && self.content_length_to_discard != 0 {
                    if chunk.len() as u64 > self.content_length_to_discard {
                        let shrink_chunk = chunk.slice(self.content_length_to_discard as usize..);
                        self.content_length_to_discard = 0;
                        shrink_chunk
                    } else {
                        // Completely discard this response chunk.
                        self.content_length_to_discard -= chunk.len() as u64;
                        return;
                    }
                } else {
                    chunk
                };

            if let Err(e) = {
                let mut data_source = current_fetch_context.data_source().borrow_mut();
                data_source.add_buffer_to_queue(DataBuffer::Payload(payload.to_vec()));
                data_source
                    .process_into_player_from_queue(element.player.borrow().as_ref().unwrap(), &element.bytes_fed)
            } {
                // If we are pushing too much data and we know that we can
                // restart the download later from where we left, we cancel
                // the current request. Otherwise, we continue the request
                // assuming that we may drop some frames.
                if e == PlayerError::EnoughData {
                    current_fetch_context.cancel(CancelReason::Backoff);
                }
                return;
            }
        }

        // <https://html.spec.whatwg.org/multipage/#concept-media-load-resource>
        // While the load is not suspended (see below), every 350ms (±200ms) or for every byte
        // received, whichever is least frequent, queue a media element task given the media element
        // to fire an event named progress at the element.
        if Instant::now() > self.next_progress_event {
            element.queue_media_element_task_to_fire_event(atom!("progress"));
            self.next_progress_event = Instant::now() + Duration::from_millis(350);
        }
    }

    fn process_response_eof(
        self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _: RequestId,
        status: Result<(), NetworkError>,
        timing: ResourceFetchTiming,
    ) {
        let element = self.element.root();

        // Same stale-fetch guard as in process_response_chunk: a late EOF
        // from the cancelled fetch must not end-of-stream the new fetch's
        // data source.
        if let Some(ref current_fetch_context) = *element.current_fetch_context.borrow() &&
            current_fetch_context.request_id != self.request_id
        {
            return;
        }

        // A cancelled fetch is not end-of-stream: backoff cancellations are
        // flow control — the byte feed resumes later — and abort/error
        // cancellations are superseded or fatal elsewhere. Treating the
        // abort as a clean completion here latches EndOfStream into the
        // player mid-stream: the demuxer believes the media ends where the
        // feed was paused, never asks for more data, and playback wedges
        // exactly where the pre-cancel bytes run out.
        let fetch_cancelled = element
            .current_fetch_context
            .borrow()
            .as_ref()
            .is_some_and(|current_fetch_context| current_fetch_context.cancel_reason().is_some());
        // <https://html.spec.whatwg.org/multipage/#media-data-processing-steps-list>
        if fetch_cancelled {
            // A cancelled fetch is neither end-of-stream nor a failure:
            // backoff cancellation is flow control (the byte feed resumes
            // later), and abort/error cancellations are superseded or
            // handled elsewhere. Running the completion branch here would
            // latch EndOfStream into the player mid-stream — the demuxer
            // believes the media ends where the feed paused, never asks
            // for more data, and playback wedges exactly where the
            // pre-cancel bytes run out — and the fall-through branches
            // would report a spurious failure.
        } else if status.is_ok() && self.fetched_content_length != 0 {
            // => "Once the entire media resource has been fetched..."

            // There are no more chunks of the response body forthcoming, so we can
            // go ahead and notify the media backend not to expect any further data.
            if let Some(ref mut current_fetch_context) = *element.current_fetch_context.borrow_mut()
            {
                // On initial state change READY -> PAUSED the media player perform
                // seek to initial position by event with seek segment (TIME format)
                // while media stack operates in BYTES format and configuring segment
                // start and stop positions without the total size of the stream is not
                // possible. As fallback the media player perform seek with BYTES format
                // and initiate seek request via "seek-data" callback with required offset.
                if self.expected_content_length.is_none() &&
                    let Err(e) = element
                        .player
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .lock()
                        .unwrap()
                        .set_input_size(self.fetched_content_length)
                {
                    warn!("Could not set player input size {:?}", e);
                }

                let mut data_source = current_fetch_context.data_source().borrow_mut();

                data_source.add_buffer_to_queue(DataBuffer::EndOfStream);
                let _ = data_source
                    .process_into_player_from_queue(element.player.borrow().as_ref().unwrap(), &element.bytes_fed);
            }

            // Step 1. Fire an event named progress at the media element.
            element
                .upcast::<EventTarget>()
                .fire_event(cx, atom!("progress"));

            // Step 2. Set the networkState to NETWORK_IDLE and fire an event named suspend at the
            // media element.
            element.network_state.set(NetworkState::Idle);

            element
                .upcast::<EventTarget>()
                .fire_event(cx, atom!("suspend"));
        } else if status.is_err() && element.ready_state.get() != ReadyState::HaveNothing {
            // => "If the connection is interrupted after some media data has been received..."
            element.media_data_processing_fatal_steps(cx, MEDIA_ERR_NETWORK);
        } else {
            // => "If the media data can be fetched but is found by inspection to be in an
            // unsupported format, or can otherwise not be rendered at all"
            element.media_data_processing_failure_steps(cx);
        }

        network_listener::submit_timing(cx, global, &self, &status, &timing);
    }

    fn process_csp_violations(
        &mut self,
        cx: &mut JSContext,
        global: &GlobalScope,
        _request_id: RequestId,
        violations: Vec<Violation>,
    ) {
        global.report_csp_violations(cx, violations, None, None);
    }

    fn should_invoke(&self) -> bool {
        let element = self.element.root();

        if element.generation_id.get() != self.generation_id || element.player.borrow().is_none() {
            return false;
        }

        let Some(ref current_fetch_context) = *element.current_fetch_context.borrow() else {
            return false;
        };

        // Whether the new fetch request was triggered.
        if current_fetch_context.request_id() != self.request_id {
            return false;
        }

        // Whether the current fetch request was cancelled due to a network or decoding error, or
        // was aborted by the user.
        if let Some(cancel_reason) = current_fetch_context.cancel_reason() &&
            matches!(*cancel_reason, CancelReason::Error | CancelReason::Abort)
        {
            return false;
        }

        true
    }
}

impl ResourceTimingListener for HTMLMediaElementFetchListener {
    fn resource_timing_information(&self) -> (InitiatorType, ServoUrl) {
        let initiator_type =
            InitiatorType::LocalName(self.element.root().upcast::<Element>().local_name().clone());
        (initiator_type, self.url.clone())
    }
}

impl HTMLMediaElementFetchListener {
    fn new(element: &HTMLMediaElement, request_id: RequestId, url: ServoUrl, offset: u64) -> Self {
        Self {
            element: Trusted::new(element),
            generation_id: element.generation_id.get(),
            request_id,
            next_progress_event: Instant::now() + Duration::from_millis(350),
            url,
            expected_content_length: None,
            fetched_content_length: 0,
            content_length_to_discard: offset,
        }
    }
}

/// A weak reference to an [`HTMLMediaElement`], remembering the concrete type of
/// the referenced element.
///
/// A `WeakRef<HTMLMediaElement>` would only remember the parent type, which is not
/// the type an audio or video element is allocated as.
#[derive(JSTraceable, MallocSizeOf)]
pub(crate) enum MediaElementWeakRef {
    Audio(WeakRef<HTMLAudioElement>),
    Video(WeakRef<HTMLVideoElement>),
}

impl MediaElementWeakRef {
    /// Create a weak reference to the given media element.
    pub(crate) fn new(element: &HTMLMediaElement) -> Self {
        if let Some(audio) = element.downcast::<HTMLAudioElement>() {
            return Self::Audio(WeakRef::new(audio));
        }

        match element.downcast::<HTMLVideoElement>() {
            Some(video) => Self::Video(WeakRef::new(video)),
            None => unreachable!(
                "Only HTMLAudioElement and HTMLVideoElement derive from HTMLMediaElement."
            ),
        }
    }

    /// Root the referenced element, if it has not been collected yet.
    pub(crate) fn root(&self) -> Option<DomRoot<HTMLMediaElement>> {
        match self {
            Self::Audio(audio) => audio.root().map(DomRoot::upcast),
            Self::Video(video) => video.root().map(DomRoot::upcast),
        }
    }
}

// Frame-task flood measurement counters — process-global atomics because
// the player callbacks run on media backend threads. Dumped every 10s of
// playback from playback_video_frame_updated when SERVO_SCRIPTPROF is set.
static FRAME_TASKS_QUEUED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FRAME_TASKS_EXECUTED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FRAME_DIRTIES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static FRAME_TASKS_COALESCED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

fn frame_prof_maybe_dump() {
    if std::env::var("SERVO_SCRIPTPROF").is_err() {
        return;
    }
    static LAST_DUMP: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let now = std::time::Instant::now();
    let mut last = LAST_DUMP.lock().unwrap();
    let start = last.unwrap_or(now);
    if last.is_none() {
        *last = Some(now);
        return;
    }
    if (now - start).as_secs() >= 10 {
        use std::sync::atomic::Ordering::Relaxed;
        let q = FRAME_TASKS_QUEUED.swap(0, Relaxed);
        let x = FRAME_TASKS_EXECUTED.swap(0, Relaxed);
        let d = FRAME_DIRTIES.swap(0, Relaxed);
        let c = FRAME_TASKS_COALESCED.swap(0, Relaxed);
        eprintln!(
            "[frameprof] 10s: frame-tasks queued={} executed={} coalesced-skips={} dirty-invalidations={}",
            q, x, c, d
        );
        *last = Some(now);
    }
}

/// The [`HTMLMediaElementEventHandler`] is a structure responsible for handling media events for
/// the [`HTMLMediaElement`] and exists to decouple ownership of the [`HTMLMediaElement`] from IPC
/// router callback.
#[derive(JSTraceable, MallocSizeOf)]
struct HTMLMediaElementEventHandler {
    element: MediaElementWeakRef,
}

#[expect(unsafe_code)]
unsafe impl Send for HTMLMediaElementEventHandler {}

impl HTMLMediaElementEventHandler {
    fn new(element: &HTMLMediaElement) -> Self {
        Self {
            element: MediaElementWeakRef::new(element),
        }
    }

    fn handle_player_event(&self, cx: &mut JSContext, player_id: usize, event: PlayerEvent) {
        let Some(element) = self.element.root() else {
            return;
        };

        // Abort event processing if the associated media player is outdated.
        if element.player_id().is_none_or(|id| id != player_id) {
            return;
        }

        match event {
            PlayerEvent::DurationChanged(duration) => element.playback_duration_changed(duration),
            PlayerEvent::EndOfStream => element.playback_end(cx),
            PlayerEvent::EnoughData => element.playback_enough_data(cx),
            PlayerEvent::Error(ref error) => element.playback_error(cx, error),
            PlayerEvent::MetadataUpdated(ref metadata) => {
                element.playback_metadata_updated(cx, metadata)
            },
            PlayerEvent::NeedData => element.playback_need_data(cx),
            PlayerEvent::PositionChanged(position) => {
                element.playback_position_changed(cx, position)
            },
            PlayerEvent::SeekData(offset, seek_lock) => {
                element.fetch_request(cx, Some(offset), Some(seek_lock))
            },
            PlayerEvent::SeekDone(position) => element.playback_seek_done(cx, position),
            PlayerEvent::StateChanged(ref state) => element.playback_state_changed(cx, state),
            PlayerEvent::VideoFrameUpdated(presented_wall) => element.playback_video_frame_updated(cx, presented_wall),
        }
    }
}

/// Keeps a rough estimate of a media player's native memory associated with
/// the element's JS object. Dropping the guard removes the association, so the
/// accounting stays balanced across player resets and element finalization.
#[derive(MallocSizeOf)]
struct PlayerMemoryAssociation {
    #[ignore_malloc_size_of = "not owned memory"]
    jsobject: *mut js::jsapi::JSObject,
    bytes: usize,
}

impl PlayerMemoryAssociation {
    #[expect(unsafe_code)]
    fn new(jsobject: *mut js::jsapi::JSObject, bytes: usize) -> Option<Self> {
        if jsobject.is_null() {
            return None;
        }
        unsafe {
            js::jsapi::AddAssociatedMemory(jsobject, bytes, js::jsapi::MemoryUse::DOMBinding);
        }
        Some(Self { jsobject, bytes })
    }
}

impl Drop for PlayerMemoryAssociation {
    #[expect(unsafe_code)]
    fn drop(&mut self) {
        unsafe {
            js::jsapi::RemoveAssociatedMemory(
                self.jsobject,
                self.bytes,
                js::jsapi::MemoryUse::DOMBinding,
            );
        }
    }
}

impl Drop for HTMLMediaElementEventHandler {
    fn drop(&mut self) {
        // The weak reference to the media element is not thread-safe and MUST be deleted on the
        // script thread, which is guaranteed by ownership of the `event handler` in the IPC router
        // callback (queued task to the media element task source) and the media element itself.
        assert_in_script();
    }
}
