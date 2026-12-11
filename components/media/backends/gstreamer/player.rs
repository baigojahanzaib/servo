/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, Once};
use std::time;

use byte_slice_cast::AsSliceOf;
use glib;
use glib::prelude::*;
use gstreamer;
use gstreamer_app;
use gstreamer_play;
use gstreamer_play::prelude::*;
use malloc_size_of::MallocSizeOf;
use malloc_size_of_derive::MallocSizeOf;
use servo_base::generic_channel::{self, GenericCallback, GenericReceiver};
use servo_media::MediaInstanceError;
use servo_media_player::audio::AudioRenderer;
use servo_media_player::context::PlayerGLContext;
use servo_media_player::metadata::Metadata;
use servo_media_player::video::VideoFrameRenderer;
use servo_media_player::{
    PlaybackState, Player, PlayerError, PlayerEvent, SeekLock, SeekLockMsg, StreamType,
};
use servo_media_streams::registry::{MediaStreamId, get_stream};
use servo_media_traits::{BackendMsg, ClientContextId, MediaInstance};

use super::BACKEND_BASE_TIME;
use crate::media_stream::GStreamerMediaStream;
use crate::media_stream_source::{ServoMediaStreamSrc, register_servo_media_stream_src};
use crate::mse_source::{ServoMse, register_servo_mse};
use crate::render::GStreamerRender;
use crate::source::{ServoSrc, register_servo_src};

const DEFAULT_MUTED: bool = false;
const DEFAULT_PAUSED: bool = true;
const DEFAULT_CAN_RESUME: bool = false;
const DEFAULT_PLAYBACK_RATE: f64 = 1.0;
const DEFAULT_VOLUME: f64 = 1.0;
const DEFAULT_TIME_RANGES: Vec<Range<f64>> = vec![];

const MAX_BUFFER_SIZE: i32 = 500 * 1024 * 1024;

/// Opt-in experiment for progressive/seekable streams only. Keep the existing
/// default unless a native memory and playback comparison establishes a win.
/// Reject zero, negative, malformed and out-of-range settings instead of
/// silently configuring an invalid or overflowing GStreamer property.
fn progressive_buffer_size(value: Option<&str>) -> i32 {
    value
        .and_then(|v| v.parse::<i32>().ok())
        .filter(|mib| (8..=500).contains(mib))
        .map_or(MAX_BUFFER_SIZE, |mib| mib * 1024 * 1024)
}

#[cfg(test)]
mod progressive_buffer_experiment_tests {
    use super::{MAX_BUFFER_SIZE, progressive_buffer_size};

    #[test]
    fn valid_experiment_sizes_are_exact_mib() {
        for mib in [8, 32, 64, 128, 500] {
            assert_eq!(progressive_buffer_size(Some(&mib.to_string())), mib * 1024 * 1024);
        }
    }

    #[test]
    fn invalid_or_absent_values_keep_the_existing_default() {
        for input in [None, Some(""), Some("0"), Some("-1"), Some("7"), Some("501"),
                      Some("1.5"), Some("invalid"), Some("2147483647")] {
            assert_eq!(progressive_buffer_size(input), MAX_BUFFER_SIZE);
        }
    }
}


/// Run a gstreamer signal-callback body catching any panic before it can
/// unwind into the calling C thread. Gstreamer invokes these callbacks from
/// its own internal (C) threads; an unwind crossing those foreign frames is
/// undefined behaviour, and an uncaught panic kills the thread silently,
/// leaving the media element in a permanently degraded state. A caught panic
/// is logged by the panic hook (like every other thread) and the callback
/// simply does not complete its update — the player degrades gracefully
/// instead of dying.
fn run_callback_guarded<F, T>(body: F) -> Option<T>
where
    F: FnOnce() -> T,
{
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(body)).ok()
}

fn metadata_from_media_info(media_info: &gstreamer_play::PlayMediaInfo) -> Result<Metadata, ()> {
    let dur = media_info.duration();
    let duration = if let Some(dur) = dur {
        let mut nanos = dur.nseconds();
        nanos %= 1_000_000_000;
        let seconds = dur.seconds();
        Some(time::Duration::new(seconds, nanos as u32))
    } else {
        None
    };

    let mut audio_tracks = Vec::new();
    let mut video_tracks = Vec::new();

    let format = media_info
        .container_format()
        .unwrap_or_else(|| glib::GString::from(""))
        .to_string();

    for stream_info in media_info.stream_list() {
        let stream_type = stream_info.stream_type();
        match stream_type.as_str() {
            "audio" => {
                let codec = stream_info
                    .codec()
                    .unwrap_or_else(|| glib::GString::from(""))
                    .to_string();
                audio_tracks.push(codec);
            },
            "video" => {
                let codec = stream_info
                    .codec()
                    .unwrap_or_else(|| glib::GString::from(""))
                    .to_string();
                video_tracks.push(codec);
            },
            _ => {},
        }
    }

    let mut width: u32 = 0;
    let height: u32 = if media_info.number_of_video_streams() > 0 {
        let first_video_stream = &media_info.video_streams()[0];
        width = first_video_stream.width() as u32;
        first_video_stream.height() as u32
    } else {
        0
    };

    let is_seekable = media_info.is_seekable();
    let is_live = media_info.is_live();
    let title = media_info.title().map(|s| s.as_str().to_string());

    Ok(Metadata {
        duration,
        width,
        height,
        format,
        is_seekable,
        audio_tracks,
        video_tracks,
        is_live,
        title,
    })
}


static NEXT_PLAYER_GEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

pub struct GStreamerAudioChunk(gstreamer::buffer::MappedBuffer<gstreamer::buffer::Readable>);
impl AsRef<[f32]> for GStreamerAudioChunk {
    fn as_ref(&self) -> &[f32] {
        self.0.as_ref().as_slice_of::<f32>().unwrap_or_default()
    }
}

/// Default audio output for media elements: decoded PCM frames are pushed
/// into a small side pipeline (appsrc → audioconvert → audioresample →
/// autoaudiosink) that renders to the system audio device. Without this
/// path media playback is silent: the only AudioRenderer implementation in
/// the tree belongs to the WebAudio MediaElementSourceNode, so ordinary
/// playback drain-and-drops every audio frame (sec1zt579).
///
/// Pacing: the appsrc blocks when its internal queue is full, so once the
/// device-side pipeline is saturated the push itself throttles the media
/// pipeline's audio consumption to realtime — the audio device clock
/// becomes the pacing authority, replacing the sync=false free-run that
/// otherwise drains buffered audio at decode speed (measured 4.4x
/// realtime on twitch). Input timestamps are rebased to zero at the first
/// frame because the output pipeline's clock starts at creation.
struct AudioOutputPipeline {
    pipeline: gstreamer::Pipeline,
    appsrc: gstreamer_app::AppSrc,
    caps: gstreamer::Caps,
    broken: bool,
    in_base: Option<u64>,
    out_base: u64,
    last_in_pts: Option<u64>,
    last_out_pts: u64,
    clock: Option<Arc<Mutex<MediaClock>>>,
}

impl AudioOutputPipeline {
    fn create(caps: &gstreamer::CapsRef, clock: Option<Arc<Mutex<MediaClock>>>) -> Option<Self> {
        let pipeline = gstreamer::Pipeline::new();
        let caps_owned = caps.to_owned();
        let appsrc = gstreamer_app::AppSrc::builder()
            .caps(&caps_owned)
            .format(gstreamer::Format::Time)
            .block(true)
            .do_timestamp(true)
            .is_live(true)
            .max_bytes(1024 * 192)
            .build();
        let convert = gstreamer::ElementFactory::make("audioconvert").build().ok()?;
        let resample = gstreamer::ElementFactory::make("audioresample").build().ok()?;
        let sink = gstreamer::ElementFactory::make("autoaudiosink").build().ok()?;
        appsrc.set_property("name", "avout-src");
        sink.set_property("name", "avout-sink");
        let appsrc_elem = appsrc.clone().upcast();
        pipeline
            .add_many([&appsrc_elem, &convert, &resample, &sink])
            .ok()?;
        let linked = if std::env::var("AVOUT_DIRECT").is_ok() {
            gstreamer::Element::link_many([&appsrc_elem, &sink])
        } else {
            gstreamer::Element::link_many([&appsrc_elem, &convert, &resample, &sink])
        };
        linked.ok()?;
        let state_result = pipeline.set_state(gstreamer::State::Playing);
        if state_result.is_err() {
            return None;
        }
        Some(Self {
            pipeline,
            appsrc,
            caps: caps.to_owned(),
            broken: false,
            in_base: None,
            out_base: 0,
            last_in_pts: None,
            last_out_pts: 0,
            clock,
        })
    }

    fn push(&mut self, buffer: &gstreamer::BufferRef, stream_shift: f64) {
        if self.broken {
            return;
        }
        let Ok(mut copy) = buffer.copy_deep() else {
            self.broken = true;
            return;
        };
        {
            // Clock-truthful placement: each frame is stamped so it renders
            // when the wall-clock media clock reaches the frame's media pts —
            // out_pts = output_running_now + (in_pts - media_clock.now()).
            // Frames ahead of playback land in the future, late frames render
            // on arrival, and the output device clock paces everything —
            // input burst rate becomes irrelevant, which is what the
            // rebase-anchor heuristic (sec1zt580) could only approximate.
            // Without a clock (very first frames before creation wiring, or
            // progressive streams where input is already clock-paced) fall
            // back to the rebase-anchor behavior.
            let copy_mut = copy.make_mut();
            let in_pts = buffer.pts().map(|t| t.nseconds());
            let running = self
                .pipeline
                .current_running_time()
                .map(|t| t.nseconds())
                .unwrap_or(0);
            if let (Some(pts), Some(ref clock_arc)) = (in_pts, self.clock.as_ref()) {
                let media_now = clock_arc.lock().unwrap().now();
                let pts_sec = pts as f64 / 1_000_000_000.0 - stream_shift;
                // Late frames play immediately, never in the output's past:
                // stamping a frame behind the running time hands the sink a
                // timestamp it drops as too-late — measured on live twitch
                // (input-starved decode 28s behind the clock): every frame
                // stamped in the past, total silence while decode flowed.
                // Mirroring the video presenter, lateness degrades to
                // play-on-arrival; earliness keeps its future placement.
                let delay_ns = ((pts_sec - media_now) * 1_000_000_000.0) as i64;
                let target = running as i64 + delay_ns.max(0);
                let mut out = if target < 0 { 0u64 } else { target as u64 };
                if out <= self.last_out_pts {
                    out = self.last_out_pts + 1_000_000;
                }
                self.last_out_pts = out;
                static PS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                let pc = PS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                if pc % 200 == 0 || pc < 3 {
                    eprintln!("[mse] aout push n={} in_pts={:.2} media_now={:.2} running={:.2} out={:.2}", pc, pts_sec, media_now, running as f64 / 1e9, out as f64 / 1e9);
                }
                copy_mut.set_pts(gstreamer::ClockTime::from_nseconds(out));
                copy_mut.set_dts(Option::<gstreamer::ClockTime>::None);
            } else if let Some(pts) = in_pts {
                let discontinuity = match self.last_in_pts {
                    Some(last) => pts < last || pts > last + 1_000_000_000,
                    None => true,
                };
                if discontinuity || self.in_base.is_none() {
                    self.in_base = Some(pts);
                    self.out_base = running;
                    self.last_out_pts = running;
                }
                let in_base = self.in_base.unwrap();
                let mut out = self.out_base + pts.saturating_sub(in_base);
                if out <= self.last_out_pts {
                    out = self.last_out_pts + 1_000_000;
                }
                self.last_out_pts = out;
                self.last_in_pts = Some(pts);
                copy_mut.set_pts(gstreamer::ClockTime::from_nseconds(out));
                copy_mut.set_dts(Option::<gstreamer::ClockTime>::None);
            } else {
                copy_mut.set_pts(Option::<gstreamer::ClockTime>::None);
                copy_mut.set_dts(Option::<gstreamer::ClockTime>::None);
            }
        }
        if self.appsrc.push_buffer(copy).is_err() {
            eprintln!("[audio] output push failed — disabling audio output");
            self.broken = true;
        }
    }
}

impl Drop for AudioOutputPipeline {
    fn drop(&mut self) {
        let _ = self.pipeline.set_state(gstreamer::State::Null);
    }
}

#[derive(PartialEq)]
enum PlayerSource {
    Seekable(ServoSrc),
    Stream(ServoMediaStreamSrc),
    Mse(ServoMse),
}

impl MallocSizeOf for PlayerSource {
    fn size_of(&self, _ops: &mut malloc_size_of::MallocSizeOfOps) -> usize {
        // Currently both are external types
        0
    }
}

/// Wall-clock media clock: the playback position reference that real
/// consumption pacing keys off. Unlike decode-derived position reporting,
/// this advances at wall rate while playing, freezes while paused, and
/// re-anchors on seeks — the independent timebase that the 11x decode race
/// measurement (sec1zt582) proved missing. Consumption coupling (video
/// render, audio output, byte-feed throttling) keys off this clock.
struct MediaClock {
    anchor_media: f64,
    anchor_wall: std::time::Instant,
    rate: f64,
    playing: bool,
    first_frame_anchored: bool,
    explicitly_seeked: bool,
}

impl MediaClock {
    fn new() -> Self {
        Self {
            anchor_media: 0.0,
            anchor_wall: std::time::Instant::now(),
            rate: 1.0,
            playing: false,
            first_frame_anchored: false,
            explicitly_seeked: false,
        }
    }

    /// Snap the clock to the first decoded frame's pts. Mid-stream starts
    /// (timestamp navigation, position resume, live edge) deliver content
    /// whose pts is far from zero while the clock initializes at zero — the
    /// clock-driven presenter then holds every frame as far-future and the
    /// video visibly freezes until the player JS fires its init seek
    /// (measured on youtube ?t=120s: frozen ~2.5s). The spec-correct start
    /// position is the earliest buffered content, so the first frame's pts
    /// IS the correct initial anchor. Explicit seeks supersede: once the
    /// element positions the clock, content arrival must not move it.
    fn anchor_first_frame(&mut self, pts: f64) {
        if self.first_frame_anchored || self.explicitly_seeked {
            return;
        }
        self.first_frame_anchored = true;
        if (pts - self.anchor_media).abs() > 1.0 {
            eprintln!("[mse] media clock anchored to first frame pts={:.2}", pts);
        }
        self.anchor_media = pts;
        self.anchor_wall = std::time::Instant::now();
    }

    fn now(&self) -> f64 {
        if self.playing {
            self.anchor_media + self.anchor_wall.elapsed().as_secs_f64() * self.rate
        } else {
            self.anchor_media
        }
    }

    fn set_playing(&mut self, playing: bool) {
        if playing == self.playing {
            return;
        }
        self.anchor_media = self.now();
        self.anchor_wall = std::time::Instant::now();
        self.playing = playing;
    }

    fn reanchor(&mut self, media_pos: f64) {
        self.explicitly_seeked = true;
        self.anchor_media = media_pos;
        self.anchor_wall = std::time::Instant::now();
    }

    fn set_rate(&mut self, rate: f64) {
        if (self.rate - rate).abs() < f64::EPSILON {
            return;
        }
        self.anchor_media = self.now();
        self.anchor_wall = std::time::Instant::now();
        self.rate = rate;
    }
}

/// Non-destructive MSE seek/ad-skip drain coordination.
///
/// Because `decodebin3` deadlocks on live-pipeline `FlushStart`/`StreamStart`,
/// pre-skip frames still buffered inside `appsrc -> demuxer -> multiqueue ->
/// decoder` must drain downstream. On a non-passthrough MSE seek, `MseSource`
/// bumps `push_generation` and pushes a serialized `CustomDownstream` event
/// (`"servo-mse-gen"`) in-band right before the first post-seek buffer. While
/// `seen_gen < target_gen`, both `video_sink` and `audio_sink` drop pre-skip
/// samples at full CPU decode speed (zero pixel copies, zero presenter/clock
/// throttling) until the marker arrives, cutting the ~6s drain gap to <200ms
/// without perturbing `decodebin3` state.
struct MseDrainState {
    target_gen: AtomicU64,
    video_seen_gen: AtomicU64,
    audio_seen_gen: AtomicU64,
    /// Seek generation eligible for post-marker clock reanchor and shift
    /// auto-calibration. Set to `generation` on `start_drain` and cleared to
    /// `0` ONLY on forward-seek passthrough (`cancel_drain`), so a skipped
    /// marker on one track (e.g. audio) never disables valid video marker
    /// calibration, while a late marker after forward passthrough is ignored.
    calibration_gen: AtomicU64,
    seek_target_bits: AtomicU64,
    /// Effective PTS-to-media-time shift (f64 bits). Updated by script-side
    /// `set_mse_stream_shift` AND auto-calibrated from the first post-marker
    /// video frame's PTS (`first_pts - seek_target`) so continuation-rebased
    /// streams (e.g. WebM ad-skip whose first post-skip frame arrives at
    /// `pts = 6.001` for `seek_target = 0.0`) present immediately without
    /// waiting for `media_clock` to catch up to the continuation offset.
    stream_shift_bits: AtomicU64,
    /// Generation for which script explicitly supplied `set_mse_stream_shift`
    /// (e.g. fMP4 retained-fragment backward seek). Auto-calibration will not
    /// overwrite an explicit script shift for the active seek generation.
    script_shift_gen: AtomicU64,
    reanchor_shift_on_next_frame: AtomicBool,
    /// False after a forward-passthrough cancel: the backward seek's
    /// target reanchor is suppressed, but shift calibration survives.
    reanchor_allowed: AtomicBool,
    /// Highest media-time (pts minus shift-at-capture) ever decoded,
    /// f64 bits — the decode frontier. Forward discontinuity reanchors
    /// clamp to it: a target beyond every frame the pipeline has ever
    /// seen is player.js speculation, and adopting it inflates the
    /// reported position past real content, which feeds the rebase
    /// continuation and compounds (the vboot1 inflation chain:
    /// reanchor 1543 -> position 208-vs-1543 confusion -> rebase shift
    /// blowout). The frontier ratchets forward as decode progresses,
    /// so legitimate live-edge leaps land within seconds of appends.
    frontier_bits: AtomicU64,
    /// Media-time threshold (f64 bits) below which forward-seek passthrough
    /// frames must not render. Forward passthrough keeps transport continuity,
    /// but a user-visible seek still has skip semantics: continuous decode may
    /// pass through the skipped interval, it may not present it.
    forward_discard_until_bits: AtomicU64,
    /// Set while a forward-passthrough discard window is waiting for the
    /// first frame at or beyond its target. That first frame is the moment
    /// the seek becomes presentable, so it — not the speculative seek call —
    /// anchors the media clock.
    forward_anchor_pending: AtomicBool,
    /// Source element of the independent output-device audio pipeline. Forward
    /// seeks flush through it so PCM already accepted by that side pipeline is
    /// discarded instead of playing as bounded seek residue.
    audio_output_appsrc: Mutex<Option<gstreamer_app::AppSrc>>,
    started_at: Mutex<Option<std::time::Instant>>,
    video_dropped: AtomicU64,
    audio_dropped: AtomicU64,
    /// Raw nanosecond PTS of the most recently accepted decoded sample.
    /// Concatenated/overlapping MSE generations can emit the same timestamp
    /// twice; exact duplicates are never distinct visible/audio frames.
    last_video_pts_ns: AtomicU64,
    last_audio_pts_ns: AtomicU64,
}

impl MseDrainState {
    const SAFETY_DEADLINE_MS: u64 = 1500;

    fn new() -> Self {
        Self {
            target_gen: AtomicU64::new(0),
            video_seen_gen: AtomicU64::new(0),
            audio_seen_gen: AtomicU64::new(0),
            calibration_gen: AtomicU64::new(0),
            seek_target_bits: AtomicU64::new(0.0f64.to_bits()),
            stream_shift_bits: AtomicU64::new(0.0f64.to_bits()),
            script_shift_gen: AtomicU64::new(0),
            reanchor_shift_on_next_frame: AtomicBool::new(false),
            reanchor_allowed: AtomicBool::new(true),
            frontier_bits: AtomicU64::new(0.0f64.to_bits()),
            forward_discard_until_bits: AtomicU64::new(0.0f64.to_bits()),
            forward_anchor_pending: AtomicBool::new(false),
            audio_output_appsrc: Mutex::new(None),
            started_at: Mutex::new(None),
            video_dropped: AtomicU64::new(0),
            audio_dropped: AtomicU64::new(0),
            last_video_pts_ns: AtomicU64::new(u64::MAX),
            last_audio_pts_ns: AtomicU64::new(u64::MAX),
        }
    }

    fn duplicate_or_record_video_pts(&self, pts_ns: u64) -> bool {
        if self.last_video_pts_ns.load(Ordering::Relaxed) == pts_ns {
            return true;
        }
        self.last_video_pts_ns.store(pts_ns, Ordering::Relaxed);
        false
    }

    fn duplicate_or_record_audio_pts(&self, pts_ns: u64) -> bool {
        if self.last_audio_pts_ns.load(Ordering::Relaxed) == pts_ns {
            return true;
        }
        self.last_audio_pts_ns.store(pts_ns, Ordering::Relaxed);
        false
    }

    fn stream_shift(&self) -> f64 {
        f64::from_bits(self.stream_shift_bits.load(Ordering::Relaxed))
    }

    fn frontier_max(&self, media_time: f64) {
        let mut cur = self.frontier_bits.load(Ordering::Relaxed);
        while media_time > f64::from_bits(cur) {
            match self.frontier_bits.compare_exchange_weak(
                cur,
                media_time.to_bits(),
                Ordering::SeqCst,
                Ordering::Relaxed,
            ) {
                Ok(_) => break,
                Err(actual) => cur = actual,
            }
        }
    }

    fn frontier(&self) -> f64 {
        f64::from_bits(self.frontier_bits.load(Ordering::Relaxed))
    }

    fn set_forward_discard_until(&self, target: f64) {
        if target.is_finite() && target > 0.0 {
            self.forward_discard_until_bits
                .store(target.to_bits(), Ordering::SeqCst);
            self.forward_anchor_pending.store(true, Ordering::SeqCst);
            self.flush_audio_output_for_seek();
        }
    }

    fn register_audio_output_appsrc(&self, appsrc: gstreamer_app::AppSrc) {
        *self.audio_output_appsrc.lock().unwrap() = Some(appsrc);
    }

    fn flush_audio_output_for_seek(&self) {
        let appsrc = self.audio_output_appsrc.lock().unwrap().clone();
        let Some(appsrc) = appsrc else {
            return;
        };
        let start = appsrc.send_event(gstreamer::event::FlushStart::new());
        let stop = appsrc.send_event(gstreamer::event::FlushStop::new(true));
        eprintln!("[mse] audio output seek flush start={} stop={}", start, stop);
    }

    fn clear_forward_discard_until(&self) {
        self.forward_discard_until_bits
            .store(0.0f64.to_bits(), Ordering::SeqCst);
        self.forward_anchor_pending.store(false, Ordering::SeqCst);
    }

    fn should_discard_forward_passthrough(&self, media_time: f64) -> bool {
        let until = f64::from_bits(self.forward_discard_until_bits.load(Ordering::SeqCst));
        until > 0.0 && media_time < until
    }

    /// Consume the one-shot forward-passthrough clock anchor when decode
    /// reaches the seek target. Without this anchor the target frame arrives
    /// `seek_delta` ahead of the old clock and the bounded per-frame catch-up
    /// correction turns the skip into sustained fast-forward playback.
    fn consume_forward_passthrough_anchor(&self, media_time: f64) -> Option<f64> {
        let until = f64::from_bits(self.forward_discard_until_bits.load(Ordering::SeqCst));
        if until <= 0.0 || media_time < until {
            return None;
        }
        if !self.forward_anchor_pending.swap(false, Ordering::SeqCst) {
            return None;
        }
        self.forward_discard_until_bits
            .store(0.0f64.to_bits(), Ordering::SeqCst);
        Some(until)
    }

    fn set_stream_shift(&self, shift: f64) {
        self.stream_shift_bits
            .store(shift.to_bits(), Ordering::Relaxed);
        let current_target = self.target_gen.load(Ordering::SeqCst);
        if current_target > 0 {
            self.script_shift_gen.store(current_target, Ordering::SeqCst);
        }
    }

    fn cancel_drain(&self) {
        // Shift calibration SURVIVES the cancel: once a backward refeed
        // has executed, the stream bytes really are continuation-rebased
        // no matter what player.js does next — losing the calibration
        // future-traps every decoded frame permanently (measured live:
        // boot dance where the forward passthrough lands before the
        // late video marker — clock frozen at 2.4, stash full of
        // pts-1858 frames that never present). What the cancel suppresses
        // is only the backward-target clock reanchor, which would yank
        // the clock back to a seek player.js has since moved past.
        self.reanchor_allowed.store(false, Ordering::SeqCst);
        self.reanchor_shift_on_next_frame
            .store(false, Ordering::SeqCst);
        let effective = self.target_gen.load(Ordering::SeqCst);
        self.video_seen_gen.fetch_max(effective, Ordering::SeqCst);
        self.audio_seen_gen.fetch_max(effective, Ordering::SeqCst);
    }

    fn on_marker_skipped(&self, generation: u64) {
        // Only release drain if this skipped marker belongs to the active seek
        // generation; never let a superseded seek cancel a newer seek's drain.
        // Keep `calibration_gen` intact so a valid video marker on the video
        // track still calibrates continuation-rebased PTS shifts.
        if generation > 0 && generation == self.target_gen.load(Ordering::SeqCst) {
            self.video_seen_gen.fetch_max(generation, Ordering::SeqCst);
            self.audio_seen_gen.fetch_max(generation, Ordering::SeqCst);
        }
    }

    fn maybe_calibrate_post_drain_shift(&self, frame_pts: f64, clock: &Arc<Mutex<MediaClock>>) {
        if self
            .reanchor_shift_on_next_frame
            .swap(false, Ordering::SeqCst)
        {
            let target = self.target_gen.load(Ordering::SeqCst);
            if self.script_shift_gen.load(Ordering::SeqCst) == target && target > 0 {
                // Script already provided the authoritative shift for this seek
                // (e.g. fMP4 retained-fragment refeed starting at an earlier
                // keyframe boundary); do not overwrite it.
                return;
            }
            let seek_target = f64::from_bits(self.seek_target_bits.load(Ordering::SeqCst));
            let current_shift = self.stream_shift();
            // Only auto-calibrate when the first post-marker frame is
            // continuation-rebased substantially ahead of `seek_target`
            // (e.g. WebM ad-skip where content_b starts at pts=6.001 for
            // seek_target=0.0). Never overwrite for a keyframe slightly before
            // or at `seek_target`.
            if frame_pts - current_shift - seek_target > 0.5 {
                let shift = frame_pts - seek_target;
                self.stream_shift_bits
                    .store(shift.to_bits(), Ordering::Relaxed);
                if self.reanchor_allowed.load(Ordering::SeqCst) {
                    clock.lock().unwrap().reanchor(seek_target);
                }
                eprintln!(
                    "[mse] drain-calibrate first_pts={:.3} seek_target={:.3} shift={:.3}",
                    frame_pts, seek_target, shift
                );
            }
        }
    }

    /// Post-seek recovery position pin (sec-win24): while the drain window is
    /// young — the reset+refeed re-plumbing takes 3-5s measured — report the
    /// seek target as the position truth. Returns None once the window ages
    /// out, after which starvation honesty (the present-pos clamp) applies.
    fn post_seek_recovery_report(&self) -> Option<f64> {
        let started = (*self.started_at.lock().unwrap())?;
        if started.elapsed().as_millis() < 15000 {
            return Some(f64::from_bits(self.seek_target_bits.load(Ordering::SeqCst)));
        }
        None
    }

    /// Pin reported position at a forward-passthrough seek target while
    /// decode chews the skipped interval. Unlike `start_drain`, this does
    /// not arm generation markers or shift recalibration: forward
    /// passthrough preserves the existing byte stream.
    fn pin_forward_seek_recovery(&self, target_secs: f64) {
        self.seek_target_bits
            .store(target_secs.to_bits(), Ordering::SeqCst);
        *self.started_at.lock().unwrap() = Some(std::time::Instant::now());
    }

    fn start_drain(&self, generation: u64, target_secs: f64) {
        self.clear_forward_discard_until();
        self.seek_target_bits
            .store(target_secs.to_bits(), Ordering::SeqCst);
        self.reanchor_shift_on_next_frame
            .store(false, Ordering::SeqCst);
        self.video_dropped.store(0, Ordering::Relaxed);
        self.audio_dropped.store(0, Ordering::Relaxed);
        self.last_video_pts_ns.store(u64::MAX, Ordering::Relaxed);
        self.last_audio_pts_ns.store(u64::MAX, Ordering::Relaxed);
        *self.started_at.lock().unwrap() = Some(std::time::Instant::now());
        self.calibration_gen.store(generation, Ordering::SeqCst);
        self.target_gen.store(generation, Ordering::SeqCst);
        self.reanchor_allowed.store(true, Ordering::SeqCst);
    }

    fn is_video_draining(&self) -> bool {
        let target = self.target_gen.load(Ordering::SeqCst);
        if self.video_seen_gen.load(Ordering::SeqCst) >= target {
            return false;
        }
        if let Some(started) = *self.started_at.lock().unwrap() &&
            started.elapsed().as_millis() as u64 >= Self::SAFETY_DEADLINE_MS
        {
            // The timeout must NOT release while calibration is pending:
            // frames flowing between timeout and marker bake the
            // uncalibrated shift into their capture permanently, and four
            // of them fill the stash — deadlocking presentation before
            // calibration can ever fire (gaptest2 evidence: re-plumbing
            // takes ~2.7s against the 1.5s deadline, so the window opens
            // on every boot reset). Marker loss means a broken stream in
            // the first place; black video there is honest failure, not
            // a new hazard. Release only when the marker has been seen
            // (calibration armed) or no calibration is outstanding.
            let calibration_pending =
                self.calibration_gen.load(Ordering::SeqCst) >
                    self.video_seen_gen.load(Ordering::SeqCst);
            if calibration_pending {
                self.video_dropped.fetch_add(1, Ordering::Relaxed);
                return true;
            }
            self.video_seen_gen.fetch_max(target, Ordering::SeqCst);
            eprintln!(
                "[mse] drain-timeout video gen={} dropped={} elapsed_ms={}",
                target,
                self.video_dropped.load(Ordering::Relaxed),
                started.elapsed().as_millis()
            );
            return false;
        }
        self.video_dropped.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn is_audio_draining(&self) -> bool {
        let target = self.target_gen.load(Ordering::SeqCst);
        if self.audio_seen_gen.load(Ordering::SeqCst) >= target {
            return false;
        }
        if let Some(started) = *self.started_at.lock().unwrap() &&
            started.elapsed().as_millis() as u64 >= Self::SAFETY_DEADLINE_MS
        {
            self.audio_seen_gen.fetch_max(target, Ordering::SeqCst);
            eprintln!(
                "[mse] drain-timeout audio gen={} dropped={} elapsed_ms={}",
                target,
                self.audio_dropped.load(Ordering::Relaxed),
                started.elapsed().as_millis()
            );
            return false;
        }
        self.audio_dropped.fetch_add(1, Ordering::Relaxed);
        true
    }

    fn on_video_marker(&self, generation: u64, clock: &Arc<Mutex<MediaClock>>) {
        self.video_seen_gen.fetch_max(generation, Ordering::SeqCst);
        let target = self.target_gen.load(Ordering::SeqCst);
        let elapsed_ms = self
            .started_at
            .lock()
            .unwrap()
            .map(|t| t.elapsed().as_millis())
            .unwrap_or(0);
        if generation > 0 && generation == self.calibration_gen.load(Ordering::SeqCst) {
            self.reanchor_shift_on_next_frame
                .store(true, Ordering::SeqCst);
            if self.reanchor_allowed.load(Ordering::SeqCst) {
                let seek_target = f64::from_bits(self.seek_target_bits.load(Ordering::SeqCst));
                clock.lock().unwrap().reanchor(seek_target);
            }
        }
        eprintln!(
            "[mse] drain-marker video gen={} target={} dropped={} elapsed_ms={}",
            generation,
            target,
            self.video_dropped.load(Ordering::Relaxed),
            elapsed_ms
        );
    }

    fn on_audio_marker(&self, generation: u64) {
        self.audio_seen_gen.fetch_max(generation, Ordering::SeqCst);
        let target = self.target_gen.load(Ordering::SeqCst);
        let elapsed_ms = self
            .started_at
            .lock()
            .unwrap()
            .map(|t| t.elapsed().as_millis())
            .unwrap_or(0);
        eprintln!(
            "[mse] drain-marker audio gen={} target={} dropped={} elapsed_ms={}",
            generation,
            target,
            self.audio_dropped.load(Ordering::Relaxed),
            elapsed_ms
        );
    }
}

#[derive(MallocSizeOf)]
struct PlayerInner {
    #[ignore_malloc_size_of = "External Type"]
    player: gstreamer_play::Play,
    #[ignore_malloc_size_of = "External Type"]
    signal_adapter: gstreamer_play::PlaySignalAdapter,
    source: Option<PlayerSource>,
    #[ignore_malloc_size_of = "External Type"]
    video_sink: gstreamer_app::AppSink,
    input_size: u64,
    seekable: bool,
    #[ignore_malloc_size_of = "External Type"]
    play_state: gstreamer_play::PlayState,
    paused: Cell<bool>,
    can_resume: Cell<bool>,
    playback_rate: Cell<f64>,
    muted: Cell<bool>,
    volume: Cell<f64>,
    stream_type: StreamType,
    last_metadata: Option<Metadata>,
    #[ignore_malloc_size_of = "External Type"]
    cat: gstreamer::DebugCategory,
    #[conditional_malloc_size_of]
    enough_data: Arc<AtomicBool>,
    /// To allow teardown to free seek_data that is waiting for the script thread.
    seek_lock: Option<SeekLock>,
    /// MSE position reporting correction: after a seek the flush+recreate
    /// re-bases the pipeline at the first post-seek buffer, so playbin position
    /// reports time-since-seek instead of presentation time. The seek target is
    /// the offset that must be added back. Zero before the first seek.
    mse_position_offset: Cell<f64>,
    mse_position_anchor: Cell<f64>,
    /// Continuation-rebase shift (sec: position-correctness slice): refed and
    /// appended fmp4 bytes are tfdt-rewritten forward-monotonic, so the raw
    /// pipeline position runs ahead of media time by this shift. Reporting
    /// and seek decisions subtract it.
    mse_stream_shift: Cell<f64>,
    mse_last_reported: Cell<f64>,
    /// Last time a gstplay position-update signal arrived — the watchdog
    /// poller only compensates when the signal source is dead.
    last_pos_signal: Cell<std::time::Instant>,
    /// Media time (stream pts minus shift) of the most recently PRESENTED
    /// video frame — the only position truth the user can actually see.
    /// NaN until the first frame presents.
    mse_present_pos: Cell<f64>,
    /// Serializes MSE seek reset+state-cycle workers: overlapping seeks must
    /// not interleave pipeline state changes and appsrc recreation, or the
    /// pipeline wedges mid-transition (clock never restarts — sec1zt220).
    #[ignore_malloc_size_of = "External Type"]
    mse_seek_serial: Arc<Mutex<()>>,
    /// Generation counter for MSE seeks: a worker that finds itself superseded
    /// while waiting on the serial lock abandons its cycle — the newer seek's
    /// worker performs the only reset+cycle that matters.
    #[ignore_malloc_size_of = "External Type"]
    mse_seek_gen: Arc<AtomicU64>,
    /// Lock-free mirror of mse_stream_shift, written through at every
    /// set_mse_stream_shift. Frame capture cannot take the inner lock
    /// (try_lock contention baked a wrong zero shift into frames permanently
    /// — review finding: rebased frames then read as far-future and blocked
    /// the stash).
    #[ignore_malloc_size_of = "External Type"]
    mse_shift_atomic: Arc<AtomicU64>,
    /// Bumped when a backward reset actually executes (inside the seek
    /// worker). Frames produced before the reset belong to the abandoned
    /// forward position — the presenter drops them on sight instead of
    /// letting them jam the shallow stash in the future (review finding:
    /// post-rewind wedge, FIFO front blocking all refed content).
    #[ignore_malloc_size_of = "External Type"]
    mse_reset_gen: Arc<AtomicU64>,
    /// Rate-limit for the pause watchdog: the last time it re-issued play().
    #[ignore_malloc_size_of = "External Type"]
    wd_last_replay: Cell<Option<std::time::Instant>>,
    #[ignore_malloc_size_of = "fixed-size plain data"]
    media_clock: Arc<Mutex<MediaClock>>,
    #[ignore_malloc_size_of = "External Type"]
    mse_drain: Arc<MseDrainState>,
    #[ignore_malloc_size_of = "External Type"]
    presenter_stash: Arc<PresenterStash>,
}

/// sec-spec-comp-3: the presenter stash paired with condvars. `not_empty` is
/// signaled by the producer when a frame is pushed; `not_full` is signaled
/// by the presenter when a frame is popped. Both waits keep a timeout cap as
/// a liveness fallback (the presenter's exit condition is weak-ref based, so
/// it must still poll occasionally), but steady-state wakeups drop from a
/// fixed 125/sec poll to one wake per video frame.
pub(crate) struct PresenterStash {
    pub frames: Mutex<std::collections::VecDeque<(f64, f64, u64, servo_media_player::video::VideoFrame)>>,
    pub not_empty: std::sync::Condvar,
    pub not_full: std::sync::Condvar,
    /// Drain-aware end-of-stream deferral: gstreamer's EOS fires when the
    /// last frame is delivered INTO the stash, not when it reaches the
    /// screen. Set by the EOS signal handler when frames are still
    /// unpresented; the presenter fires the deferred PlayerEvent::EndOfStream
    /// once it has presented the tail and the stash runs empty.
    pub eos_pending: AtomicBool,
}

impl PlayerInner {
    pub fn set_input_size(&mut self, size: u64) -> Result<(), PlayerError> {
        // Set input_size to proxy its value, since it
        // could be set by the user before calling .setup().
        self.input_size = size;
        if let Some(PlayerSource::Seekable(ref mut source)) = self.source {
            source.set_size(if size > 0 {
                size as i64
            } else {
                -1 // live source
            });
        }
        Ok(())
    }

    pub fn set_seekable(&mut self, seekable: bool) -> Result<(), PlayerError> {
        self.seekable = seekable;
        if let Some(PlayerSource::Seekable(ref mut source)) = self.source {
            source.set_seekable(seekable);
        }
        Ok(())
    }

    pub fn set_mute(&mut self, muted: bool) -> Result<(), PlayerError> {
        if self.muted.get() == muted {
            return Ok(());
        }

        self.muted.set(muted);
        self.player.set_mute(muted);
        Ok(())
    }

    pub fn muted(&self) -> bool {
        self.muted.get()
    }

    pub fn set_playback_rate(&mut self, playback_rate: f64) -> Result<(), PlayerError> {
        // MSE streams are non-seekable in the byte-stream sense but the
        // presentation clock fully supports rate control — and live players
        // (twitch low-latency mode) depend on small rate adjustments to close
        // live-edge latency gaps. Rejecting the rate forces their fallback
        // path: latency grows until the playback monitor fires a hard
        // jump-and-pause recovery cycle (measured live: 24 rate rejections
        // against 25 pause episodes in a 3h xqc soak).
        if self.stream_type != StreamType::Seekable &&
            self.stream_type != StreamType::MediaSource
        {
            return Err(PlayerError::NonSeekableStream);
        }

        if self.playback_rate.get() == playback_rate {
            return Ok(());
        }

        self.playback_rate.set(playback_rate);
        self.media_clock.lock().unwrap().set_rate(playback_rate);

        // The new playback rate will not be passed to the pipeline if the
        // current GstPlay state is less than GST_STATE_PAUSED, which will be
        // set immediately before the initial gstreamer_play_MESSAGE_MEDIA_INFO_UPDATED
        // message is posted to bus.
        // MSE excluded: push-mode pipelines cannot execute gst seeks, so
        // set_rate is meaningless there — the media clock above is what
        // paces MSE presentation. Audio-rate at small catch-up
        // magnitudes is a documented tradeoff.
        if self.last_metadata.is_some() && self.stream_type == StreamType::Seekable {
            self.player.set_rate(playback_rate);
        }
        Ok(())
    }

    pub fn playback_rate(&self) -> f64 {
        self.playback_rate.get()
    }

    pub fn play(&mut self) -> Result<(), PlayerError> {
        // Always forward to the pipeline: after natural end-of-stream the
        // pipeline stops consuming even though this object's paused flag was
        // never set, so the early-return here used to make replay impossible.
        self.paused.set(false);
        self.can_resume.set(false);
        self.media_clock.lock().unwrap().set_playing(true);
        self.player.play();
        Ok(())
    }

    pub fn stop(&mut self) -> Result<(), PlayerError> {
        // Pre-flush before teardown: streaming threads blocked mid-push in
        // full downstream queues must be unblocked or gst's internal stop
        // deadlocks inside gst_element_set_state, wedging the calling
        // script thread and with it pipeline exit / navigation (freeze-on-
        // navigate-away class). FlushStart puts pads in flushing mode so
        // blocked pushes return immediately and streaming threads can exit.
        let _ = self
            .player
            .pipeline()
            .send_event(gstreamer::event::FlushStart::new());
        self.player.stop();
        self.media_clock.lock().unwrap().set_playing(false);
        self.paused.set(true);
        self.can_resume.set(false);
        self.last_metadata = None;
        self.source = None;
        // Teardown nudges for the navigate-away retention class (sec1zt86):
        // an external glib ref on the Play object never drains otherwise,
        // pinning ~140MB per video permanently. NULL the pipeline and flush
        // the bus so in-flight/queued bus messages and their object refs are
        // released. Safety is unaffected: disposal only happens when the
        // reaper verifies the refcount actually drained.
        let pipeline = self.player.pipeline();
        let _ = pipeline.set_state(gstreamer::State::Null);
        if let Some(bus) = pipeline.bus() {
            bus.set_flushing(true);
        }
        Ok(())
    }

    pub fn pause(&mut self) -> Result<(), PlayerError> {
        if self.paused.get() {
            return Ok(());
        }

        self.paused.set(true);
        self.can_resume.set(true);
        self.media_clock.lock().unwrap().set_playing(false);
        self.player.pause();
        Ok(())
    }

    pub fn paused(&self) -> bool {
        self.paused.get()
    }

    pub fn can_resume(&self) -> bool {
        self.can_resume.get()
    }

    pub fn end_of_stream(&mut self) -> Result<(), PlayerError> {
        match self.source {
            Some(ref mut source) => match source {
                PlayerSource::Seekable(source) => source
                    .push_end_of_stream()
                    .map(|_| ())
                    .map_err(|_| PlayerError::EOSFailed),
                PlayerSource::Mse(source) => {
                    source.end_of_stream_all();
                    Ok(())
                },
                _ => Ok(()),
            },
            _ => Ok(()),
        }
    }

    pub fn seek(&mut self, time: f64) -> Result<(), PlayerError> {
        // Undirected entry (legacy/internal callers): fall back to the
        // last-reported-position heuristic. The media element's directed
        // entry is authoritative — see seek_with_direction.
        self.seek_directed(time, None)
    }

    pub fn seek_directed(&mut self, time: f64, backward: Option<bool>) -> Result<(), PlayerError> {
        if self.stream_type == StreamType::Stream {
            return Err(PlayerError::NonSeekableStream);
        }
        // A seek cancels a deferred end-of-stream: playback is no longer
        // advancing toward the end the deferral was waiting on. If the seek
        // lands at or past the end, the pipeline produces a fresh EOS and
        // the deferral re-arms naturally.
        self.presenter_stash
            .eos_pending
            .store(false, Ordering::SeqCst);
        // The media clock re-anchors at the seek target no matter which
        // machinery (passthrough, refeed, or real gst seek) carries the byte
        // stream there — position semantics are defined by the element, not
        // by the pipeline's transport state.
        // EXCEPT MSE (sec-win18): the reanchor was a competing position truth
        // — player.js seek targets are computed in its own model namespace,
        // and reanchoring the clock to them moved presentation timing away
        // from the stream's actual pts namespace, which the inverted
        // position then honestly reported as lagging — driving further
        // correction seeks and inflating the divergence spiral (measured:
        // clock at 2537 while content pts ran 1265). For MSE the clock
        // anchors to presented frames only; seeks change WHAT presents
        // (backward reset+refeed) or nothing at all (forward passthrough),
        // and the clock follows the content either way. Progressive streams
        // keep the reanchor — they execute real gst seeks that genuinely
        // reposition the byte stream.
        // Progressive streams reanchor unconditionally — real gst seeks
        // reposition the byte stream. MSE reanchors ONLY on the backward
        // reset path below (legitimate rewind pacing — refed content must
        // play out at normal speed from the target, not burst-catch-up):
        // forward passthroughs never move the clock (sec-win18).
        if self.stream_type != StreamType::MediaSource {
            self.media_clock.lock().unwrap().reanchor(time);
        }
        if self.stream_type == StreamType::MediaSource {
            // Microseek passthrough (sec1zt556): low-latency live players
            // (twitch) fire tiny forward catch-up corrections (+0.1s) every
            // few seconds. Each one currently triggers the full flush+refeed
            // machinery — pipeline reset, stream re-delivery, qtdemux restart
            // — and the storm wedges playback dead (measured locally: 23
            // seeks/85s, video dead at pts 5.5s). A forward microseek needs
            // none of it: the decode stream is continuous and already carries
            // the target moments after the request. Skip the reset entirely
            // — playback rides through without a single dropped frame, and
            // position reporting is undisturbed because the clock never
            // restarts. The cost — at most `delta` seconds of drift versus
            // the requested target — is invisible at this magnitude, and the
            // player's next correction simply re-measures. Large jumps and
            // backward seeks keep the flush path: they genuinely need data
            // the pipeline does not have queued.
            // The forward/backward decision compares against the last
            // REPORTED position — already in the media namespace (shift
            // applied), always single-namespace, and immune to pipeline-query
            // failure. Measured failure of the live-query approach it
            // replaces: on a backward seek the script-side refeed preparation
            // runs first and disrupts the pipeline state, so query_position
            // fails and unwrap_or(0.0) yields cur_stream=0 — the backward
            // seek misclassifies as a +110s forward jump, the reset never
            // runs, refed bytes push into a non-reset pipeline that never
            // re-plumbs them, and presentation freezes at the seek target
            // while decode drains (local MSE rig, ms1.log).
            // Direction coherence (sec-win13): when the caller is the media
            // element the decision arrives pre-made against the spec position
            // truth — the same truth the script-side refeed decision used —
            // so reset and refeed can never pair incoherently. The
            // last-reported fallback below only serves non-element callers.
            let fwd_delta = match backward {
                Some(b) => {
                    if b { -1.0 } else { 1.0 }
                },
                None => time - self.mse_last_reported.get(),
            };
            // Forward-seek passthrough — ALL forward seeks, not just micro
            // (sec1zt565 analysis): the refeed architecture is vestigial in
            // the no-flush design. Forward content is either already in
            // flight downstream (seek within the appended window) or does not
            // exist yet and arrives through normal appends (seek beyond the
            // frontier) — in both cases re-feeding retained bytes only
            // injects overlapping already-consumed media. The startup
            // seek-to-position players fire at every init (youtube/twitch
            // resume logic) is forward and hit the destructive path at the
            // most fragile moment. Backward seeks keep the refeed path:
            // re-presenting discarded frames genuinely requires it.
            if fwd_delta >= 0.0 {
                // Supersede any in-flight backward-seek worker AND cancel any
                // active drain without bumping `push_generation` (forward
                // passthrough does not refeed, so in-flight appends must stay
                // valid and any late marker from an earlier backward seek must
                // not restore the superseded target).
                self.mse_seek_gen.fetch_add(1, Ordering::SeqCst);
                // Forward discontinuity reanchor: the inversion clock
                // advances only through presentation, so a forward jump
                // over content that was never appended (the live-edge
                // leap: position 0.6, target 1855, everything in between
                // simply does not exist in the pipeline) is impossible
                // to cross by playing — the clock wedges behind frames
                // whose media-time is correct but unreachable. Jumps
                // larger than any plausible catch-up must reanchor;
                // small ones ride the continuous path (presentation
                // carries the clock, and reanchoring micro-seeks is what
                // compounded the boot-dance inflation in the reverted
                // unconditional version). 10s is far beyond decode+
                // stash depth and far below any real live-edge gap.
                let pre_forward_clock_now = self.media_clock.lock().unwrap().now();
                {
                    let clock_now = pre_forward_clock_now;
                    let real_delta = time - clock_now;
                    if real_delta > 10.0 {
                        // Clamp to the decode frontier (+5s grace for the
                        // append-to-decode lag): targets beyond every
                        // frame the pipeline has ever produced are
                        // player.js speculation, and adopting them
                        // inflates position past real content — the
                        // rebase continuation then compounds the error
                        // into permanent starvation.
                        let frontier = self.mse_drain.frontier();
                        if frontier <= 0.0 {
                            // Nothing decoded yet — the target is pure
                            // player.js speculation with zero pipeline
                            // evidence behind it (gaptest2: the boot leap
                            // reanchored 0->184 blind and the clock never
                            // rejoined reality). Wait for frames; the
                            // ratchet engages once content exists.
                            self.mse_drain.cancel_drain();
                            return Ok(());
                        }
                        let clamped = time.min(frontier + 5.0);
                        // Clock monotonicity here too (sec-win25): the clamp
                        // can land BEHIND the running clock when the frontier
                        // is in a smaller namespace than the presentation
                        // positions — reanchoring then yanks the clock backward
                        // in one jump (measured: 296.76 -> 16.66 against
                        // frontier 11.7, the snap-back class). Time never runs
                        // backward outside explicit seeks; an inflated clock is
                        // self-correcting through the forward-leap refeed path,
                        // a backward-yanked one collapses into the priming
                        // namespace pause-fight.
                        if clamped > clock_now {
                            eprintln!(
                                "[mse] forward discontinuity reanchor {:.2} -> {:.2} (frontier {:.1})",
                                clock_now, clamped, frontier
                            );
                            self.media_clock.lock().unwrap().reanchor(clamped);
                        } else {
                            eprintln!(
                                "[mse] forward discontinuity reanchor SUPPRESSED backward {:.2} -> {:.2} (frontier {:.1})",
                                clock_now, clamped, frontier
                            );
                        }
                    }
                }
                // Passthrough preserves transport continuity, not permission
                // to present the skipped interval. Large forward seeks arm a
                // media-time discard threshold; sub-second corrections stay
                // continuous because those are routine live-player catch-up
                // nudges where holes are worse than the tiny drift.
                // Discard arming is determined by the clock before any
                // speculative discontinuity reanchor above. Otherwise a
                // reanchor directly to a near-frontier target can make the
                // seek look sub-second and re-admit the exact pre-target
                // frames the user asked to skip.
                let seek_delta = time - pre_forward_clock_now;
                if seek_delta > 0.5 {
                    self.mse_drain.pin_forward_seek_recovery(time);
                    self.mse_drain.set_forward_discard_until(time);
                    self.presenter_stash.frames.lock().unwrap().clear();
                    eprintln!(
                        "[mse] forward-seek discard armed target={:.3} delta={:.3}",
                        time, seek_delta
                    );
                }
                self.mse_drain.cancel_drain();
                eprintln!(
                    "[mse] forward-seek passthrough target={} delta={:.3} — no reset",
                    time, fwd_delta
                );
                return Ok(());
            }
            // Push-mode MSE pipelines cannot execute gst seeks (no byte-serving
            // upstream). Instead: flush downstream and recreate the track appsrcs
            // so the page's post-seek appends re-sequence the stream in-band —
            // the harness-validated design in FEATHER_MEMORY §1q/§1t.
            if let Some(PlayerSource::Mse(ref source)) = self.source {
                // Pipeline-reset design: decodebin3's stream reselection kills
                // re-fed streams in a live pipeline (sec1zt84 — zero frames at
                // sink, injection iteration exhausted). Cycling the playbin to
                // Ready and back makes ALL downstream state fresh — decodebin3
                // re-plumbs the resequenced stream exactly like initial
                // playback, the one path proven to work.
                //
                // The reset AND the state cycle run as one serialized unit on a
                // worker thread (sec1zt220): overlapping seeks — which real
                // sites fire routinely (resume-at-position, quality switches,
                // ad transitions) — must never interleave appsrc recreation
                // with another seek's in-flight state changes, or the pipeline
                // wedges mid-transition and the clock never restarts. The
                // worker must not run on the caller thread either:
                // set_state(Ready->Playing) can block indefinitely joining
                // streaming threads, and the caller is the script thread.
                // A worker that finds a newer seek queued while it waited for
                // the serial lock abandons its cycle: only the newest target
                // matters, and its worker performs the reset+cycle.
                let source = source.clone();
                let pipeline = self.player.pipeline();
                let restore = if self.paused.get() {
                    gstreamer::State::Paused
                } else {
                    gstreamer::State::Playing
                };
                let serial = self.mse_seek_serial.clone();
                let gen_counter = self.mse_seek_gen.clone();
                let source_reset_gen = self.mse_reset_gen.clone();
                let my_gen = gen_counter.fetch_add(1, Ordering::SeqCst) + 1;
                eprintln!("[mse] seek target={} gen={}", time, my_gen);
                if std::env::var("SERVO_MSE_NORESET").is_err() {
                    let cancel_drain = self.mse_drain.clone();
                    source.set_on_drain_marker_skipped(std::sync::Arc::new(move |skipped_gen| {
                        cancel_drain.on_marker_skipped(skipped_gen);
                    }));
                    let new_gen = source.advance_push_generation();
                    self.mse_drain.start_drain(new_gen, time);
                    self.presenter_stash.frames.lock().unwrap().clear();
                    std::thread::spawn(move || {
                        let _guard = serial.lock().unwrap();
                        if gen_counter.load(Ordering::SeqCst) != my_gen {
                            eprintln!("[mse] seek gen={} superseded, skipping cycle", my_gen);
                            return;
                        }
                        // Wait for any in-flight state transition — critically
                        // the initial startup preroll — to settle before
                        // resetting: recreating appsrcs mid-transition breaks
                        // decodebin3's plumbing and the restore never completes
                        // (boot freeze: sites that resume-at-position seek
                        // within milliseconds of pipeline creation, wedging
                        // playback at the seek target — sec1zt222). Bounded:
                        // a slow preroll must not deadlock the seek path.
                        let deadline = std::time::Instant::now() +
                            std::time::Duration::from_secs(5);
                        loop {
                            let (_, _current, pending) =
                                pipeline.state(gstreamer::ClockTime::ZERO);
                            if pending == gstreamer::State::VoidPending {
                                break;
                            }
                            if std::time::Instant::now() > deadline {
                                eprintln!("[mse] seek gen={} state settle timeout", my_gen);
                                break;
                            }
                            std::thread::sleep(std::time::Duration::from_millis(50));
                        }
                        if gen_counter.load(Ordering::SeqCst) != my_gen {
                            eprintln!("[mse] seek gen={} superseded after settle, skipping reset", my_gen);
                            return;
                        }
                        // Bump the reset generation exactly here: frames
                        // produced before this instant belong to the
                        // abandoned forward position and must not present
                        // after the rewind.
                        source_reset_gen.fetch_add(1, Ordering::SeqCst);
                        source.seek_reset(time, 0);
                        // No-cycle is the default (sec1zt537, twitch-verified):
                        // the Ready->restore cycle makes uridecodebin RE-INSTANTIATE
                        // the ServoMse source element mid-flight. Pushes in flight
                        // during the cycle fail Err(Flushing), the resequence flags
                        // marked pre-cycle die with the detached instance, and the
                        // re-fed stream never reaches the new instance's demuxer —
                        // measured on live twitch as a permanent wedge: 497 Flushing
                        // failures, zero injection firings, playback dead after the
                        // first seek storm. With the cycle skipped, the source
                        // instance survives, injection fires on the live pipeline,
                        // and playback flows through repeated live-edge seeks
                        // (zero Flushing errors). SERVO_MSE_CYCLE re-enables the
                        // old behavior for A/B verification.
                        if std::env::var("SERVO_MSE_CYCLE").is_ok() {
                            let r = pipeline.set_state(gstreamer::State::Ready);
                            eprintln!("[mse] seek pipeline->ready {:?}", r);
                            let r = pipeline.set_state(restore);
                            eprintln!("[mse] seek pipeline->restore {:?}", r);
                        } else {
                            eprintln!("[mse] seek no-cycle: resequencing in live pipeline");
                        }
                    });
                }
            }
            // Backward reset pacing reanchor (sec-win18c): the ONLY MSE seek
            // path that moves the clock. Refed content presents from the
            // target and must pace at normal speed — the clock starts there.
            self.media_clock.lock().unwrap().reanchor(time);
            self.mse_position_offset.set(time);
            self.mse_position_anchor.set(f64::NAN);
            return Ok(());
        }
        if let Some(ref metadata) = self.last_metadata
            && let Some(ref duration) = metadata.duration
            && duration < &time::Duration::new(time as u64, 0)
        {
            gstreamer::warning!(self.cat, obj = &self.player, "Trying to seek out of range");
            return Err(PlayerError::SeekOutOfRange);
        }

        let time = time * 1_000_000_000.;
        self.player
            .seek(gstreamer::ClockTime::from_nseconds(time as u64));
        Ok(())
    }

    pub fn set_volume(&mut self, volume: f64) -> Result<(), PlayerError> {
        if self.volume.get() == volume {
            return Ok(());
        }

        self.volume.set(volume);
        self.player.set_volume(volume);
        Ok(())
    }

    pub fn volume(&self) -> f64 {
        self.volume.get()
    }

    pub fn push_data(&mut self, data: Vec<u8>) -> Result<(), PlayerError> {
        if let Some(PlayerSource::Seekable(ref mut source)) = self.source {
            if self.enough_data.load(Ordering::Relaxed) {
                return Err(PlayerError::EnoughData);
            }
            return source
                .push_buffer(data)
                .map(|_| ())
                .map_err(|_| PlayerError::BufferPushFailed);
        }
        Err(PlayerError::BufferPushFailed)
    }

    pub fn push_data_track(
        &mut self,
        track: u64,
        total_tracks: u64,
        data: Vec<u8>,
    ) -> Result<(), PlayerError> {
        if let Some(PlayerSource::Mse(ref mut source)) = self.source {
            return source
                .push_buffer(track, total_tracks, data)
                .map(|_| ())
                .map_err(|_| PlayerError::BufferPushFailed);
        }
        self.push_data(data)
    }

    pub fn resequence_track(&mut self, track: u64) -> Result<(), PlayerError> {
        if let Some(PlayerSource::Mse(ref source)) = self.source {
            eprintln!("[mse] player resequence track={} — source present", track);
            source.resequence_track(track);
        } else {
            eprintln!("[mse] player resequence track={} — NO MSE SOURCE", track);
        }
        Ok(())
    }

    pub fn set_src(&mut self, source: PlayerSource) {
        self.source = Some(source);
    }

    pub fn buffered(&self) -> Vec<Range<f64>> {
        let mut buffered_ranges = vec![];

        let Some(duration) = self
            .last_metadata
            .as_ref()
            .and_then(|metadata| metadata.duration)
        else {
            return buffered_ranges;
        };

        let pipeline = self.player.pipeline();
        let mut buffering = gstreamer::query::Buffering::new(gstreamer::Format::Percent);
        if pipeline.query(&mut buffering) {
            let ranges = buffering.ranges();
            for (start, end) in ranges {
                let start = (if let gstreamer::GenericFormattedValue::Percent(start) = start {
                    start.unwrap()
                } else {
                    gstreamer::format::Percent::from_percent(0)
                } / gstreamer::format::Percent::MAX) as f64
                    * duration.as_secs_f64();
                let end = (if let gstreamer::GenericFormattedValue::Percent(end) = end {
                    end.unwrap()
                } else {
                    gstreamer::format::Percent::from_percent(0)
                } / gstreamer::format::Percent::MAX) as f64
                    * duration.as_secs_f64();
                buffered_ranges.push(Range { start, end });
            }
        }

        buffered_ranges
    }

    pub fn seekable(&self) -> Vec<Range<f64>> {
        // if the servosrc is seekable, we should return the duration of the media
        if let Some(metadata) = self.last_metadata.as_ref()
            && metadata.is_seekable
            && let Some(duration) = metadata.duration
        {
            return vec![Range {
                start: 0.0,
                end: duration.as_secs_f64(),
            }];
        }

        // if the servosrc is not seekable, we should return the buffered range
        self.buffered()
    }

    fn set_stream(&mut self, stream: &MediaStreamId, only_stream: bool) -> Result<(), PlayerError> {
        debug_assert!(self.stream_type == StreamType::Stream);
        let Some(PlayerSource::Stream(ref source)) = self.source else {
            return Err(PlayerError::SetStreamFailed);
        };

        let stream = get_stream(stream).expect("Media streams registry does not contain such ID");
        let mut stream = stream.lock().unwrap();
        let Some(stream) = stream.as_mut_any().downcast_mut::<GStreamerMediaStream>() else {
            return Err(PlayerError::SetStreamFailed);
        };

        let playbin = self
            .player
            .pipeline()
            .dynamic_cast::<gstreamer::Pipeline>()
            .unwrap();
        let clock = gstreamer::SystemClock::obtain();
        playbin.set_base_time(*BACKEND_BASE_TIME);
        playbin.set_start_time(gstreamer::ClockTime::NONE);
        playbin.use_clock(Some(&clock));
        source
            .set_stream(stream, only_stream)
            .map_err(|_| PlayerError::SetStreamFailed)
    }

    fn set_audio_track(&mut self, stream_index: i32, enabled: bool) -> Result<(), PlayerError> {
        self.player
            .set_audio_track(stream_index)
            .map_err(|_| PlayerError::SetTrackFailed)?;
        self.player.set_audio_track_enabled(enabled);
        Ok(())
    }

    fn set_video_track(&mut self, stream_index: i32, enabled: bool) -> Result<(), PlayerError> {
        self.player
            .set_video_track(stream_index)
            .map_err(|_| PlayerError::SetTrackFailed)?;
        self.player.set_video_track_enabled(enabled);
        Ok(())
    }
}

macro_rules! notify(
    ($observer:expr_2021, $event:expr_2021) => {
        $observer.lock().unwrap().send($event)
    };
);

struct SeekChannel {
    sender: SeekLock,
    recv: GenericReceiver<SeekLockMsg>,
}

impl SeekChannel {
    fn new() -> Self {
        let (sender, recv) =
            generic_channel::channel::<SeekLockMsg>().expect("Couldn't create IPC channel");
        Self {
            sender: SeekLock {
                lock_channel: sender,
            },
            recv,
        }
    }

    fn sender(&self) -> SeekLock {
        self.sender.clone()
    }

    fn _await(&self) -> Option<SeekLockMsg> {
        // Bounded wait: the streaming thread must never wedge forever waiting
        // for the script side to service the seek (unbounded-IPC wedge class).
        // On timeout the seek is reported as failed and playback continues
        // with whatever data the pipeline already holds.
        self.recv
            .try_recv_timeout(std::time::Duration::from_secs(5))
            .ok()
    }
}

#[derive(MallocSizeOf)]
pub struct GStreamerPlayer {
    /// The player unique ID.
    id: usize,
    /// The ID of the client context this player belongs to.
    context_id: ClientContextId,
    /// Channel to communicate with the owner GStreamerBackend instance.
    #[conditional_malloc_size_of]
    backend_chan: Arc<Mutex<Sender<BackendMsg>>>,
    #[conditional_malloc_size_of]
    inner: RefCell<Option<Arc<Mutex<PlayerInner>>>>,
    #[conditional_malloc_size_of]
    observer: Arc<Mutex<GenericCallback<PlayerEvent>>>,
    #[ignore_malloc_size_of = "External Type"]
    audio_renderer: Option<Arc<Mutex<dyn AudioRenderer>>>,
    #[ignore_malloc_size_of = "External Type"]
    video_renderer: Option<Arc<Mutex<dyn VideoFrameRenderer>>>,
    /// Indicates whether the setup was succesfully performed and
    /// we are ready to consume a/v data.
    #[conditional_malloc_size_of]
    is_ready: Arc<Once>,
    /// Indicates whether the type of media stream to be played is a live stream.
    stream_type: StreamType,
    /// Decorator used to setup the video sink and process the produced frames.
    #[conditional_malloc_size_of]
    render: Arc<Mutex<GStreamerRender>>,
    /// Whether to enable download buffering. This is only enabled heuristically for some media,
    /// because it causes issues in certain situations. See <https://github.com/servo/servo/issues/23241>.
    download_buffering_enabled: AtomicBool,
}

/// Recursively disarm queue2's use-buffering in a bin, now and for elements
/// added later. uridecodebin creates queue2 lazily deep inside the pipeline,
/// so a one-shot walk is not enough — hooks propagate into child bins as
/// they appear.
fn arm_queue2_buffering_suppression(bin: &gstreamer::Bin) {
    fn suppress(element: &gstreamer::Element) {
        let is_queue2 = element
            .factory()
            .map(|factory| factory.name() == "queue2")
            .unwrap_or(false);
        if is_queue2 {
            element.set_property("use-buffering", false);
        }
    }
    for element in bin.iterate_recurse().into_iter().flatten() {
        suppress(&element);
    }
    bin.connect_element_added(move |_bin, element| {
        suppress(element);
        if let Some(child_bin) = element.downcast_ref::<gstreamer::Bin>() {
            arm_queue2_buffering_suppression(child_bin);
        }
    });
}

/// Recursively cap decoded-frame queue depth in a bin, now and for elements
/// added later. multiqueue buffers decoded video ahead of the presentation
/// clock; its default depth (~1s plus decoder lookahead) pins ~50 frames of
/// uncompressed video per active pipeline — measured ~140-175MB extra for
/// 1080p vs the few-frame presentation requirement. Presentation is
/// clock-driven and the appsink already backpressures decode, so deep
/// upstream buffering is pure waste on any machine fast enough to play the
/// video at all. 500ms matches what a machine that can barely keep up needs.
fn arm_decode_output_queue_cap(bin: &gstreamer::Bin) {
    fn cap(element: &gstreamer::Element) {
        let is_multiqueue = element
            .factory()
            .map(|factory| factory.name() == "multiqueue")
            .unwrap_or(false);
        if is_multiqueue {
            element.set_property("max-size-time", 500_000_000u64);
            // Time-based caps are resolution-proportional in bytes: 500ms of
            // decoded NV12 is ~8MB at 360p but ~46MB at 1080p30 per stream.
            // Bound the frame COUNT instead — jitter slack is what the queue
            // exists for, and 3 frames (~100ms at 30fps) absorbs decode jitter
            // with margin on any machine that presents realtime at all, while
            // the presentation path downstream already holds ~6 frames of
            // lookahead (measured liveframes=6). The byte cap stays at the
            // 10MB default: a single oversized frame always passes a gst
            // queue regardless of caps, so there is no deadlock risk at 4K.
            element.set_property("max-size-buffers", 3u32);
        }
        // Plain queue elements inside decodebin3/uridecodebin buffer decoded
        // frames too, and were never touched by the multiqueue caps: their
        // defaults are 200 buffers / 1s / 10MB, so each one pinned up to 10MB
        // of decoded video per stream — with several per pipeline the mass
        // adds up to tens of MB per video. Same 3-frame jitter-slack logic.
        let is_plain_queue = element
            .factory()
            .map(|factory| factory.name() == "queue")
            .unwrap_or(false);
        if is_plain_queue {
            element.set_property("max-size-buffers", 3u32);
            element.set_property("max-size-time", 300_000_000u64);
        }
        let is_avdec = element
            .factory()
            .map(|factory| factory.name().starts_with("avdec_"))
            .unwrap_or(false);
        if is_avdec && element.find_property("max-threads").is_some() {
            // ffmpeg frame-threaded decode retains multiple frames per decode
            // thread inside the decoder; with auto threading on many-core
            // machines that is tens of uncompressed frames — measured ~78MB
            // for 1080p playback on an 8-core machine. Two decode threads
            // sustain realtime h264 decode with large margin on any machine
            // that can present the video at all; deeper threading buys speed
            // headroom nobody needs at the cost of permanent resident memory.
            element.set_property("max-threads", 2i32);
        }
    }
    for element in bin.iterate_recurse().into_iter().flatten() {
        cap(&element);
    }
    bin.connect_element_added(move |_bin, element| {
        cap(element);
        if let Some(child_bin) = element.downcast_ref::<gstreamer::Bin>() {
            arm_decode_output_queue_cap(child_bin);
        }
    });
}

/// downloadbuffer keeps the download in the user cache directory and it will
/// make the whole pipeline fail if it can't be accessed.
fn ensure_download_directory() -> bool {
    let cache_dir = glib::user_cache_dir();
    match std::fs::create_dir_all(&cache_dir) {
        Ok(()) => true,
        Err(error) => {
            gstreamer::warning!(
                gstreamer::DebugCategory::get("servoplayer").unwrap(),
                "Can't use cache dir {:?} ({}), won't be able to use progressive download",
                cache_dir,
                error
            );
            false
        },
    }
}

static LEAKED_PLAYERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Live-player census for real-hardware diagnostics: incremented at creation,
/// decremented when the drop path runs. If live keeps climbing across page
/// navigations on a long session, zombie players are accumulating — the
/// GPU/CPU starvation class behind the interaction-death reports. Logged as
/// plaintext so a user drive produces direct evidence.
static LIVE_PLAYERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
static TOTAL_PLAYERS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Dragons-hit players awaiting disposal: the refs that blocked safe dispose
/// at drop time are transient (in-flight bus messages / signal emissions) and
/// drain within milliseconds-to-seconds. Instead of leaking permanently, the
/// reaper re-runs the EXACT same refcount check later; once only the queue's
/// own references remain (inner strong count 1, glib ref count 1) disposal is
/// exactly as safe as the original drop-time dispose. Fixes the permanent
/// per-video retention measured at ~140MB per navigate-away (sec1zt86).
struct PendingDispose {
    player: gstreamer_play::Play,
    queued_at: std::time::Instant,
}

static PENDING_DISPOSE: std::sync::LazyLock<Mutex<Vec<PendingDispose>>> =
    std::sync::LazyLock::new(|| Mutex::new(Vec::new()));
static REAPER_SPAWNED: std::sync::Once = std::sync::Once::new();

fn queue_deferred_dispose(player: gstreamer_play::Play) {
    PENDING_DISPOSE.lock().unwrap().push(PendingDispose {
        player,
        queued_at: std::time::Instant::now(),
    });
    REAPER_SPAWNED.call_once(|| {
        std::thread::Builder::new()
            .name("gst-dispose-reaper".to_string())
            .spawn(|| loop {
                std::thread::sleep(std::time::Duration::from_secs(2));
                let mut pending = PENDING_DISPOSE.lock().unwrap();
                let mut still_pending = Vec::new();
                for entry in pending.drain(..) {
                    let play_refs = entry.player.ref_count();
                    // count 1 means only the queue's own clone references the
                    // object — the exact drop-time invariant, shifted by the
                    // queue's reference.
                    if play_refs == 1 {
                        eprintln!("[playerleak] deferred dispose firing after {:?}",
                            entry.queued_at.elapsed());
                        // The only remaining reference is the queue entry
                        // itself. Dropping it lets GObject run its natural
                        // finalization sequence exactly once. Calling
                        // run_dispose() manually here first is not equivalent
                        // to drop-time disposal: stop() has already torn down
                        // the pipeline/bus, and the extra dispose can touch
                        // that stale bus pointer (observed as a
                        // gst_bus_set_flushing GST_IS_BUS critical).
                        drop(entry.player);
                    } else {
                        still_pending.push(entry);
                    }
                }
                *pending = still_pending;
            })
            .expect("could not spawn gst dispose reaper");
    });
}

impl GStreamerPlayer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        id: usize,
        context_id: &ClientContextId,
        backend_chan: Arc<Mutex<Sender<BackendMsg>>>,
        stream_type: StreamType,
        observer: GenericCallback<PlayerEvent>,
        video_renderer: Option<Arc<Mutex<dyn VideoFrameRenderer>>>,
        audio_renderer: Option<Arc<Mutex<dyn AudioRenderer>>>,
        gl_context: Box<dyn PlayerGLContext>,
    ) -> GStreamerPlayer {
        let _ = gstreamer::DebugCategory::new(
            "servoplayer",
            gstreamer::DebugColorFlags::empty(),
            Some("Servo player"),
        );

        let live = LIVE_PLAYERS.fetch_add(1, Ordering::Relaxed) + 1;
        let total = TOTAL_PLAYERS.fetch_add(1, Ordering::Relaxed) + 1;
        eprintln!("[playercensus] + id={id} live={live} total={total}");

        Self {
            id,
            context_id: *context_id,
            backend_chan,
            inner: RefCell::new(None),
            observer: Arc::new(Mutex::new(observer)),
            audio_renderer,
            video_renderer,
            is_ready: Arc::new(Once::new()),
            stream_type,
            render: Arc::new(Mutex::new(GStreamerRender::new(gl_context))),
            download_buffering_enabled: AtomicBool::new(false),
        }
    }

    fn setup(&self) -> Result<(), PlayerError> {
        if self.inner.borrow().is_some() {
            return Ok(());
        }

        // Check that we actually have and can load the elements that we need to
        // make this work.
        for element in ["playbin3", "decodebin3", "queue"] {
            let is_loadable = gstreamer::ElementFactory::find(element)
                .is_some_and(|factory| factory.load().is_ok());
            if !is_loadable {
                return Err(PlayerError::Backend(format!(
                    "Missing dependency: {}",
                    element
                )));
            }
        }

        let media_clock: Arc<Mutex<MediaClock>> = Arc::new(Mutex::new(MediaClock::new()));
        let mse_drain: Arc<MseDrainState> = Arc::new(MseDrainState::new());
        let shared_presenter_stash: Arc<PresenterStash> = Arc::new(PresenterStash {
            frames: Mutex::new(std::collections::VecDeque::new()),
            not_empty: std::sync::Condvar::new(),
            not_full: std::sync::Condvar::new(),
            eos_pending: AtomicBool::new(false),
        });
        let player = gstreamer_play::Play::default();
        let signal_adapter = gstreamer_play::PlaySignalAdapter::new_sync_emit(&player);
        let pipeline = player.pipeline();

        // Same-device injection (windows zero-copy, P0-3): gstreamer's
        // d3d11 elements post a NeedContext request for
        // "gst.d3d11.device.handle" before opening their own device.
        // Answering it with ANGLE's device (wrapped as a GstD3D11Device)
        // makes the decoder allocate its output textures on ANGLE's own
        // ID3D11Device — the ONLY allocation pattern ANGLE's import
        // validation accepts ("Texture's device does not match"
        // hard-reject otherwise). Set on the pipeline so every d3d11
        // element in the graph shares the one device.
        #[cfg(target_os = "windows")]
        {
            let render_for_injection = self.render.clone();
            let pipeline_for_injection = pipeline.downgrade();
            if let Some(bus) = pipeline.bus() {
                bus.set_sync_handler(move |_bus, msg| {
                    use gstreamer::prelude::*;
                    if let gstreamer::MessageView::NeedContext(_) = msg.view() {
                        let mut ctx_type: *const std::ffi::c_char = std::ptr::null();
                        unsafe {
                            gstreamer_sys::gst_message_parse_context_type(
                                msg.as_ptr() as *mut _,
                                &mut ctx_type,
                            )
                        };
                        let want = std::ffi::CString::new("gst.d3d11.device.handle").unwrap();
                        if !ctx_type.is_null() &&
                            unsafe { std::ffi::CStr::from_ptr(ctx_type) } == want.as_c_str()
                        {
                            let built = render_for_injection
                                .lock()
                                .unwrap()
                                .build_d3d11_injection_context();
                            if let Some(raw_ctx) = built {
                                // Ownership: from_glib_full takes the
                                // reference the builder handed us;
                                // set_context refs it internally.
                                let ctx: gstreamer::Context =
                                    unsafe { glib::translate::from_glib_full(raw_ctx as *mut _) };
                                if let Some(p) = pipeline_for_injection.upgrade() {
                                    use gstreamer::prelude::GstObjectExt as _;
                                    p.set_context(&ctx);
                                    static INJ_LOGGED: std::sync::atomic::AtomicBool =
                                        std::sync::atomic::AtomicBool::new(false);
                                    if !INJ_LOGGED.swap(true, std::sync::atomic::Ordering::Relaxed) {
                                        eprintln!("[video-import] injection: answered NeedContext — d3d11 decoders share ANGLE's device");
                                    }
                                }
                            }
                        }
                    }
                    gstreamer::BusSyncReply::Pass
                });
            }
        }

        // queue2's buffering messages drive gst-side pause-on-low-buffer
        // machinery that is structurally incompatible with servo's
        // demand-driven feed: once the pipeline pauses, queue2 cannot
        // refill (consumption pulls the feed), the level never recovers,
        // and playback wedges permanently even with bytes available.
        // Servo's own need-data/enough-data backpressure already performs
        // buffer management for progressive streams, so the gst-level
        // machinery is redundant as well as harmful here.
        if self.stream_type == StreamType::Seekable {
            if let Some(bin) = pipeline.downcast_ref::<gstreamer::Bin>() {
                arm_queue2_buffering_suppression(bin);
            }
        }

        // Cap decoded-frame queue depth regardless of stream type: the memory
        // cost scales with frames-buffered and presentation never needs more
        // than a fraction of a second of decode-ahead.
        if let Some(bin) = pipeline.downcast_ref::<gstreamer::Bin>() {
            arm_decode_output_queue_cap(bin);
        }

        // FIXME(#43421): The progressive downloading breaks playback on Android.
        if !cfg!(target_os = "android")
            && self.download_buffering_enabled.load(Ordering::Relaxed)
            && ensure_download_directory()
        {
            // Set player to perform progressive downloading. This will make the
            // player store the downloaded media in a local temporary file for
            // faster playback of already-downloaded chunks.
            let flags = pipeline.property_value("flags");
            let flags_class = match glib::FlagsClass::with_type(flags.type_()) {
                Some(flags) => flags,
                None => {
                    return Err(PlayerError::Backend(
                        "FlagsClass creation failed".to_owned(),
                    ));
                },
            };
            let flags_class = match flags_class.builder_with_value(flags) {
                Some(class) => class,
                None => {
                    return Err(PlayerError::Backend(
                        "FlagsClass creation failed".to_owned(),
                    ));
                },
            };
            let Some(flags) = flags_class.set_by_nick("download").build() else {
                return Err(PlayerError::Backend(
                    "FlagsClass creation failed".to_owned(),
                ));
            };
            pipeline.set_property_from_value("flags", &flags);
        }

        // Native A/B experiment only: never change MSE or live-stream policy.
        let buffer_size = if self.stream_type == StreamType::Seekable {
            let configured = std::env::var("FEATHER_PROGRESSIVE_BUFFER_MIB").ok();
            progressive_buffer_size(configured.as_deref())
        } else {
            MAX_BUFFER_SIZE
        };
        pipeline.set_property("buffer-size", buffer_size);

        // Set player position interval update to 0.5 seconds.
        let mut config = player.config();
        config.set_position_update_interval(500u32);
        player
            .set_config(config)
            .map_err(|e| PlayerError::Backend(e.to_string()))?;

        // The audio sink must exist even when there is no audio renderer
        // (e.g. no audio hardware): without any consumer the audio stream
        // backpressures the whole pipeline and video playback freezes.
        // With no renderer we install the same appsink but drain-and-drop.
        {
            let audio_sink =
                gstreamer::ElementFactory::make("appsink")
                    .build()
                    .map_err(|error| {
                        PlayerError::Backend(format!("appsink creation failed: {error:?}"))
                    })?;

            pipeline.set_property("audio-sink", &audio_sink);

            let audio_sink = audio_sink.dynamic_cast::<gstreamer_app::AppSink>().unwrap();

            // Clock-sync scoping for audio mirrors the video sink: MSE is
            // app-fed, so clock-sync in the sink is redundant and harmful.
            // Progressive is stream-fed: with sync=false the audio branch
            // free-runs at decode speed, the demuxer drains the download
            // buffer far faster than realtime, the buffering level never
            // recovers to full, and the buffering-driven pause machinery
            // wedges the pipeline in PAUSED — clock frozen at zero, video
            // stuck on its preroll frame (measured: playbin regresses
            // PLAYING->PAUSED ~100ms after starting on audio+video mp4,
            // correlating with a drop to 0% buffering that never recovers;
            // video-only files play cleanly).
            if self.stream_type == StreamType::MediaSource {
                audio_sink.set_sync(false);
            }

            let weak_audio_renderer = self
                .audio_renderer
                .as_ref()
                .map(|renderer| Arc::downgrade(renderer));

            let audio_output: Arc<Mutex<Option<AudioOutputPipeline>>> =
                Arc::new(Mutex::new(None));
            let audio_clock = media_clock.clone();
            let audio_drain = mse_drain.clone();

            if let Some(sinkpad) = audio_sink.static_pad("sink") {
                let probe_drain = mse_drain.clone();
                sinkpad.add_probe(gstreamer::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                    if let Some(gstreamer::PadProbeData::Event(ref ev)) = info.data &&
                        let gstreamer::EventView::CustomDownstream(cd) = ev.view() &&
                        let Some(s) = cd.structure() &&
                        s.name() == "servo-mse-gen" &&
                        let Ok(generation) = s.get::<u64>("gen")
                    {
                        probe_drain.on_audio_marker(generation);
                    }
                    gstreamer::PadProbeReturn::Ok
                });
            }

            audio_sink.set_callbacks(
                gstreamer_app::AppSinkCallbacks::builder()
                    .new_preroll(|_| Ok(gstreamer::FlowSuccess::Ok))
                    .new_sample(move |audio_sink| {
                        let sample = audio_sink
                            .pull_sample()
                            .map_err(|_| gstreamer::FlowError::Eos)?;
                        if audio_drain.is_audio_draining() {
                            return Ok(gstreamer::FlowSuccess::Ok);
                        }
                        let audio_media_time = sample
                            .buffer()
                            .and_then(|b| b.pts())
                            .map(|t| t.nseconds() as f64 / 1_000_000_000.0 - audio_drain.stream_shift());
                        if let Some(media_time) = audio_media_time &&
                            audio_drain.should_discard_forward_passthrough(media_time)
                        {
                            static ADROP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                            let n = ADROP.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                            if n < 4 || n % 100 == 0 {
                                eprintln!("[mse] forward-seek audio drop n={} media_time={:.3}", n, media_time);
                            }
                            return Ok(gstreamer::FlowSuccess::Ok);
                        }
                        if let Some(media_time) = audio_media_time &&
                            let Some(target) = audio_drain.consume_forward_passthrough_anchor(media_time)
                        {
                            eprintln!(
                                "[mse] forward-seek clock anchored target={:.3} first_media_time={:.3}",
                                target, media_time
                            );
                            audio_clock.lock().unwrap().reanchor(target);
                        }
                        if let Some(pts_ns) = sample
                            .buffer()
                            .and_then(|b| b.pts())
                            .map(|t| t.nseconds()) &&
                            audio_drain.duplicate_or_record_audio_pts(pts_ns)
                        {
                            return Ok(gstreamer::FlowSuccess::Ok);
                        }
                        static AN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                        let ac = AN.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if ac % 100 == 0 || ac < 3 {
                            eprintln!("[mse] audio sample n={} pts={:?}", ac, sample.buffer().map(|b| b.pts()));
                        }

                        let Some(ref weak_audio_renderer) = weak_audio_renderer else {
                            // No page-provided audio renderer (the ordinary
                            // case — the trait is only populated through the
                            // WebAudio node path): render to the system audio
                            // device through the default output pipeline
                            // instead of drain-and-dropping every frame.
                            // Audio consumption coupling: hold frames that
                            // race ahead of the media clock. Without this the
                            // audio branch decodes unthrottled (measured on
                            // live twitch: audio pts 85s while the clock sat
                            // at 60s), and since output stamping is
                            // clock-truthful, every raced frame is scheduled
                            // minutes into the future — audible result:
                            // total silence while decode "flows". Holding
                            // here backpressures audio decode exactly like
                            // the video presenter's stash does; both branches
                            // then pace off the one clock, which is what A/V
                            // sync means. Generous teardown cap as with video.
                            if let Some(pts) = sample
                                .buffer()
                                .and_then(|b| b.pts())
                                .map(|t| t.nseconds() as f64 / 1_000_000_000.0)
                            {
                                audio_clock.lock().unwrap().anchor_first_frame(pts);
                                let mut waited_ms = 0u64;
                                loop {
                                    if audio_drain.is_audio_draining() {
                                        return Ok(gstreamer::FlowSuccess::Ok);
                                    }
                                    let now = audio_clock.lock().unwrap().now();
                                    let shift = audio_drain.stream_shift();
                                    if pts - shift - now <= 0.5 {
                                        break;
                                    }
                                    if waited_ms >= 30_000 {
                                        break;
                                    }
                                    // sec-spec-comp-3: sleep exactly the
                                    // remaining media-time delta (capped)
                                    // instead of a fixed 10 ms poll — one
                                    // wake when the frame comes due rather
                                    // than 100/sec for the whole hold.
                                    let remaining = pts - shift - now - 0.5;
                                    let step = if remaining > 0.05 {
                                        50
                                    } else if remaining > 0.0 {
                                        (remaining * 1000.0).ceil() as u64 + 1
                                    } else {
                                        break;
                                    };
                                    std::thread::sleep(std::time::Duration::from_millis(step));
                                    waited_ms += step;
                                }
                            }
                            // The pacing hold can wait across a seek. Re-test
                            // the forward discard window before audible output:
                            // a frame that passed the earlier check just before
                            // seek arming must not leak into the post-seek
                            // output as tape-fast-forward audio.
                            if let Some(media_time) = audio_media_time {
                                if audio_drain.should_discard_forward_passthrough(media_time) {
                                    eprintln!(
                                        "[mse] forward-seek audio drop-late media_time={:.3}",
                                        media_time
                                    );
                                    return Ok(gstreamer::FlowSuccess::Ok);
                                }
                                if let Some(target) =
                                    audio_drain.consume_forward_passthrough_anchor(media_time)
                                {
                                    eprintln!(
                                        "[mse] forward-seek clock anchored target={:.3} first_media_time={:.3}",
                                        target, media_time
                                    );
                                    audio_clock.lock().unwrap().reanchor(target);
                                }
                            }
                            if let Some(caps) = sample.caps() {
                                let mut output = audio_output.lock().unwrap();
                                if output.as_ref().is_none_or(|o| o.caps.as_ref() != caps || o.broken) {
                                    *output = AudioOutputPipeline::create(caps, Some(audio_clock.clone()));
                                    if let Some(ref output) = *output {
                                        audio_drain.register_audio_output_appsrc(output.appsrc.clone());
                                    }
                                }
                                if let Some(ref mut output) = *output &&
                                    let Some(buffer) = sample.buffer()
                                {
                                    output.push(buffer, audio_drain.stream_shift());
                                }
                            }
                            return Ok(gstreamer::FlowSuccess::Ok);
                        };

                        let buffer = sample.buffer_owned().ok_or(gstreamer::FlowError::Error)?;
                        let audio_info = sample
                            .caps()
                            .and_then(|caps| gstreamer_audio::AudioInfo::from_caps(caps).ok())
                            .ok_or(gstreamer::FlowError::Error)?;
                        let positions =
                            audio_info.positions().ok_or(gstreamer::FlowError::Error)?;

                        let Some(audio_renderer) = weak_audio_renderer.upgrade() else {
                            return Ok(gstreamer::FlowSuccess::Ok);
                        };

                        for position in positions.iter() {
                            let buffer = buffer.clone();
                            let map = match buffer.into_mapped_buffer_readable() {
                                Ok(map) => map,
                                _ => {
                                    return Err(gstreamer::FlowError::Error);
                                },
                            };
                            let chunk = Box::new(GStreamerAudioChunk(map));
                            let channel = position.to_mask() as u32;

                            audio_renderer.lock().unwrap().render(chunk, channel);
                        }
                        Ok(gstreamer::FlowSuccess::Ok)
                    })
                    .build(),
            );
        }

        let video_sink = self
            .render
            .lock()
            .unwrap()
            .setup_video_sink(&pipeline, self.stream_type == StreamType::MediaSource)?;

        // There's a known bug in gstreamer that may cause a wrong transition
        // to the ready state while setting the uri property:
        // https://cgit.freedesktop.org/gstreamer/gst-plugins-bad/commit/?id=afbbc3a97ec391c6a582f3c746965fdc3eb3e1f3
        // This may affect things like setting the config, so until the bug is
        // fixed, make sure that state dependent code happens before this line.
        // The estimated version for the fix is 1.14.5 / 1.15.1.
        // https://github.com/servo/servo/issues/22010#issuecomment-432599657
        let uri = match self.stream_type {
            StreamType::Stream => {
                register_servo_media_stream_src().map_err(|error| {
                    PlayerError::Backend(format!(
                        "servomediastreamsrc registration error: {error:?}"
                    ))
                })?;
                "mediastream://".to_value()
            },
            StreamType::Seekable => {
                register_servo_src().map_err(|error| {
                    PlayerError::Backend(format!("servosrc registration error: {error:?}"))
                })?;
                "servosrc://".to_value()
            },
            StreamType::MediaSource => {
                register_servo_mse().map_err(|error| {
                    PlayerError::Backend(format!("servomse registration error: {error:?}"))
                })?;
                "servomse://".to_value()
            },
        };
        player.set_property("uri", &uri);

        // No video_renderers no video
        if self.video_renderer.is_none() {
            player.set_video_track_enabled(false);
        }

        *self.inner.borrow_mut() = Some(Arc::new(Mutex::new(PlayerInner {
            player,
            signal_adapter: signal_adapter.clone(),
            source: None,
            video_sink,
            input_size: 0,
            seekable: true,
            play_state: gstreamer_play::PlayState::Stopped,
            paused: Cell::new(DEFAULT_PAUSED),
            can_resume: Cell::new(DEFAULT_CAN_RESUME),
            playback_rate: Cell::new(DEFAULT_PLAYBACK_RATE),
            muted: Cell::new(DEFAULT_MUTED),
            volume: Cell::new(DEFAULT_VOLUME),
            stream_type: self.stream_type,
            last_metadata: None,
            cat: gstreamer::DebugCategory::get("servoplayer").unwrap(),
            enough_data: Arc::new(AtomicBool::new(false)),
            seek_lock: None,
            mse_position_offset: Cell::new(0.0),
            mse_stream_shift: Cell::new(0.0),
            mse_last_reported: Cell::new(0.0),
            last_pos_signal: Cell::new(std::time::Instant::now()),
            mse_present_pos: Cell::new(f64::NAN),
            mse_position_anchor: Cell::new(f64::NAN),
            mse_seek_serial: Arc::new(Mutex::new(())),
            mse_seek_gen: Arc::new(AtomicU64::new(0)),
            mse_shift_atomic: Arc::new(AtomicU64::new(0)),
            mse_reset_gen: Arc::new(AtomicU64::new(0)),
            wd_last_replay: Cell::new(None),
            media_clock: media_clock.clone(),
            mse_drain: mse_drain.clone(),
            presenter_stash: shared_presenter_stash.clone(),
        })));

        // Periodic pause watchdog + state probe. The position-updated signal
        // cannot host this: it stops firing exactly when playback wedges
        // (position frozen), so a watchdog there never runs in the failure
        // case it exists for. The wedge signature: progressive playback dies
        // seconds in, sinks parked in wait_preroll, servo's bookkeeping still
        // says playing so nothing ever re-issues play().
        {
            let weak_inner_wd = {
                let borrow = self.inner.borrow();
                Arc::downgrade(borrow.as_ref().unwrap())
            };
            let observer_wd = self.observer.clone();
            std::thread::Builder::new()
                .name("media-pause-watchdog".into())
                .spawn(move || {
                    let mut last_replay = std::time::Instant::now() - std::time::Duration::from_secs(10);
                    let mut last_state = gstreamer::State::Null;
                    let mut paused_while_playing_ticks = 0u32;
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(1000));
                        let Some(inner) = weak_inner_wd.upgrade() else {
                            break;
                        };
                        let Ok(inner) = inner.try_lock() else {
                            continue;
                        };
                        if inner.stream_type != StreamType::Seekable {
                            continue;
                        }
                        let state = inner.player.pipeline().current_state();
                        if state != last_state {
                            eprintln!(
                                "[player] watchdog probe: pipeline state={:?} paused={}",
                                state,
                                inner.paused.get()
                            );
                            last_state = state;
                        }
                        // The pause→playing transition is asynchronous: for a
                        // second or two after a legitimate resume the pipeline
                        // still reports Paused while servo bookkeeping already
                        // says playing. Firing on first sight misread exactly
                        // that window as a wedge and re-issued play() — which
                        // restarted the pipeline and RESET POSITION TO ZERO
                        // ~1.5 s after every user resume (measured on the
                        // pause/freeze/resume harness: position 3.94 → 0.00).
                        // The genuine wedge persists indefinitely, so require
                        // three consecutive offending probes (~3 s) — the real
                        // fix is delayed by seconds, the false positive dies.
                        if state == gstreamer::State::Paused && !inner.paused.get() {
                            paused_while_playing_ticks += 1;
                        } else {
                            paused_while_playing_ticks = 0;
                        }
                        if paused_while_playing_ticks >= 3 &&
                            last_replay.elapsed().as_millis() > 1500
                        {
                            last_replay = std::time::Instant::now();
                            paused_while_playing_ticks = 0;
                            eprintln!("[player] pause watchdog: pipeline PAUSED while playing — re-issuing play()");
                            inner.player.play();
                        }
                        // Position poller: gstplay's position-update signal
                        // emission dies permanently when the pipeline hits
                        // terminal EOS — playback can resume (the watchdog
                        // above re-issues play, frames decode and present in a
                        // correct loop) yet not one further signal ever fires,
                        // so the element's currentTime pins at zero forever on
                        // every looping progressive video (measured on an 8s
                        // faststart mp4: signals climb 0.5→8.0 through the
                        // first iteration, then nothing). When the signal has
                        // been silent for longer than its emission cadence
                        // while playback should be advancing, query the
                        // pipeline directly and report that — for seekable
                        // progressive streams the raw pipeline position is the
                        // honest media time (gst rebase-segments handle seeks;
                        // none of the MSE continuation machinery applies).
                        if !inner.paused.get() &&
                            inner.last_pos_signal.get().elapsed().as_millis() > 1600
                        {
                            if let Some(position) = inner
                                .player
                                .pipeline()
                                .query_position::<gstreamer::ClockTime>()
                                .map(|p| p.seconds_f64())
                            {
                                let _ = notify!(observer_wd, PlayerEvent::PositionChanged(position));
                            }
                        }
                    }
                })
                .ok();
        }

        let inner = self.inner.borrow();
        let inner = inner.as_ref().unwrap();
        let weak_inner = Arc::downgrade(inner);
        let observer = self.observer.clone();
        let eos_stash = shared_presenter_stash.clone();
        // Handle `end-of-stream` signal.
        signal_adapter.connect_end_of_stream(move |_| {
            run_callback_guarded(|| {
                // At EOS the pipeline stops consuming regardless of any prior
                // play() call, so mirror that in our bookkeeping. Without this the
                // paused flag stays false forever and a later replay never forwards
                // a fresh play() into the pipeline, freezing replay after EOS.
                if let Some(inner_clone) = weak_inner.upgrade() {
                    // Never block on the PlayerInner mutex from a gstreamer
                    // callback: the control path holds it across blocking gst
                    // calls, so blocking here completes an ABBA deadlock cycle
                    // (script thread wedged in gst_pad_set_active, callbacks
                    // wedged on this mutex — verified via gdb on a live wedge).
                    // State writes skipped under contention converge on the
                    // next emission; a wedged browser does not recover at all.
                    if let Some(inner) = inner_clone.try_lock().ok() {
                        inner.paused.set(true);
                    }
                }
                // Drain-aware EOS deferral (sec-media-loop): in the stash
                // architecture the sink does not render — it stashes, and a
                // clock-driven presenter presents. Gstreamer EOS therefore
                // fires when the last frame is delivered INTO the stash,
                // while up to pipeline-depth of decoded tail (~1.7s measured
                // on a 60fps clip — ~100 of 600 frames) is still unpresented.
                // Firing EndOfStream here truncated every loop iteration by
                // exactly that tail and orphaned the in-flight frames'
                // backing memory in the rebuild teardown (~350MB-1.8GB per
                // generation leaked, decode-volume-proportional). The media
                // clock is wall-driven and keeps advancing past EOS, so the
                // stash drains naturally: defer the event until the presenter
                // has presented the tail. An already-empty stash (audio-only
                // content, late-running pipelines) fires immediately.
                if eos_stash.frames.lock().unwrap().is_empty() {
                    let _ = notify!(observer, PlayerEvent::EndOfStream);
                } else {
                    eos_stash.eos_pending.store(true, Ordering::SeqCst);
                    eos_stash.not_empty.notify_one();
                }
            });
        });

        let observer = self.observer.clone();
        // Handle `error` signal
        signal_adapter.connect_error(move |_self, error, _details| {
            run_callback_guarded(|| {
                let msg = error.to_string();
                // Seek failures are non-fatal: nothing in the media element
                // model allows a failed currentTime set to error the element
                // (chrome/firefox keep playing). gst-play reports them with a
                // stable "Failed to seek to" message — the typical trigger is
                // player JS firing its init/loop seek before the pipeline has
                // prerolled, where playback then continues fine at the correct
                // position. Surfacing them as PlayerEvent::Error kills the
                // element with MEDIA_ERR_DECODE for a no-op (measured: cnn.com
                // hero clips die on `Failed to seek to 0:00:00` while sibling
                // clips in the same page play). Swallow with evidence.
                if msg.starts_with("Failed to seek") {
                    eprintln!("[media] non-fatal seek failure swallowed: {msg}");
                    return;
                }
                let _ = notify!(observer, PlayerEvent::Error(msg));
            });
        });

        let weak_inner = Arc::downgrade(inner);
        let observer = self.observer.clone();
        // Handle `state-changed` signal.
        signal_adapter.connect_state_changed(move |_, play_state| {
            run_callback_guarded(|| {
                let Some(inner_clone) = weak_inner.upgrade() else {
                    return;
                };
                if let Ok(mut inner) = inner_clone.try_lock() {
                    inner.play_state = play_state;
                }

                let state = match play_state {
                    gstreamer_play::PlayState::Buffering => Some(PlaybackState::Buffering),
                    gstreamer_play::PlayState::Stopped => Some(PlaybackState::Stopped),
                    gstreamer_play::PlayState::Paused => Some(PlaybackState::Paused),
                    gstreamer_play::PlayState::Playing => Some(PlaybackState::Playing),
                    _ => None,
                };
                if let Some(v) = state {
                    let _ = notify!(observer, PlayerEvent::StateChanged(v));
                }
            });
        });

        let observer = self.observer.clone();
        let weak_inner_pos = Arc::downgrade(inner);
        let pos_clock = media_clock.clone();
        // Timer-driven MSE position reporting: the gst position-update signal
        // below dies in the presenter architecture — frame pacing is external
        // (media-clock presenter), so the pipeline position stops tracking and
        // the signal goes silent, freezing reported position at the last
        // emitted value while playback continues correctly (measured: position
        // pinned at 8.33, zero timeupdate events in 5s, presenter healthy).
        // Frozen position is not cosmetic: player-js stall recovery keys off
        // it and fires pause/seek storms into the boot window. Emit the media
        // clock on a plain timer instead — the clock already freezes itself
        // when paused, so no state machine is needed here. Exits with the
        // player.
        {
            let observer = self.observer.clone();
            let weak_inner_timer = Arc::downgrade(inner);
            let timer_clock = media_clock.clone();
            let timer_stash = shared_presenter_stash.clone();
            let timer_drain = mse_drain.clone();
            std::thread::spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(250));
                let Some(inner_strong) = weak_inner_timer.upgrade() else {
                    break;
                };
                let is_mse = inner_strong
                    .try_lock()
                    .ok()
                    .map(|i| i.stream_type == StreamType::MediaSource)
                    .unwrap_or(false);
                if !is_mse {
                    continue;
                }
                // No duration clamp here: MSE duration is dynamic and
                // element-controlled — the gst-side metadata duration is a
                // probe-time estimate (measured pinning reported position at
                // exactly 8.33s on the local rig, the duration of the first
                // two segments, while the element correctly reported 117.67).
                let raw = timer_clock.lock().unwrap().now();
                // sec-spec-comp-3: single authoritative position truth. The
                // media clock extrapolates wall time since its last anchor,
                // so during starvation (presenter stash empty — no frames
                // flowing) it advances past the last presented position and
                // currentTime overruns buffered.end — the live-edge stall
                // signature. When starved, clamp the report to what has
                // actually hit the screen; healthy playback reanchors the
                // clock per frame anyway, so the clamp is a no-op there.
                let reported = if timer_stash.frames.lock().unwrap().is_empty() {
                    let present_pos = inner_strong
                        .try_lock()
                        .ok()
                        .map(|i| i.mse_present_pos.get())
                        .unwrap_or(f64::NAN);
                    // Post-seek position pin (sec-win24): while a seek reset is
                    // still recovering — drain armed within the last few seconds
                    // and no frames flowing yet — report the seek TARGET, not the
                    // stale pre-seek frame position. Chrome semantics: currentTime
                    // adopts the target at seek time (spec step 11) and sits there
                    // while buffering — player.js stall detection is built around
                    // exactly that shape. Reporting the stale priming position
                    // instead (measured: vt frozen at 0.3 through the 4s refeed
                    // re-plumbing while the pipeline recovered cleanly to the live
                    // edge at 470) made player.js conclude the seek never landed,
                    // firing the terminal pause-fight before recovery could complete.
                    // Frame-gated release (sec-win26): the pin lifts the moment
                    // recovery genuinely completes — a frame has presented at or
                    // past the seek target — because re-plumbing time varies
                    // wildly (measured 4.3s to 6.6s+ across boots) and a fixed
                    // window either expires mid-recovery (the 6s window vs the
                    // 6.6s drain-timeout — pin lifted, positions regressed to the
                    // priming clamp, player.js pause-fired) or pins far too long.
                    let recovery_done = !present_pos.is_nan() &&
                        present_pos >= f64::from_bits(
                            timer_drain.seek_target_bits.load(Ordering::SeqCst),
                        ) - 1.0;
                    let post_seek = if recovery_done {
                        None
                    } else {
                        timer_drain.post_seek_recovery_report()
                    };
                    if let Some(target) = post_seek {
                        target
                    } else if present_pos.is_nan() {
                        raw
                    } else {
                        raw.min(present_pos)
                    }
                } else {
                    raw
                };
                if let Ok(i) = inner_strong.try_lock() {
                    i.mse_last_reported.set(reported);
                }
                let _ = notify!(observer, PlayerEvent::PositionChanged(reported));
            });
        }
        // Handle `position-update` signal.
        signal_adapter.connect_position_updated(move |_, position| {
            run_callback_guarded(|| {
                if let Some(inner) = weak_inner_pos.upgrade() {
                    if let Ok(i) = inner.try_lock() {
                        i.last_pos_signal.set(std::time::Instant::now());
                    }
                }
                if let Some(seconds) = position.map(|p| p.seconds_f64()) {
                    // Post-seek the pipeline stream-time restarts at zero, so
                    // the raw position reports time-since-seek. The seek target
                    // captured in mse_position_offset re-anchors it to
                    // presentation time (zero before the first seek — free).
                    let offset = weak_inner_pos
                        .upgrade()
                        .and_then(|inner| inner.try_lock().ok().map(|i| i.mse_position_offset.get()))
                        .unwrap_or(0.0);
                    // The pipeline clock does not reliably reset to zero
                    // across the seek cycle (measured: position inflated by
                    // the pre-seek playback time). Anchor on the first
                    // post-seek reading and report elapsed-since-anchor plus
                    // the seek target — monotonic regardless of clock reset.
                    let anchor = weak_inner_pos
                        .upgrade()
                        .and_then(|inner| inner.try_lock().ok().map(|i| {
                            let a = i.mse_position_anchor.get();
                            if a.is_nan() {
                                i.mse_position_anchor.set(seconds);
                                seconds
                            } else {
                                a
                            }
                        }))
                        .unwrap_or(0.0);
                    let elapsed = (seconds - anchor).max(0.0);
                    // MSE pipelines never perform real gst seeks (the seek path
                    // is byte-oriented in-band re-feeding), so the raw pipeline
                    // position already tracks the pts of the content being
                    // presented — including correct backward movement when a
                    // backward seek's re-fed content reaches the sink. The
                    // anchor/offset rebase was built for the flush+reset design
                    // where stream time restarted at zero on each seek; here it
                    // is pure corruption — measured on twitch: anchor captured
                    // mid-stream pinned reported position ~11s behind the true
                    // presentation position permanently, driving the player
                    // into a gap-jump seek storm.
                    let is_mse = weak_inner_pos
                        .upgrade()
                        .and_then(|inner| inner.try_lock().ok().map(|i| {
                            i.stream_type == StreamType::MediaSource
                        }))
                        .unwrap_or(false);
                    // Continuation-rebase mapping: stream pts runs in the
                    // forward-monotonic continuation namespace; media time is
                    // raw minus the script-pushed shift (zero pre-seek).
                    let shift = weak_inner_pos
                        .upgrade()
                        .and_then(|inner| inner.try_lock().ok().map(|i| i.mse_stream_shift.get()))
                        .unwrap_or(0.0);
                    // Position truth is the wall-clock media clock, not any
                    // decode-side pts derivation: the decode pipeline's pts
                    // namespace resets epochs across seeks/restreams (measured
                    // on twitch: pts climbing 14.9 then restarting 0.9), so
                    // every pts-derived position appears frozen-or-jumping to
                    // the player's progress monitor — which is exactly what
                    // drives stall-recovery pause/seek storms, re-anchoring
                    // the clock backward and wedging playback in the first
                    // seconds forever. The media clock advances at wall rate
                    // while playing, re-anchors only on element seeks, and is
                    // by construction the position the element believes in:
                    // consumption and position share one truth. Decode
                    // starvation shows as late-presenting frames under a
                    // truthful clock — degraded but coherent, and
                    // self-correcting.
                    // Position truth inversion (sec-win14): report the media
                    // time of the last frame that actually presented. The
                    // reanchored wall clock it replaces hallucinated position
                    // after namespace-hopping live seeks — the clock jumped
                    // to player.js's target while the data lived in the
                    // rebased continuation namespace, and the hallucinated
                    // positions drove player.js into the backward/forward
                    // reset spiral that wedged presentation permanently
                    // (twitch boot dance: targets oscillating 1732/3461/0.266,
                    // clock frozen at 1732 while frames decoded at pts 3490+).
                    // Honest position means player.js's live-edge model never
                    // diverges from reality: when frames flow the position
                    // advances at wall rate exactly as before; when starved
                    // it freezes — which is the truth the recovery logic in
                    // the player is designed around. The clock remains as the
                    // pre-first-frame fallback only.
                    let reported = if is_mse {
                        let present = weak_inner_pos
                            .upgrade()
                            .and_then(|inner| {
                                inner.try_lock().ok().map(|i| i.mse_present_pos.get())
                            })
                            .unwrap_or(f64::NAN);
                        if present.is_nan() {
                            pos_clock.lock().unwrap().now()
                        } else {
                            // Refeed rebases can transiently shift content
                            // ahead of the presented pts — negative media
                            // time is spec-incoherent and drives player.js
                            // gap math into nonsense territory (measured:
                            // pos=-4286 mid-dance).
                            present.max(0.0)
                        }
                    } else {
offset + elapsed
                    };
                    if let Some(inner) = weak_inner_pos.upgrade() {
                        if let Ok(i) = inner.try_lock() {
                            i.mse_last_reported.set(reported);
                        }
                    }
                    let _ = notify!(observer, PlayerEvent::PositionChanged(reported));
                }

                // Pause watchdog on the pipeline's ACTUAL state: gstplay's own
                // PlayState tracks requested state and keeps reporting Playing
                // across the internal re-pause that wedges progressive playback
                // (measured: full pipeline PLAYING→PAUSED ~20ms after first
                // reaching PLAYING, sink threads parked in wait_preroll
                // forever, zero buffering messages, no servo pause). When the
                // real pipeline state is PAUSED while servo wants playback —
                // not user-paused, no seek in flight — re-issue play().
                // Rate-limited so a genuinely unplayable stream cannot spin.
                if let Some(inner) = weak_inner_pos.upgrade() &&
                    let Ok(inner) = inner.try_lock() &&
                    inner.stream_type == StreamType::Seekable &&
                    !inner.paused.get() &&
                    inner.seek_lock.is_none()
                {
                    if inner.player.pipeline().current_state() == gstreamer::State::Paused {
                        let now = std::time::Instant::now();
                        let due = inner
                            .wd_last_replay
                            .get()
                            .is_none_or(|last| now.duration_since(last).as_millis() > 1500);
                        if due {
                            inner.wd_last_replay.set(Some(now));
                            eprintln!("[player] pause watchdog: pipeline PAUSED while playing — re-issuing play()");
                            inner.player.play();
                        }
                    }
                }
            });
        });

        let observer = self.observer.clone();
        // Handle `seek-done` signal.
        signal_adapter.connect_seek_done(move |_, position| {
            run_callback_guarded(|| {
                let _ = notify!(observer, PlayerEvent::SeekDone(position.seconds_f64()));
            });
        });

        // Handle `media-info-updated` signal.
        let weak_inner = Arc::downgrade(inner);
        let observer = self.observer.clone();
        signal_adapter.connect_media_info_updated(move |_, info| {
            run_callback_guarded(|| {
                let Ok(metadata) = metadata_from_media_info(info) else {
                    return;
                };

                let Some(inner_clone) = weak_inner.upgrade() else {
                    return;
                };
                // Never drop the first metadata event on lock contention:
                // during MSE burst appends push_data/seek paths hold this
                // mutex in short windows, and a bare drop here means
                // readyState never leaves HaveNothing — the element stays
                // paused forever while the pipeline decodes healthy frames
                // (the boot-time pause wedge; sec1zt632). try_lock is kept
                // (not a blocking lock) because this callback runs on a gst
                // streaming thread — blocking could deadlock against a lock
                // holder waiting on that same thread. Bounded retry covers
                // the burst windows while preserving the no-block guarantee.
                let mut attempts = 0u32;
                let mut inner = loop {
                    match inner_clone.try_lock() {
                        Ok(guard) => break guard,
                        Err(_) if attempts < 20 => {
                            attempts += 1;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        },
                        Err(_) => {
                            eprintln!("[player] media-info-updated DROPPED after 200ms of lock contention — metadata lost");
                            return;
                        },
                    }
                };

                if inner.last_metadata.as_ref() == Some(&metadata) {
                    return;
                }

                // TODO: Workaround to generate expected `paused` state change event.
                // <https://github.com/servo/servo/issues/40740>
                let mut send_pause_event = false;

                if inner.last_metadata.is_none() {
                    if metadata.is_seekable && inner.playback_rate.get() != DEFAULT_PLAYBACK_RATE {
                        // The `paused` state change event will be fired after the
                        // seek initiated by the playback rate change has
                        // completed.
                        inner.player.set_rate(inner.playback_rate.get());
                    } else if inner.play_state == gstreamer_play::PlayState::Paused {
                        // We need to send the paused event for non seekable push streams.
                        send_pause_event = true;
                    }
                }

                let new_duration = metadata.duration;
                let duration_changed = new_duration.is_some()
                    && inner
                        .last_metadata
                        .as_ref()
                        .is_some_and(|last_metadata| last_metadata.duration != new_duration);

                inner.last_metadata = Some(metadata.clone());
                gstreamer::info!(
                    inner.cat,
                    obj = &inner.player,
                    "Metadata updated: {:?}",
                    metadata
                );
                let _ = notify!(observer, PlayerEvent::MetadataUpdated(metadata));

                // We need to check this here because there is no guarantee that
                // duration-changed and media-info-updated come in the same order.
                // If the latter arrives before the former, it will look like the
                // new duration was the old one.
                if duration_changed {
                    gstreamer::info!(
                        inner.cat,
                        obj = &inner.player,
                        "Duration changed with metadata: {:?}",
                        new_duration
                    );
                    let _ = notify!(observer, PlayerEvent::DurationChanged(new_duration));
                }

                if send_pause_event {
                    let _ = notify!(observer, PlayerEvent::StateChanged(PlaybackState::Paused));
                }
            });
        });

        // Handle `duration-changed` signal.
        let weak_inner = Arc::downgrade(inner);
        let observer = self.observer.clone();
        signal_adapter.connect_duration_changed(move |_, duration| {
            run_callback_guarded(|| {
                let duration = duration.map(|duration| {
                    time::Duration::new(
                        duration.seconds(),
                        (duration.nseconds() % 1_000_000_000) as u32,
                    )
                });

                let Some(inner_clone) = weak_inner.upgrade() else {
                    return;
                };
                // Same contention-retry as media-info-updated: a bare drop
                // loses duration truth during MSE burst appends (sec1zt632).
                let mut attempts = 0u32;
                let mut inner = loop {
                    match inner_clone.try_lock() {
                        Ok(guard) => break guard,
                        Err(_) if attempts < 20 => {
                            attempts += 1;
                            std::thread::sleep(std::time::Duration::from_millis(10));
                        },
                        Err(_) => {
                            eprintln!("[player] duration-changed DROPPED after 200ms of lock contention");
                            return;
                        },
                    }
                };
                if let Some(ref mut metadata) = inner.last_metadata
                    && metadata.duration != duration
                {
                    metadata.duration = duration;
                    gstreamer::info!(
                        inner.cat,
                        obj = &inner.player,
                        "Duration changed: {:?}",
                        duration
                    );
                    let _ = notify!(observer, PlayerEvent::DurationChanged(duration));
                }
            });
        });

        if let Some(video_renderer) = self.video_renderer.clone() {
            // Creates a closure that renders a frame using the video_renderer
            // Used in the preroll and sample callbacks
            // Stash tuples: (pts, shift-at-capture, reset-gen-at-capture, frame).
            // Both the shift and the generation are per-frame state, not
            // global: decode is async, so frames in flight across a rebase
            // or reset carry the pre-transition namespace forever, and
            // re-deriving at present time misplaces them by thousands of
            // seconds (sec-win18b/18c measured evidence).
            let frame_stash = shared_presenter_stash.clone();
            let presenter_stash = frame_stash.clone();
            let presenter_observer = self.observer.clone();
            let presenter_renderer_outer;
            let render_sample = {
                let render = self.render.clone();
                let observer = self.observer.clone();
                let weak_video_renderer = Arc::downgrade(&video_renderer);
                presenter_renderer_outer = weak_video_renderer.clone();
                let frame_stash = frame_stash.clone();
                let frame_clock = media_clock.clone();
                let reset_gen_src = self
                    .inner
                    .borrow()
                    .as_ref()
                    .map(|i| i.lock().unwrap().mse_reset_gen.clone())
                    .unwrap_or_else(|| Arc::new(AtomicU64::new(0)));
                let video_drain = mse_drain.clone();

                move |sample: gstreamer::Sample| {
                    run_callback_guarded(|| {
                        if video_drain.is_video_draining() {
                            return Ok(gstreamer::FlowSuccess::Ok);
                        }
                        // Media-clock consumption coupling, non-blocking:
                        // blocking this callback thread wedges the interleaved
                        // MSE stream — the video multiqueue branch backs up
                        // into the demuxer and starves the audio branch too
                        // (measured: audio dead 0/1011 chunks, video frozen
                        // 0/27 motion). Instead frames stash here and a
                        // clock-driven presenter releases them when due.
                        // Backpressure still forms — the stash caps at a few
                        // frames and upstream queues fill — but the demux
                        // thread itself never parks, so audio flows through
                        // the interleave regardless of video timing.
                        if let Some(pts_ns) = sample
                            .buffer()
                            .and_then(|b| b.pts())
                            .map(|t| t.nseconds()) &&
                            video_drain.duplicate_or_record_video_pts(pts_ns)
                        {
                            return Ok(gstreamer::FlowSuccess::Ok);
                        }
                        let frame_pts = sample
                            .buffer()
                            .and_then(|b| b.pts())
                            .map(|t| t.nseconds() as f64 / 1_000_000_000.0);
                        if let Some(pts) = frame_pts {
                            video_drain.maybe_calibrate_post_drain_shift(pts, &frame_clock);
                            frame_clock.lock().unwrap().anchor_first_frame(pts);
                            // Decode-frontier ratchet: media-time of this
                            // frame under the current shift mirror.
                            let mt = pts - video_drain.stream_shift();
                            video_drain.frontier_max(mt);
                            if video_drain.should_discard_forward_passthrough(mt) {
                                static VDROP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                                let n = VDROP.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                                if n < 4 || n % 100 == 0 {
                                    eprintln!("[mse] forward-seek video drop n={} media_time={:.3}", n, mt);
                                }
                                return Ok(gstreamer::FlowSuccess::Ok);
                            }
                        }
                        let Some(frame) = render.lock().unwrap().get_frame_from_sample(sample)
                        else {
                            return Err(gstreamer::FlowError::Error);
                        };

                        // Backpressure wait: the stash is shallow and the
                        // presenter drains it at media-clock rate, so a full
                        // stash means input is racing ahead of playback.
                        // Blocking here throttles decode through the non-leaky
                        // appsink (never drop content — a dropped frame is a
                        // permanent visual hole). Steady state: input bytes
                        // drain at realtime and interleaved audio coasts in
                        // its own multiqueue branch, so this wait is brief
                        // except during genuine burst transients.
                        let mut deferred_forward_anchor = None;
                        loop {
                            if video_drain.is_video_draining() {
                                return Ok(gstreamer::FlowSuccess::Ok);
                            }
                            {
                                let mut stash = frame_stash.frames.lock().unwrap();
                                if stash.len() < 4 {
                                    // Re-test the forward discard window while
                                    // holding the stash lock. Seek arming writes
                                    // the atomic threshold before taking this
                                    // same lock to clear stale frames, so this
                                    // closes the race where a pre-target frame
                                    // passed the earlier check, blocked on a
                                    // full stash, and then entered the freshly
                                    // cleared post-seek stash.
                                    if let Some(pts) = frame_pts {
                                        let mt = pts - video_drain.stream_shift();
                                        if video_drain.should_discard_forward_passthrough(mt) {
                                            eprintln!(
                                                "[mse] forward-seek video drop-late media_time={:.3}",
                                                mt
                                            );
                                            return Ok(gstreamer::FlowSuccess::Ok);
                                        }
                                        deferred_forward_anchor = video_drain
                                            .consume_forward_passthrough_anchor(mt)
                                            .map(|target| (target, mt));
                                    }
                                    // The shift in force when this frame was
                                    // produced — its pts namespace. Captured
                                    // here because the presenter must not
                                    // re-derive it later (sec-win18).
                                    // Lock-free reads (review finding):
                                    // try_lock contention previously baked a
                                    // wrong zero shift into frames
                                    // PERMANENTLY — rebased frames read as
                                    // far-future and jammed the stash.
                                    // The drain mirror IS the lock-free
                                    // shift source (auto-calibrated —
                                    // strictly better than the retired
                                    // try_lock fallback chain).
                                    let shift_now = video_drain.stream_shift();
                                    let gen_now = reset_gen_src.load(Ordering::SeqCst);
                                    stash.push_back((
                                        frame_pts.unwrap_or(0.0),
                                        shift_now,
                                        gen_now,
                                        frame,
                                    ));
                                    drop(stash);
                                    if let Some((target, first_media_time)) = deferred_forward_anchor {
                                        eprintln!(
                                            "[mse] forward-seek clock anchored target={:.3} first_media_time={:.3}",
                                            target, first_media_time
                                        );
                                        frame_clock.lock().unwrap().reanchor(target);
                                    }
                                    frame_stash.not_empty.notify_one();
                                    break;
                                }
                            }
                            // sec-spec-comp-3: block on the not_full condvar
                            // instead of polling — the presenter signals it on
                            // every pop. 50 ms cap as liveness fallback for
                            // drain/seek transitions.
                            let stash = frame_stash.frames.lock().unwrap();
                            let _ = frame_stash
                                .not_full
                                .wait_timeout(stash, std::time::Duration::from_millis(50))
                                .unwrap();
                        }
                        Ok(gstreamer::FlowSuccess::Ok)
                    })
                    .unwrap_or(Err(gstreamer::FlowError::Error))
                }
            };

            // Clock-driven video presenter: releases stashed frames when the
            // media clock reaches their pts. Frames early in media time wait
            // here instead of in the decode thread; frames late present
            // immediately. Exits when the renderer (and thus the element)
            // is gone.
            {
                let stash = presenter_stash;
                let clock = media_clock.clone();
                let weak_video_renderer = presenter_renderer_outer;
                let weak_inner_shift = self
                    .inner
                    .borrow()
                    .as_ref()
                    .map(|i| Arc::downgrade(i));
                let presenter_reset_gen = self
                    .inner
                    .borrow()
                    .as_ref()
                    .map(|i| i.lock().unwrap().mse_reset_gen.clone())
                    .unwrap_or_else(|| Arc::new(AtomicU64::new(0)));
                let presenter_drain = mse_drain.clone();
                let player_gen = NEXT_PLAYER_GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                let player_id = self.inner.borrow().as_ref().map(|i| Arc::as_ptr(i) as usize).unwrap_or(0);
                eprintln!("[mse] presenter SPAWN gen={} player={:#x}", player_gen, player_id);
                std::thread::spawn(move || {
                    let mut n_presented = 0u64;
                    let mut n_ticks = 0u64;
                    let mut last_render_at: Option<std::time::Instant> = None;
                    loop {
                    // sec-spec-comp-3: event-driven frame scheduling — wait on
                    // the not_empty condvar for exactly the media-time delta
                    // until the front frame is due (one wake per frame at
                    // 30/60 Hz), or a capped wait when the stash is empty,
                    // instead of the fixed 8 ms poll (125 wakes/sec even when
                    // paused). The 500 ms cap is the liveness fallback: the
                    // exit condition is weak-ref based and must still be
                    // polled occasionally. Lock order is safe: the front
                    // pts/shift are copied and the stash guard dropped before
                    // the clock lock is taken.
                    let wait_dur = {
                        let front = stash
                            .frames
                            .lock()
                            .unwrap()
                            .front()
                            .map(|(p, s, _, _)| (*p, *s));
                        match front {
                            None => std::time::Duration::from_millis(500),
                            Some((p, s)) => {
                                let now = clock.lock().unwrap().now();
                                let delta = p - s - now;
                                if delta <= 0.0 {
                                    // Late/catch-up frames are due now, but
                                    // invisible repaint bursts must still be
                                    // capped: software rendering caps this
                                    // accidentally, while real GPUs can turn
                                    // a duplicate/backlog burst into hundreds
                                    // of repaints per second and starve the
                                    // script/UI threads. 8ms is the documented
                                    // 125fps ceiling for this presenter.
                                    let mut wait = std::time::Duration::from_millis(1);
                                    if let Some(last) = last_render_at {
                                        let floor = std::time::Duration::from_millis(8);
                                        if last.elapsed() < floor {
                                            wait = wait.max(floor - last.elapsed());
                                        }
                                    }
                                    wait
                                } else {
                                    std::time::Duration::from_secs_f64(delta.min(0.5))
                                }
                            },
                        }
                    };
                    {
                        let guard = stash.frames.lock().unwrap();
                        let _ = stash
                            .not_empty
                            .wait_timeout(guard, wait_dur)
                            .unwrap();
                    }
                    n_ticks += 1;
                    let inner_gone = weak_inner_shift
                        .as_ref()
                        .map(|w| w.upgrade().is_none())
                        .unwrap_or(false);
                    if inner_gone || weak_video_renderer.upgrade().is_none() {
                        eprintln!(
                            "[mse] presenter EXIT gen={} inner_gone={}",
                            player_gen, inner_gone
                        );
                        break;
                    }
                    if n_ticks % 250 == 0 {
                        let stash_len = stash.frames.lock().unwrap().len();
                        let now = clock.lock().unwrap().now();
                        let front = stash.frames.lock().unwrap().front().map(|(p, _, _, _)| *p);
                        eprintln!("[mse] presenter tick gen={} stash={} now={:.2} front={:?} presented={} liveframes={} liveframeMB={}", player_gen, stash_len, now, front, n_presented, servo_media_player::video::LIVE_FRAMES.load(std::sync::atomic::Ordering::Relaxed), servo_media_player::video::LIVE_FRAME_BYTES.load(std::sync::atomic::Ordering::Relaxed) / 1048576);
                    }
                    let mut latest_frame = None;
                    loop {
                        // Reset-generation eviction (review finding): frames
                        // produced before a backward reset carry the abandoned
                        // forward position's timing. Left in the shallow FIFO
                        // they jam the front — refed rewind content behind
                        // them could never present (post-rewind wedge). Drop
                        // on sight, before any timing logic.
                        let cur_gen = presenter_reset_gen.load(Ordering::SeqCst);
                        {
                            let mut st = stash.frames.lock().unwrap();
                            while matches!(st.front(), Some((_, _, g, _)) if *g != cur_gen) {
                                st.pop_front();
                            }
                        }
                        let next = stash
                            .frames
                            .lock()
                            .unwrap()
                            .front()
                            .map(|(pts, captured_shift, _, _)| (*pts, *captured_shift));
                        let Some((pts, shift)) = next else {
                            break;
                        };
                        let now = clock.lock().unwrap().now();
                        // Namespace correction (continuation-rebase): the
                        // shift is the one captured when the frame was
                        // PRODUCED -- its pts namespace -- not the current
                        // global value (sec-win18: frames spanning a rebase
                        // otherwise map into negative/future traps).
                        if pts - shift - now > 0.01 {
                            // Presenter-side discontinuity reanchor (sec-win21b):
                            // the seek-path reanchor fires only when player.js
                            // seeks AFTER frames exist — but boot live-edge
                            // leaps land while the pipeline is still empty
                            // (frontier zero, reanchor correctly refused),
                            // and player.js then never seeks again because
                            // its position reporting is sane. Nothing else
                            // can move the clock to the content: the frames
                            // sit uniformly ahead, unpresentable, in a
                            // future-trap deadlock (measured live: clock 309
                            // vs media-time-720 content, presented frozen at
                            // 291). When the whole stash is ahead by far more
                            // than catch-up magnitude, the honest reading is
                            // that the clock — not the frames — is wrong:
                            // reanchor to the front frame and let presentation
                            // flow. Per-frame +-0.5 drift correction still
                            // governs the steady state underneath.
                            if pts - shift - now > 10.0 {
                                eprintln!(
                                    "[mse] presenter discontinuity reanchor {:.2} -> {:.2}",
                                    now,
                                    pts - shift
                                );
                                clock.lock().unwrap().reanchor(pts - shift);
                            } else {
                                break;
                            }
                        }
                        // Coalescing composition (#147 + sec-win18): pop all
                        // due frames but carry each frame's captured pts/shift
                        // so the ONE frame actually rendered can still
                        // establish the position truth in its own namespace.
                        if let Some((frame_pts, frame_shift, _gen, frame)) = stash.frames.lock().unwrap().pop_front() {
                            stash.not_full.notify_one();
                            latest_frame = Some((frame_pts, frame_shift, frame));
                        } else {
                            break;
                        }
                    }
                    // Coalesce multiple due frames within a single tick so
                    // catch-up / duplicate-PTS bursts never flood WebRender
                    // with >125 fps redundant VideoFrameUpdated repaints.
                    if let (Some((frame_pts, frame_shift, frame)), Some(renderer)) =
                        (latest_frame, weak_video_renderer.upgrade())
                    {
                        renderer.lock().unwrap().render(frame);
                        last_render_at = Some(std::time::Instant::now());
                        // Position truth inversion (sec-win14): the frame
                        // hitting the screen IS the position. Under #147
                        // coalescing, skipped intermediate frames never hit
                        // the screen, so only the rendered frame's media time
                        // is recorded — latest-wins is exactly right.
                        let media_time = frame_pts - frame_shift;
                        if let Some(inner) = weak_inner_shift
                            .as_ref()
                            .and_then(|w| w.upgrade())
                        {
                            if let Ok(i) = inner.try_lock() {
                                i.mse_present_pos.set(media_time);
                            }
                        }
                        // sec-win18/18c: the clock anchors to presented
                        // frames, never to seeks, with corrections bounded
                        // to +-0.5s per frame — drift correction only, never
                        // teleportation (async decode means in-flight frames
                        // can carry pre-rebase pts with post-rebase shift;
                        // unbounded reanchors dragged the clock thousands of
                        // seconds negative and future-trapped everything).
                        // Legitimate discontinuities (backward refeed)
                        // re-anchor explicitly in the seek path instead.
                        let mut c = clock.lock().unwrap();
                        let now = c.now();
                        let delta = media_time - now;
                        if delta.abs() > 0.02 {
                            // Clock monotonicity (sec-win25): backward
                            // corrections are clamped to noise level. Time does
                            // not run backward during playback — frames already
                            // presented at a position are done, and a sustained
                            // stream of behind-clock frames means namespace
                            // incoherence, not drift: dragging the clock back
                            // 0.5s per frame at 30fps teleported it 508->451 in
                            // seconds (measured, twitch round-7 boot 1),
                            // collapsing reported positions into the priming
                            // namespace and triggering the terminal pause-fight.
                            // Legitimate backward jumps are seeks, and those
                            // re-anchor explicitly in the reset path. Forward
                            // catch-up keeps the +-0.5 bound.
                            c.reanchor(now + delta.clamp(-0.02, 0.5));
                        }
                        let presented_wall = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_secs_f64())
                            .unwrap_or(0.0);
                        let _ = notify!(
                            presenter_observer,
                            PlayerEvent::VideoFrameUpdated(presented_wall)
                        );
                        n_presented += 1;
                    }
                    // Drain-aware deferred EOS: the signal handler leaves
                    // eos_pending when pipeline EOS arrives with frames still
                    // unpresented. Once the tail has presented and the stash
                    // runs empty, playback has genuinely reached the end of
                    // the media resource — NOW the event fires. Loop restarts
                    // and the ended event thus happen after the last frame is
                    // on screen, and the rebuild teardown never inherits an
                    // in-flight tail.
                    if stash.eos_pending.load(Ordering::SeqCst) &&
                        stash.frames.lock().unwrap().is_empty()
                    {
                        stash.eos_pending.store(false, Ordering::SeqCst);
                        eprintln!(
                            "[mse] presenter drain-complete EOS gen={} presented={} clocknow={:.2}",
                            player_gen,
                            n_presented,
                            clock.lock().unwrap().now()
                        );
                        let _ = notify!(presenter_observer, PlayerEvent::EndOfStream);
                    }
                    }
                });
            }

            // Install downstream event probe on video_sink to detect the
            // in-band `servo-mse-gen` drain boundary marker pushed by MseSource.
            if let Some(sinkpad) = inner.lock().unwrap().video_sink.static_pad("sink") {
                let probe_drain = mse_drain.clone();
                let probe_clock = media_clock.clone();
                sinkpad.add_probe(gstreamer::PadProbeType::EVENT_DOWNSTREAM, move |_, info| {
                    if let Some(gstreamer::PadProbeData::Event(ref ev)) = info.data &&
                        let gstreamer::EventView::CustomDownstream(cd) = ev.view() &&
                        let Some(s) = cd.structure() &&
                        s.name() == "servo-mse-gen" &&
                        let Ok(generation) = s.get::<u64>("gen")
                    {
                        probe_drain.on_video_marker(generation, &probe_clock);
                    }
                    gstreamer::PadProbeReturn::Ok
                });
            }

            // Set video_sink callbacks.
            inner.lock().unwrap().video_sink.set_callbacks(
                gstreamer_app::AppSinkCallbacks::builder()
                    .new_preroll({
                        let render_sample = render_sample.clone();
                        move |video_sink| {
                            render_sample(
                                video_sink
                                    .pull_preroll()
                                    .map_err(|_| gstreamer::FlowError::Eos)?,
                            )
                        }
                    })
                    .new_sample(move |video_sink| {
                        let sample = video_sink
                            .pull_sample()
                            .map_err(|_| gstreamer::FlowError::Eos)?;
                        static N: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                        let c = N.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                        if c % 30 == 0 || c < 3 {
                            eprintln!("[mse] video sample n={} pts={:?}", c, sample.buffer().map(|b| b.pts()));
                        }
                        render_sample(sample)
                    })
                    .build(),
            );
        };

        let (receiver, error_handler_id) = {
            let weak_inner = Arc::downgrade(inner);
            let inner = inner.lock().unwrap();
            let pipeline = inner.player.pipeline();

            let (sender, receiver) = mpsc::channel();

            let sender = Arc::new(Mutex::new(sender));
            let sender_clone = sender.clone();
            let is_ready_clone = self.is_ready.clone();
            let observer = self.observer.clone();
            pipeline.connect("source-setup", false, move |args| {
                return run_callback_guarded(|| {
                    let source = args[1].get::<gstreamer::Element>().unwrap();

                let inner_clone = weak_inner.upgrade()?;
                let mut inner = inner_clone.lock().unwrap();
                let source = match inner.stream_type {
                    StreamType::Seekable => {
                        let servosrc = source
                            .dynamic_cast::<ServoSrc>()
                            .expect("Source element is expected to be a ServoSrc!");

                        if inner.input_size > 0 {
                            servosrc.set_size(inner.input_size as i64);
                        }
                        servosrc.set_seekable(inner.seekable);

                        let sender_clone = sender.clone();
                        let is_ready = is_ready_clone.clone();
                        let observer_ = observer.clone();
                        let observer__ = observer.clone();
                        let observer___ = observer.clone();
                        let weak_servosrc = servosrc.downgrade();
                        let weak_servosrc_need = servosrc.downgrade();
                        let enough_data_ = inner.enough_data.clone();
                        let enough_data__ = inner.enough_data.clone();
                        let seek_channel = Arc::new(Mutex::new(SeekChannel::new()));
                        inner.seek_lock = Some(seek_channel.lock().unwrap().sender());
                        servosrc.set_callbacks(
                            gstreamer_app::AppSrcCallbacks::builder()
                                .need_data(move |_, _| {
                                    // We block the caller of the setup method until we get
                                    // the first need-data signal, so we ensure that we
                                    // don't miss any data between the moment the client
                                    // calls setup and the player is actually ready to
                                    // get any data.
                                    is_ready.call_once(|| {
                                        let _ = sender_clone.lock().unwrap().send(Ok(()));
                                    });

                                    if let Some(servosrc_) = weak_servosrc_need.upgrade() {
                                        servosrc_.fire_pending_eos();
                                    }
                                    enough_data_.store(false, Ordering::Relaxed);
                                    let _ = notify!(observer_, PlayerEvent::NeedData);
                                })
                                .enough_data(move |_| {
                                    enough_data__.store(true, Ordering::Relaxed);
                                    let _ = notify!(observer__, PlayerEvent::EnoughData);
                                })
                                .seek_data(move |_, offset| {
                                    let Some(servosrc_) = weak_servosrc.upgrade() else {
                                        return false;
                                    };
                                    let (ret, ack_channel) = if servosrc_.set_seek_offset(offset) {
                                        let _ = notify!(
                                            observer___,
                                            PlayerEvent::SeekData(
                                                offset,
                                                seek_channel.lock().unwrap().sender()
                                            )
                                        );
                                        match seek_channel.lock().unwrap()._await() {
                                            Some((ret, ack_channel)) => (ret, Some(ack_channel)),
                                            None => (false, None),
                                        }
                                    } else {
                                        (true, None)
                                    };

                                    servosrc_.set_seek_done();
                                    if let Some(ack_channel) = ack_channel {
                                        // The receiver is dropped when the player
                                        // is torn down while the seek is still in
                                        // flight — a missing ack is benign (nobody
                                        // is waiting), panicking is not.
                                        let _ = ack_channel.send(());
                                    }
                                    ret
                                })
                                .build(),
                        );

                        PlayerSource::Seekable(servosrc)
                    },
                    StreamType::Stream => {
                        let media_stream_src = source
                            .dynamic_cast::<ServoMediaStreamSrc>()
                            .expect("Source element is expected to be a ServoMediaStreamSrc!");
                        let sender_clone = sender.clone();
                        is_ready_clone.call_once(|| {
                            let _ = notify!(sender_clone, Ok(()));
                        });
                        PlayerSource::Stream(media_stream_src)
                    },
                    StreamType::MediaSource => {
                        let mse = source
                            .dynamic_cast::<ServoMse>()
                            .expect("Source element is expected to be a ServoMse!");
                        // MSE data arrives only when the page appends, so the
                        // pipeline readiness handshake must not wait for data.
                        let sender_clone = sender.clone();
                        is_ready_clone.call_once(|| {
                            let _ = notify!(sender_clone, Ok(()));
                        });
                        PlayerSource::Mse(mse)
                    },
                };

                    inner.set_src(source);

                    None
                })
                .unwrap_or(None)
            });

            let error_handler_id =
                signal_adapter.connect_error(move |signal_adapter, error, _details| {
                    run_callback_guarded(|| {
                        let _ = notify!(sender_clone, Err(PlayerError::Backend(error.to_string())));
                        signal_adapter.play().stop();
                    });
                });

            // The startup pause is a preroll default, not an override: the
            // blocking source handshake above can complete after the media
            // element has already requested playback (autoplay), in which
            // case pausing here would wedge the pipeline in PAUSED forever —
            // the paused bookkeeping still reads false, so no future play()
            // is ever forwarded. Whether it lands before or after the play
            // request depends on stream configuration timing, which is why
            // the wedge is content-dependent (e.g. files with an audio track
            // configure more elements and lose the race). Only apply the
            // default when playback was not already requested.
            if inner.paused.get() {
                inner.player.pause();
            }

            (receiver, error_handler_id)
        };

        let result = receiver.recv().unwrap();
        glib::signal::signal_handler_disconnect(
            &inner.lock().unwrap().signal_adapter,
            error_handler_id,
        );
        result
    }
}

macro_rules! inner_player_proxy_getter {
    ($fn_name:ident, $return_type:ty, $default_value:expr_2021) => {
        fn $fn_name(&self) -> $return_type {
            if self.setup().is_err() {
                return $default_value;
            }

            let inner = self.inner.borrow();
            let inner = inner.as_ref().unwrap().lock().unwrap();
            inner.$fn_name()
        }
    };
}

macro_rules! inner_player_proxy {
    ($fn_name:ident, $return_type:ty) => {
        fn $fn_name(&self) -> Result<$return_type, PlayerError> {
            self.setup()?;
            let inner = self.inner.borrow();
            let mut inner = inner.as_ref().unwrap().lock().unwrap();
            inner.$fn_name()
        }
    };

    ($fn_name:ident, $arg1:ident, $arg1_type:ty) => {
        fn $fn_name(&self, $arg1: $arg1_type) -> Result<(), PlayerError> {
            self.setup()?;
            let inner = self.inner.borrow();
            let mut inner = inner.as_ref().unwrap().lock().unwrap();
            inner.$fn_name($arg1)
        }
    };

    ($fn_name:ident, $arg1:ident, $arg1_type:ty, $arg2:ident, $arg2_type:ty) => {
        fn $fn_name(&self, $arg1: $arg1_type, $arg2: $arg2_type) -> Result<(), PlayerError> {
            self.setup()?;
            let inner = self.inner.borrow();
            let mut inner = inner.as_ref().unwrap().lock().unwrap();
            inner.$fn_name($arg1, $arg2)
        }
    };
}

impl Player for GStreamerPlayer {
    fn set_mse_stream_shift(&self, shift: f64) {
        if self.setup().is_err() {
            return;
        }
        let inner = self.inner.borrow();
        if let Some(ref inner) = *inner {
            let i = inner.lock().unwrap();
            i.mse_stream_shift.set(shift);
            i.mse_drain.set_stream_shift(shift);
        }
    }

    inner_player_proxy!(play, ());
    inner_player_proxy!(pause, ());
    inner_player_proxy_getter!(paused, bool, DEFAULT_PAUSED);
    inner_player_proxy_getter!(can_resume, bool, DEFAULT_CAN_RESUME);
    inner_player_proxy!(stop, ());
    inner_player_proxy!(end_of_stream, ());
    inner_player_proxy!(set_input_size, size, u64);
    inner_player_proxy!(set_seekable, seekable, bool);
    inner_player_proxy!(set_mute, muted, bool);
    inner_player_proxy_getter!(muted, bool, DEFAULT_MUTED);
    inner_player_proxy!(set_playback_rate, playback_rate, f64);
    inner_player_proxy_getter!(playback_rate, f64, DEFAULT_PLAYBACK_RATE);
    inner_player_proxy!(push_data, data, Vec<u8>);
    fn push_data_track(
        &self,
        track: u64,
        total_tracks: u64,
        data: Vec<u8>,
    ) -> Result<(), PlayerError> {
        self.setup()?;
        let inner = self.inner.borrow();
        let mut inner = inner.as_ref().unwrap().lock().unwrap();
        inner.push_data_track(track, total_tracks, data)
    }

    fn resequence_track(&self, track: u64) -> Result<(), PlayerError> {
        self.setup()?;
        let inner = self.inner.borrow();
        let mut inner = inner.as_ref().unwrap().lock().unwrap();
        inner.resequence_track(track)
    }
    inner_player_proxy!(seek, time, f64);

    fn seek_with_direction(&self, time: f64, backward: bool) -> Result<(), PlayerError> {
        self.setup()?;
        let inner = self.inner.borrow();
        let mut inner = inner.as_ref().unwrap().lock().unwrap();
        inner.seek_directed(time, Some(backward))
    }
    inner_player_proxy!(set_volume, volume, f64);
    inner_player_proxy_getter!(volume, f64, DEFAULT_VOLUME);
    inner_player_proxy_getter!(buffered, Vec<Range<f64>>, DEFAULT_TIME_RANGES);
    inner_player_proxy_getter!(seekable, Vec<Range<f64>>, DEFAULT_TIME_RANGES);
    inner_player_proxy!(set_stream, stream, &MediaStreamId, only_stream, bool);
    inner_player_proxy!(set_audio_track, stream_index, i32, enabled, bool);
    inner_player_proxy!(set_video_track, stream_index, i32, enabled, bool);

    fn set_download_buffering_enabled(&self, enable: bool) -> Result<(), PlayerError> {
        // We can't use the default implementation because we need to set the
        // download_buffering_enabled flag before calling setup, which is where
        // the "download" flag is set on the pipeline. That has to happen before
        // the URI is set.
        self.download_buffering_enabled
            .store(enable, Ordering::Relaxed);
        self.setup()?;
        Ok(())
    }

    fn render_use_gl(&self) -> bool {
        self.render.lock().unwrap().is_gl()
    }
}

impl MediaInstance for GStreamerPlayer {
    fn get_id(&self) -> usize {
        self.id
    }

    fn mute(&self, val: bool) -> Result<(), MediaInstanceError> {
        self.set_mute(val).map_err(|_| MediaInstanceError)
    }

    fn suspend(&self) -> Result<(), MediaInstanceError> {
        self.pause().map_err(|_| MediaInstanceError)
    }

    fn resume(&self) -> Result<(), MediaInstanceError> {
        if !self.can_resume() {
            return Ok(());
        }

        self.play().map_err(|_| MediaInstanceError)
    }
}

impl Drop for GStreamerPlayer {
    fn drop(&mut self) {
        let live = LIVE_PLAYERS.fetch_sub(1, Ordering::Relaxed) - 1;
        eprintln!("[playercensus] - id={} live={live}", self.id);
        let _ = self.stop();
        let (tx_ack, rx_ack) = mpsc::channel();
        let _ = self
            .backend_chan
            .lock()
            .unwrap()
            .send(BackendMsg::Shutdown {
                context: self.context_id,
                id: self.id,
                tx_ack,
            });
        let _ = rx_ack.recv();
        // We dispose the GstPlay from this thread while we still have a
        // reference, so that the GstPlay thread join happens here. Otherwise,
        // if the last reference was held by a GstPlay message being posted, the
        // GstPlay dispose would be done from its own thread and it would be
        // freed while still in use. Besides, the seek_data can be blocked
        // waiting for the script thread, which is this one, busy disposing the
        // player. We release it first so that the join does not wait forever.
        if let Some(inner) = self.inner.borrow_mut().take() {
            let seek_lock = inner.lock().unwrap().seek_lock.take();
            let player = inner.lock().unwrap().player.clone();
            let (ack_sender, _ack_receiver) =
                generic_channel::channel::<()>().expect("Couldn't create IPC channel");
            if let Some(seek_lock) = seek_lock {
                let _ = seek_lock.lock_channel.send((false, ack_sender));
            }
            // This code below can be reverted once we ensure we are using the
            // code at
            // https://gitlab.freedesktop.org/gstreamer/gstreamer/-/merge_requests/13022
            // SAFETY: nobody uses the player after this moment. Handlers keep weak refs.
            //
            // That safety claim is sometimes FALSE in practice: bus messages or
            // signal emissions still in flight can hold references during
            // teardown (video-heavy feeds churning players on scroll hit this —
            // crash signature: gst_bus_set_flushing / g_object_ref
            // '!object_already_finalized' assertions then SIGSEGV in the script
            // thread). When the dragons condition is detected we therefore
            // INTENTIONALLY LEAK the player instead of disposing it: a bounded
            // memory cost per torn-down video in exchange for eliminating the
            // use-after-finalize crash class. The leak is a handful of pipeline
            // objects per video element, not frame data. Revert to unconditional
            // dispose once the upstream MR13022 lifecycle fix is in.
            let inner_refs = Arc::strong_count(&inner);
            let play_refs = player.ref_count();
            if inner_refs > 1 || play_refs > 1 {
                LEAKED_PLAYERS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                eprintln!(
                    "[playerleak] intentionally leaking player (inner refs {}, play refs {}); total leaked {}",
                    inner_refs,
                    play_refs,
                    LEAKED_PLAYERS.load(std::sync::atomic::Ordering::Relaxed)
                );
                // Do NOT dispose now — but do not leak permanently either:
                // the blocking refs are transient in-flight bus messages, so
                // queue for deferred dispose once they drain (sec1zt86).
                // Only the player is queued: inner contains the signal adapter
                // which itself holds a strong glib ref on the play object —
                // queuing inner would pin the object through our own queue and
                // the refcount would never drain (sec1zt87 mechanism).
                drop(inner);
                queue_deferred_dispose(player);
                return;
            }
            unsafe {
                player.run_dispose();
            }
            drop(inner);
        }
    }
}

#[cfg(test)]
mod media_clock_tests {
    use super::MediaClock;

    #[test]
    fn wall_rate_advance() {
        let mut clock = MediaClock::new();
        clock.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let pos = clock.now();
        assert!(
            (pos - 0.1).abs() < 0.03,
            "playing clock should advance at wall rate, got {pos}"
        );
    }

    #[test]
    fn pause_freezes() {
        let mut clock = MediaClock::new();
        clock.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(60));
        clock.set_playing(false);
        let frozen = clock.now();
        std::thread::sleep(std::time::Duration::from_millis(80));
        assert_eq!(
            clock.now(),
            frozen,
            "paused clock must not advance"
        );
        // resume continues from the frozen position, not from zero
        clock.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        let pos = clock.now();
        assert!(
            pos > frozen && pos < frozen + 0.09,
            "resume should continue from frozen pos {frozen}, got {pos}"
        );
    }

    #[test]
    fn seek_reanchors() {
        let mut clock = MediaClock::new();
        clock.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(50));
        clock.reanchor(42.0);
        let pos = clock.now();
        assert!(
            (pos - 42.0).abs() < 0.03,
            "clock should read the seek target immediately, got {pos}"
        );
        std::thread::sleep(std::time::Duration::from_millis(50));
        assert!(
            clock.now() > 42.0,
            "clock should advance forward from the anchor"
        );
    }

    #[test]
    fn rate_scales_advance() {
        let mut clock = MediaClock::new();
        clock.set_playing(true);
        clock.set_rate(2.0);
        std::thread::sleep(std::time::Duration::from_millis(100));
        let pos = clock.now();
        assert!(
            (pos - 0.2).abs() < 0.06,
            "2x rate should double the advance, got {pos}"
        );
    }

    #[test]
    fn idempotent_transitions() {
        let mut clock = MediaClock::new();
        clock.set_playing(true);
        std::thread::sleep(std::time::Duration::from_millis(30));
        let before = clock.now();
        clock.set_playing(true); // no-op must not re-anchor
        assert!(
            (clock.now() - before).abs() < 0.01,
            "redundant play must not disturb the clock"
        );
    }
}
