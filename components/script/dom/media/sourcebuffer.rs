/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;
use std::collections::VecDeque;

use sha2::{Digest, Sha256};

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::num::Finite;
use script_bindings::reflector::reflect_dom_object_with_proto;

use crate::dom::bindings::codegen::Bindings::SourceBufferBinding::{
    AppendMode, SourceBufferMethods,
};
use crate::dom::bindings::codegen::UnionTypes::ArrayBufferViewOrArrayBuffer;
use crate::dom::bindings::error::{Error, ErrorResult, Fallible};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::bindings::refcounted::Trusted;
use crate::dom::event::{Event, EventBubbles, EventCancelable};
use crate::dom::eventtarget::EventTarget;
use stylo_atoms::Atom;
use crate::dom::globalscope::GlobalScope;
use crate::dom::timeranges::{TimeRanges, TimeRangesContainer};

#[dom_struct]
pub(crate) struct SourceBuffer {
    eventtarget: EventTarget,
    mime_type: DOMString,
    updating: Cell<bool>,
    mode: Cell<AppendMode>,
    timestamp_offset: Cell<f64>,
    /// The continuation-rebase shift applied to the most recent append's
    /// bytes — needed to index buffered ranges back in the original media
    /// namespace (sec-win21).
    last_applied_rebase_shift: Cell<f64>,
    buffered: script_bindings::cell::DomRefCell<TimeRangesContainer>,
    /// Cached init segment (bytes before the first media cluster/moof), needed
    /// to re-sequence the demuxer after a seek reset — post-seek appends from
    /// real players are media-only and a fresh demuxer can't decode them.
    init_cache: script_bindings::cell::DomRefCell<Vec<u8>>,
    /// Full-content fingerprints of recently accepted append payloads.
    /// MSE overlap rules make exact retransmissions idempotent; concatenating
    /// them byte-for-byte instead corrupts the demuxer stream and multiplies
    /// decode work (measured YouTube SABR retransmission bursts).
    #[ignore_malloc_size_of = "fixed-size digest keys, bounded small cache"]
    recent_append_fingerprints: script_bindings::cell::DomRefCell<VecDeque<([u8; 32], usize)>>,
    /// Tail of the accepted byte stream used to remove byte-identical
    /// overlapping retransmission prefixes before they reach the demuxer.
    /// Two MiB covers the multi-minute lower-bitrate audio horizons measured
    /// in YouTube retransmission bursts while remaining small versus video
    /// decode memory.
    append_tail: script_bindings::cell::DomRefCell<Vec<u8>>,
    /// Set by seek: the next append must re-feed the cached init first.
    needs_init_refeed: std::cell::Cell<bool>,
    /// Set when a re-attach replay targets a never-initialized pipeline.
    force_init_refeed_flag: std::cell::Cell<bool>,
    /// fmp4 contiguity bridging: start of the most recently indexed fragment.
    /// A fragment's true end is only known when the NEXT fragment's tfdt
    /// arrives (single-fragment appends otherwise fall back to a fixed 1s
    /// span, fragmenting the index into 1s islands with multi-second holes —
    /// the livestream starvation pattern sec1zt437).
    last_fmp4_start: std::cell::Cell<f64>,
    last_append_end: std::cell::Cell<f64>,
    /// Container sniff: 0 unknown, 1 webm, 2 fmp4. Sticky once set —
    /// lets the append path skip whole-container scans that can never
    /// match (webm vint-scanning fmp4 bytes is pure waste).
    container_kind: std::cell::Cell<u8>,
    /// Continuation-rebase shift: stream namespace pts = orig pts + shift.
    /// Replaced (not accumulated) on each backward seek; applied to refed
    /// bytes AND all subsequent appends so the demuxer only ever sees a
    /// forward-monotonic timeline. Position reporting subtracts it.
    stream_shift: std::cell::Cell<f64>,
    seek_pre_pos: std::cell::Cell<f64>,
    has_fmp4_start: std::cell::Cell<bool>,
    /// Sequence-mode timeline end: the highest indexed end timestamp
    /// (post-rebase) of everything appended so far. Per the MSE prepare-append
    /// algorithm, sequence-mode appends are placed contiguously at this point
    /// regardless of the timestamps the encoder put in the fragments —
    /// chunked live streams (twitch) carry non-monotonic or resetting native
    /// tfdts, and without the rebase the demuxer emits pts chaos that wedges
    /// playback after the first second (sec1zt549).
    seq_append_end: std::cell::Cell<f64>,
    track_id: Cell<u64>,
    media_source: script_bindings::cell::DomRefCell<Option<Dom<crate::dom::media::mediasource::MediaSource>>>,
    /// Streaming webm indexer — parses the concatenated byte stream with
    /// cross-append state, immune to clusters split across appendBuffer calls.
    webm_indexer: script_bindings::cell::DomRefCell<crate::dom::media::ebml::WebmIndexer>,
    /// Retained media fragments (start_secs, end_secs, bytes) — the MSE-spec
    /// behavior: appended data persists across seeks, so a backward seek into
    /// buffered media needs NO new appends from the page. The push pipeline
    /// genuinely discards everything on seek reset, so the engine must own
    /// retention and re-feed. Without this, spec-correct players (youtube)
    /// never re-append post-seek and playback starves (sec1zt119/123).
    retained: script_bindings::cell::DomRefCell<Vec<(f64, f64, Vec<u8>)>>,
    /// Cluster/moof-aligned re-feed chunks computed at seek time. Appends are
    /// not cluster-aligned, so re-feeding per-append bytes hands the demuxer
    /// a mid-cluster guillotined stream it parses as garbage (sec1zt126 —
    /// "reading large block of size 98144024"). Chunks are cut exactly on
    /// cluster/moof boundaries instead.
    refeed_queue: script_bindings::cell::DomRefCell<std::collections::VecDeque<Vec<u8>>>,
    /// Wall-clock anchor for the post-seek refeed settle window — set in
    /// handle_seek. Turn-counting cannot measure time on an idle event loop.
    seek_instant: script_bindings::cell::DomRefCell<Option<std::time::Instant>>,
    /// Discontinuity resequence owed to the engine: set by abort()/new-init
    /// detection, consumed on the next push — by then the player exists
    /// (early aborts fire before registration, and the mark must precede
    /// the new stream's init bytes).
    pending_resequence: std::cell::Cell<bool>,
}

/// Cap on retained media bytes per track — mirrors the engine-side appsrc
/// queue cap. Eviction drops the oldest-ending fragments first, which matches
/// what playback consumes first.
const MAX_RETAINED_BYTES: usize = 48 * 1024 * 1024;

fn kmp_table(pattern: &[u8]) -> Vec<usize> {
    let mut table = vec![0; pattern.len()];
    let mut matched = 0;
    let mut index = 1;
    while index < pattern.len() {
        if pattern[index] == pattern[matched] {
            matched += 1;
            table[index] = matched;
            index += 1;
        } else if matched != 0 {
            matched = table[matched - 1];
        } else {
            index += 1;
        }
    }
    table
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() {
        return true;
    }
    if needle.len() > haystack.len() {
        return false;
    }
    let table = kmp_table(needle);
    let mut matched = 0;
    for byte in haystack {
        while matched != 0 && needle[matched] != *byte {
            matched = table[matched - 1];
        }
        if needle[matched] == *byte {
            matched += 1;
            if matched == needle.len() {
                return true;
            }
        }
    }
    false
}

fn suffix_prefix_overlap(tail: &[u8], incoming: &[u8]) -> usize {
    let length = tail.len().min(incoming.len());
    if length == 0 {
        return 0;
    }
    let prefix = &incoming[..length];
    let table = kmp_table(prefix);
    let mut matched = 0;
    for byte in tail {
        while (matched == prefix.len() || (matched != 0 && prefix[matched] != *byte)) && matched != 0 {
            matched = table[matched - 1];
        }
        if prefix[matched] == *byte {
            matched += 1;
        }
    }
    matched.min(length)
}

impl SourceBuffer {
    fn queue_append_complete(&self) {
        self.updating.set(true);
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_append_complete_events: move |cx| {
                let this = this.root();
                this.fire_simple_event_cx(cx, Atom::from("updatestart"));
                this.fire_simple_event_cx(cx, Atom::from("update"));
                this.updating.set(false);
                this.fire_simple_event_cx(cx, Atom::from("updateend"));
            }));
    }

    fn new_inherited(mime_type: DOMString, _buffered: &TimeRanges) -> SourceBuffer {
        SourceBuffer {
            eventtarget: EventTarget::new_inherited(),
            mime_type,
            updating: Cell::new(false),
            mode: Cell::new(AppendMode::Segments),
            timestamp_offset: Cell::new(0.0),
            last_applied_rebase_shift: Cell::new(0.0),
            buffered: script_bindings::cell::DomRefCell::new(TimeRangesContainer::default()),
            init_cache: script_bindings::cell::DomRefCell::new(Vec::new()),
            recent_append_fingerprints: script_bindings::cell::DomRefCell::new(VecDeque::new()),
            append_tail: script_bindings::cell::DomRefCell::new(Vec::new()),
            needs_init_refeed: std::cell::Cell::new(false),
            force_init_refeed_flag: std::cell::Cell::new(false),
            last_fmp4_start: std::cell::Cell::new(0.0),
            last_append_end: std::cell::Cell::new(0.0),
            container_kind: std::cell::Cell::new(0),
            stream_shift: std::cell::Cell::new(0.0),
            seek_pre_pos: std::cell::Cell::new(0.0),
            has_fmp4_start: std::cell::Cell::new(false),
            seq_append_end: std::cell::Cell::new(0.0),
            media_source: script_bindings::cell::DomRefCell::new(None),
            track_id: Cell::new(0),
            webm_indexer: script_bindings::cell::DomRefCell::new(crate::dom::media::ebml::WebmIndexer::new()),
            retained: script_bindings::cell::DomRefCell::new(Vec::new()),
            refeed_queue: script_bindings::cell::DomRefCell::new(std::collections::VecDeque::new()),
            seek_instant: script_bindings::cell::DomRefCell::new(None),
            pending_resequence: std::cell::Cell::new(false),
        }
    }

    pub(crate) fn new(
        cx: &mut JSContext,
        global: &GlobalScope,
        mime_type: DOMString,
    ) -> DomRoot<SourceBuffer> {
        let buffered = TimeRanges::new(cx, global, TimeRangesContainer::default());
        reflect_dom_object_with_proto(
            cx,
            Box::new(SourceBuffer::new_inherited(mime_type, &buffered)),
            global,
            None,
        )
    }

    /// MSE seek support: the pipeline's flush+reset genuinely drops all
    /// pipelined media, but the RETAINED fragment cache survives — re-feed it
    /// so spec-correct players (which never re-append, since per spec buffered
    /// data persists across seeks) keep playing. The buffered index is kept
    /// intact: it describes the retention, and the re-feed restores exactly
    /// what it promises. The re-feed itself retries as a task chain because
    /// the engine pipeline reset is asynchronous — pushes landing mid-reset
    /// are rejected by the not-yet-playing appsrc.
    pub(crate) fn handle_seek(&self, seek_target: f64) {
        self.handle_seek_from(seek_target, seek_target);
    }

    pub(crate) fn handle_seek_from(&self, seek_target: f64, pre_seek_pos: f64) {
        self.needs_init_refeed.set(true);
        self.recent_append_fingerprints.borrow_mut().clear();
        self.append_tail.borrow_mut().clear();
        self.webm_indexer.borrow_mut().reset();
        self.seek_pre_pos.set(pre_seek_pos);
        self.prepare_cluster_aligned_refeed(seek_target);
        *self.seek_instant.borrow_mut() = Some(std::time::Instant::now());
        self.refeed_retained(seek_target, 0, 0);
    }

    /// Concatenate retained fragments in time order, scan for cluster/moof
    /// boundaries, and cut the re-feed exactly on them. Concatenation order
    /// matters: players append in stream order, so time-sorted fragments
    /// reconstruct the original byte stream (gaps from forward seeks and
    /// eviction aside — the boundary scan degrades gracefully there because
    /// the first boundary after the seek target still demuxes).
    fn prepare_cluster_aligned_refeed(&self, seek_target: f64) {
        // NO time-sort: insertion order is append order is byte order.
        // Sorting by scanned timekeys scrambled contiguous fragments whenever
        // keys were missing or duplicated — the round-8 byte-stream scramble.
        let frags: Vec<(f64, f64, Vec<u8>)> = self.retained.borrow().clone();
        let mut stream = Vec::new();
        for (_, _, bytes) in &frags {
            stream.extend_from_slice(bytes);
        }
        if stream.is_empty() {
            return;
        }
        // Init recovery (sec-media): real players evict behind-playback ranges
        // aggressively, and the eviction can carry away the fragment that held
        // the stream init — the concatenated re-feed then starts with raw
        // cluster bytes and the demuxer dies at byte zero (measured on youtube:
        // ffprobe 'EBML header parsing failed' on the refed stream). Players
        // re-append init on quality switches and internal seeks, so a valid
        // header usually survives in some later fragment — scan for it and
        // force-prepend.
        if stream.len() >= 4 && stream[..4] != [0x1A, 0x45, 0xDF, 0xA3] {
            let magic = [0x1Au8, 0x45, 0xDF, 0xA3];
            let mut found = None;
            for i in 0..stream.len().saturating_sub(4) {
                if stream[i..i + 4] == magic {
                    found = Some(i);
                    break;
                }
            }
            if let Some(pos) = found {
                if let Some(init_end) = webm_init_len(&stream[pos..]) {
                    let init_bytes = stream[pos..pos + init_end].to_vec();
                    let mut fixed = init_bytes;
                    fixed.extend_from_slice(&stream);
                    stream = fixed;
                    eprintln!("[mse-refeed] init recovered from offset {} len {}", pos, init_end);
                }
            }
        }
        // Boundary scan: webm clusters first, fmp4 moofs as fallback — the two
        // container families youtube actually uses.
        let mut full = crate::dom::media::ebml::scan_cluster_full(&stream);
        // Time-sorted deduplicated emission (sec-media): players re-append
        // overlapping fragments on rebuffering and quality switches, so the
        // concatenated cache interleaves overlapping generations -- measured
        // on youtube: timecodes restart mid-stream and zero-timecode duplicate
        // clusters interleave with ascending ones, killing the demuxer. The
        // correct refeed is a monotonic time sequence: scan all clusters,
        // emit them in ascending timecode order, dropping exact-millisecond
        // duplicates (keeping the first occurrence). Cluster byte ranges use
        // the next scanned cluster as the end boundary, so trailing fragment
        // bytes travel with their cluster. Rescan after rebuild.
        {
            let n = full.len();
            if n > 1 {
                let first_off = full[0].0;
                let mut entries: Vec<(u64, usize, usize, usize)> = Vec::new();
                for i in 0..n {
                    let off = full[i].0;
                    let end = if i + 1 < n { full[i + 1].0 } else { stream.len() };
                    let key = (full[i].1 * 1000.0).round() as u64;
                    entries.push((key, off, end, i));
                }
                let mut sorted = entries.clone();
                sorted.sort_by_key(|(key, _, _, i)| (*key, *i));
                let mut rebuilt: Vec<u8> = Vec::with_capacity(stream.len());
                rebuilt.extend_from_slice(&stream[..first_off]);
                let mut seen = std::collections::HashSet::new();
                let mut emitted = 0usize;
                for (key, off, end, _) in &sorted {
                    if !seen.insert(*key) {
                        continue;
                    }
                    rebuilt.extend_from_slice(&stream[*off..*end]);
                    emitted += 1;
                }
                if emitted != n {
                    eprintln!(
                        "[mse-refeed] time-sorted dedupe: {} clusters -> {} emitted, {} -> {} bytes",
                        n,
                        emitted,
                        stream.len(),
                        rebuilt.len()
                    );
                }
                stream = rebuilt;
                full = crate::dom::media::ebml::scan_cluster_full(&stream);
            }
        }
        let has_timecodes = full.iter().any(|(_, tc, _, _)| *tc > 0.0);
        let boundaries: Vec<(usize, f64)> = if !full.is_empty() {
            full.iter().map(|(off, tc, _, _)| (*off, *tc)).collect()
        } else {
            // fmp4: pair each moof with its tfdt decode time so the re-feed
            // starts at the fragment containing the seek target. The previous
            // zero-timecode fallback forced start_idx=0 — every seek re-fed
            // the ENTIRE retention from byte zero (measured: 43MB for a +2s
            // seek), and since the injected post-seek segment starts at the
            // target, every re-fed frame landed before it and was clipped —
            // the post-seek consumption wedge (sec1zt555). Timestamps are NOT
            // rewritten for fmp4: the no-cycle pipeline keeps its running
            // time, so original tfdts are already correct on the continuous
            // media timeline.
            let init_for_scan = self.init_cache.borrow().clone();
            crate::dom::media::ebml::scan_moof_tfdt(&stream, &init_for_scan)
        };
        if boundaries.is_empty() {
            return;
        }
        // The re-feed starts at the last boundary at-or-before the seek target:
        // the cluster containing the target began before it, and a demuxer
        // must see the whole cluster. For moofs (timecode 0) start at the first
        // boundary — moof ordering is chronological in practice.
        let start_idx = if boundaries.iter().any(|(_, tc)| *tc > 0.0) {
            let idx = boundaries
                .iter()
                .rposition(|(_, tc)| *tc <= seek_target && *tc > 0.0)
                .unwrap_or(0);
            idx
        } else {
            0
        };
        let start_off = boundaries[start_idx].0;
        // Continuation-rebase for fmp4 (position-correctness slice): refed
        // media must continue the stream forward-monotonically rather than
        // jump backward to original timestamps — qtdemux's running-time
        // segment cannot represent backward jumps, so unrebased refed frames
        // play pts-blind with incoherent position. Uniform affine model:
        // stream_pts = orig + shift; shift continues the stream from the
        // pre-seek position (in stream namespace) and the SAME shift applies
        // to all subsequent appends, so position reporting can subtract one
        // value everywhere.
        if !has_timecodes && !full.iter().any(|(_, tc, _, _)| *tc > 0.0) {
            // fmp4 path: boundary timecodes are original media seconds
            let first_refed = boundaries[start_idx].1;
            if first_refed > 0.0 || start_idx > 0 {
                let continuation = self.seek_pre_pos.get() + self.stream_shift.get();
                // No-op-when-already-forward: when retention does not cover
                // the seek target (sparse boot windows, eviction), the first
                // refed bytes can sit far ahead of the continuation point.
                // They are already forward-monotonic under the existing shift,
                // and rebasing them down to the presentation position would
                // drive the shift negative — corrupting position mapping for
                // all future appends. Keeping the shift preserves decode order;
                // the position jump to the first available content is inherent
                // to the missing range either way.
                if first_refed + self.stream_shift.get() >= continuation {
                    eprintln!(
                        "[mse-refeed] rebase skipped: first_refed={:.2} already forward under shift {:.2} (continuation {:.2})",
                        first_refed, self.stream_shift.get(), continuation
                    );
                } else {
                let new_shift = continuation - first_refed;
                let delta = new_shift - self.stream_shift.get();
                if delta.abs() > 0.001 {
                    crate::dom::media::ebml::rewrite_tfdt_offsets(
                        &mut stream,
                        new_shift,
                        &self.init_cache.borrow(),
                    );
                    eprintln!(
                        "[mse-refeed] continuation-rebase: first_refed={:.2} continuation={:.2} shift {:.2}->{:.2}",
                        first_refed, continuation, self.stream_shift.get(), new_shift
                    );
                    self.stream_shift.set(new_shift);
                    // Push the shift to the player so position reporting and
                    // seek decisions map back to media time (media = raw - shift).
                    if let Some(ref ms) = *self.media_source.borrow() {
                        ms.set_stream_shift(new_shift);
                    }
                }
                }
            }
        }
        // Timestamp re-basing (sec1zt128/129): the refed clusters carry their
        // ORIGINAL timecodes, but the post-reset pipeline restarts at zero —
        // the collision drops/clips frames in the overlap region (the Swiss-
        // cheese holes) and restarts pts at 0. Rewrite each refed cluster's
        // timecode in place: new = seek_target + (orig - first_refed_orig),
        // producing a contiguous stream that starts exactly at the target.
        // Rewrites are same-length big-endian into the existing timecode
        // element, so stream length and all offsets are preserved. A cluster
        // whose value doesn't fit its element size is left as-is (rare —
        // youtube uses 4+ byte timecodes).
        if has_timecodes {
            let mut rewritten = 0u32;
            let base_tc = full[start_idx].1;
            let _target_ms = (seek_target * 1000.0).round() as u64;
            let first_ms = (base_tc * 1000.0).round() as u64;
            for (idx, (_, tc, coff, csize)) in full.iter().enumerate() {
                if idx < start_idx || *csize == 0 {
                    continue;
                }
                let orig_ms = (*tc * 1000.0).round() as u64;
                // Zero-rebase, not target-relative (sec-media): the cycle
                // design restarts the pipeline clock at zero, so refed frames
                // stamped at the seek target sit hundreds of seconds in the
                // pipeline's future and never render — the backwards-seek
                // freeze. Position reporting is corrected separately by the
                // player-side mse_position_offset, so media time must start
                // at zero here.
                let delta = orig_ms.saturating_sub(first_ms);
                let new_val = delta;
                let max_val = if *csize >= 8 {
                    u64::MAX
                } else {
                    (1u64 << (*csize as u32 * 8)) - 1
                };
                if new_val <= max_val && *coff + *csize <= stream.len() {
                    let bytes = new_val.to_be_bytes();
                    stream[*coff..*coff + *csize]
                        .copy_from_slice(&bytes[8 - *csize..]);
                    rewritten += 1;
                }
            }
        }
        if has_timecodes {
            let scanned: Vec<String> = full
                .iter()
                .map(|(off, tc, coff, csize)| format!("off={} tc={:.3} coff={} csize={}", off, tc, coff, csize))
                .collect();
            eprintln!("[mse-refeed] scan detail: {}", scanned.join(" | "));
        }
        // Diagnostic dump: the exact bytes about to be refed, post-rewrite.
        // The offline sim validates the ALGORITHM but corruption fires live —
        // the divergence must be in the live inputs. /tmp is fine: diagnostic
        // only, not user evidence. FFprobe this file and diff against the sim.
        if std::env::var("SERVO_MSE_REFEED_DUMP").is_ok() {
            let dump_path = format!(
                "/tmp/mse-refeed-dump-{}-track{}.webm",
                seek_target,
                self.track_id.get()
            );
            {
                // Dump the FULL stream from byte zero: slicing at the first
                // refed cluster drops the init segment, so ffprobe on the
                // slice measures a dump artifact rather than what the demuxer
                // actually receives (gotcha cost a full investigation round).
                // Per-track filenames + no overwrite guard: the failing
                // track's stream must actually be captured.
                let _ = std::fs::write(&dump_path, &stream);
                eprintln!("[mse-refeed] dumped {} bytes to {}", stream.len(), dump_path);
            }
        }
        // Cut chunk boundaries: each boundary offset at-or-after start, plus
        // end-of-stream. Group clusters into pushes of at most ~1.5MB so the
        // engine per-track quota isn't blown.
        let mut cuts: Vec<usize> = boundaries[start_idx..]
            .iter()
            .map(|(off, _)| *off)
            .collect();
        cuts.push(stream.len());
        const MAX_CHUNK: usize = 1536 * 1024;
        let mut chunks: std::collections::VecDeque<Vec<u8>> = std::collections::VecDeque::new();
        let mut cur: Vec<u8> = Vec::new();
        for w in cuts.windows(2) {
            let (a, b) = (w[0], w[1]);
            if b <= a || a < start_off {
                // the first window starts exactly at start_off by construction;
                // later ones are contiguous
            }
            if b > a {
                if !cur.is_empty() && cur.len() + (b - a) > MAX_CHUNK {
                    chunks.push_back(std::mem::take(&mut cur));
                }
                cur.extend_from_slice(&stream[a..b]);
            }
        }
        if !cur.is_empty() {
            chunks.push_back(cur);
        }
        // Init segment rides ahead of the first media chunk so the fresh
        // demuxer sees stream headers (post-reset demuxer state is blank) —
        // but ONLY if it isn't already there: retained fragment 0 holds the
        // original first append, which itself begins with the init bytes, and
        // prepending a second copy produces init+init+media — the exact
        // garbage the demuxer chokes on (sec1zt128: "large block of size
        // 1794238142" — a duplicated-ebml-header length misread).
        // Plain-continuation design (sec1zt575): do NOT prepend init for fmp4
        // — the pipeline demuxer never resets, so the stream must continue as
        // pure media fragments; a mid-stream moov is exactly what breaks
        // qtdemux's live track table. Webm init recovery above is container-
        // specific and unaffected.
        let is_fmp4 = fmp4_init_len(&stream).is_some() ||
            stream.windows(4).any(|w| w == b"moof");
        // Post-EOS exception to the no-fmp4-init rule (sec-media-loop): the
        // design assumption "the pipeline demuxer never resets" is violated
        // exactly when the stream declared endOfStream — the first refed
        // push flush-resets the appsrc EOS terminality and the flush wipes
        // qtdemux's push-mode parse state, after which bare moof/mdat bytes
        // are unparseable and every refed frame is discarded (measured on an
        // 8s looping fmp4 clip: zero video samples post-seek, playback
        // starving at the tail of iteration two). When the MediaSource is
        // Ended the init MUST ride ahead — the demuxer genuinely needs
        // headers — and the mid-stream-moov hazard does not apply because
        // the flush already reset the track table.
        let fmp4_post_eos = is_fmp4 &&
            (self.force_init_refeed_flag.replace(false) ||
                self.media_source
                    .borrow()
                    .as_ref()
                    .map(|ms| ms.is_ended())
                    .unwrap_or(false));
        let init = self.init_cache.borrow().clone();
        if !init.is_empty() && (!is_fmp4 || fmp4_post_eos) {
            let already = chunks
                .front()
                .map(|first| first.len() >= init.len() && first[..init.len()] == init[..])
                .unwrap_or(false);
            if !already {
                if let Some(first) = chunks.front_mut() {
                    let mut joined = init.clone();
                    joined.extend_from_slice(first);
                    *first = joined;
                }
            }
        }
        // Instrumentation (sec1zt129): the offline byte-level refeed validates
        // clean (ffprobe/ffprobe-decode on a simulated stream) yet the live
        // demuxer reports corruption — the divergence is in WHAT actually gets
        // delivered, so log exactly that.
        let first_hex: String = chunks
            .front()
            .map(|c| c[..c.len().min(48)].iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(""))
            .unwrap_or_default();
        eprintln!(
            "[mse-refeed] prep target={} frags={} streamlen={} boundaries={} start_idx={} chunks={} first48={}",
            seek_target,
            frags.len(),
            stream.len(),
            boundaries.len(),
            start_idx,
            chunks.len(),
            first_hex
        );
        *self.refeed_queue.borrow_mut() = chunks;
    }

    /// Push init + retained fragments one at a time, in time order, each as a
    /// chained task. Per-fragment pushes matter: the engine enforces a per-
    /// track byte quota and a single mega-push of the whole retention would
    /// exceed it and permanently fail. Failures retry the same fragment —
    /// early attempts commonly land while the pipeline is mid-reset (not-yet-
    /// playing appsrcs reject) or momentarily full (backpressure drains as
    /// playback resumes). Each chain link yields the event loop.
    fn refeed_retained(&self, seek_target: f64, _fragment_index: usize, retries: u32) {
        if retries >= 400 {
            return;
        }
        // Reset-settle delay: the gstreamer pipeline reset cycles on a detached
        // thread, and pushes landing mid-reset are silently dropped by the
        // flushing appsrc with NO feedback to script — the push call reports
        // success because it only means "handed to the media thread" (verified
        // sec1zt124). Burn the first ~90 event-loop turns (~1.5s at 60fps)
        // before the first chunk so the state cycle has completed.
        // Wall-clock settle, NOT turn counting: media_element_task_source
        // tasks run back-to-back on an idle loop, so 90 turns can elapse in
        // milliseconds — the turn-count version of this never actually
        // waited, and the first refeed chunk landed in the mid-teardown
        // pipeline (round-5 ordering anomaly: push before ready/restore).
        if _fragment_index == 0 && !self.refeed_queue.borrow().is_empty() {
            let elapsed = self
                .seek_instant
                .borrow()
                .map(|t| t.elapsed().as_millis())
                .unwrap_or(u128::MAX);
            // The settle exists solely for the pipeline state cycle: with the
            // no-cycle default the pipeline is never reset, pushes flow through
            // live-edge seeks fine, and the 1.5s stall only delays real appends
            // — at ad transitions this is directly user-visible (rank-3,
            // sec1zt609). Gate it on the cycle mode it was designed for.
            if elapsed < 1500 && std::env::var("SERVO_MSE_CYCLE").is_ok() {
                let this = Trusted::new(self);
                self.global()
                    .task_manager()
                    .media_element_task_source()
                    .queue(task!(mse_refeed_settle: move |_cx| {
                        let this = this.root();
                        // retries stays 0 during settling: the re-poll chain
                        // runs back-to-back, so counting re-polls toward the
                        // 400-cap exhausts it in milliseconds — long before
                        // the wall-clock window — and the chain silently died
                        // with zero bytes delivered (round-6 regression).
                        this.refeed_retained(seek_target, 0, 0);
                    }));
                return;
            }
        }
        let chunk = self.refeed_queue.borrow_mut().pop_front();
        let Some(bytes) = chunk else {
            return;
        };
        let pushed = if let Some(ref ms) = *self.media_source.borrow() {
            ms.push_appended_data(self.track_id.get(), bytes.clone())
        } else {
            false
        };
        if !pushed {
            // push failure — put the chunk back and retry after a yield
            self.refeed_queue.borrow_mut().push_front(bytes);
        }
        if self.refeed_queue.borrow().is_empty() && pushed {
            if let Some(ref ms) = *self.media_source.borrow() {
                ms.resignal_eos_if_refeeds_complete();
            }
            return;
        }
        let next_retries = if pushed { 90 } else { retries + 1 };
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_refeed_retry: move |_cx| {
                let this = this.root();
                this.refeed_retained(seek_target, 1, next_retries);
            }));
    }

    pub(crate) fn force_init_refeed(&self) {
        self.force_init_refeed_flag.set(true);
    }

    pub(crate) fn retained_is_empty(&self) -> bool {
        self.retained.borrow().is_empty()
    }

    pub(crate) fn refeed_pending(&self) -> bool {
        !self.refeed_queue.borrow().is_empty()
    }

    pub(crate) fn buffered_ranges(&self) -> Vec<(f64, f64)> {
        let mut out = Vec::new();
        let ranges = self.buffered.borrow();
        for i in 0..ranges.len() {
            if let (Ok(start), Ok(end)) = (ranges.start(i), ranges.end(i)) {
                out.push((start, end));
            }
        }
        out
    }

    pub(crate) fn fire_simple_event_cx(&self, cx: &mut JSContext, name: Atom) {
        let event = Event::new(
            cx,
            &self.global(),
            name,
            EventBubbles::DoesNotBubble,
            EventCancelable::NotCancelable,
        );
        event.upcast::<Event>().fire(cx, self.upcast());
    }

    pub(crate) fn set_track_id(&self, track: u64) {
        self.track_id.set(track);
    }

    pub(crate) fn set_media_source(&self, ms: &crate::dom::media::mediasource::MediaSource) {
        *self.media_source.borrow_mut() = Some(Dom::from_ref(ms));
    }

    pub(crate) fn mime_type(&self) -> String {
        self.mime_type.str().to_string()
    }
}

impl SourceBufferMethods<crate::DomTypeHolder> for SourceBuffer {
    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-mode>
    fn GetMode(&self) -> Fallible<AppendMode> {
        Ok(self.mode.get())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-mode>
    fn SetMode(&self, value: AppendMode) -> ErrorResult {
        self.mode.set(value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-updating>
    fn Updating(&self) -> bool {
        self.updating.get()
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-buffered>
    fn Buffered(&self, cx: &mut JSContext) -> DomRoot<TimeRanges> {
        TimeRanges::new(cx, &self.global(), self.buffered.borrow().clone())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-timestampoffset>
    fn GetTimestampOffset(&self) -> Fallible<Finite<f64>> {
        Ok(Finite::wrap(self.timestamp_offset.get()))
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-timestampoffset>
    fn SetTimestampOffset(&self, value: Finite<f64>) -> ErrorResult {
        self.timestamp_offset.set(*value);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowstart>
    fn AppendWindowStart(&self) -> Finite<f64> {
        Finite::wrap(0.0)
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowend>
    fn GetAppendWindowEnd(&self) -> Fallible<f64> {
        // The spec default is positive infinity — representable only because
        // the IDL type is `unrestricted double`. (The previous finite-typed
        // implementation panicked in Finite::wrap on every read, which any
        // MSE player library like dash.js triggers during initialization.)
        Ok(f64::INFINITY)
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendwindowend>
    fn SetAppendWindowEnd(&self, value: f64) -> ErrorResult {
        // Spec step: throw TypeError if the value is NaN. (The append window
        // is not yet honoured by the append machinery — the value is
        // validated but not stored, matching the prior no-op behaviour.)
        if value.is_nan() {
            return Err(Error::Type(c"appendWindowEnd must not be NaN".to_owned()));
        }
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-appendbuffer>
    fn AppendBuffer(&self, cx: &mut JSContext, data: ArrayBufferViewOrArrayBuffer) -> Fallible<()> {
        let _ = cx;
        if self.updating.get() {
            return Err(Error::InvalidState(None));
        }
        if let Some(ref ms) = *self.media_source.borrow() {
            ms.reopen_if_ended();
        }
        let mut bytes = crate::dom::bindings::buffer_source::get_buffer_source_copy((&data).into());
        let append_contains_init =
            webm_init_len(&bytes).is_some() || fmp4_init_len(&bytes).is_some();
        if self.container_kind.get() == 0 && bytes.len() >= 8 {
            if bytes[..4] == [0x1A, 0x45, 0xDF, 0xA3] {
                self.container_kind.set(1);
            } else if bytes[4..8] == *b"ftyp" ||
                crate::dom::media::ebml::fmp4_has_moof(&bytes) ||
                bytes[4..8] == *b"moov" || bytes[4..8] == *b"moof" {
                self.container_kind.set(2);
            }
        }
        // Init segment caching: detect webm (EBML magic 0x1A45DFA3, init ends at
        // the first Cluster 0x1F43B675) or fmp4 (init ends at the first moof box).
        // Needed because post-seek appends are media-only and the reset demuxer
        // cannot decode them without re-seeing the stream headers.
        if self.init_cache.borrow().is_empty() {
            let init_len = webm_init_len(&bytes).or_else(|| fmp4_init_len(&bytes));
            if let Some(len) = init_len && len > 0 {
                *self.init_cache.borrow_mut() = bytes[..len].to_vec();
            }
        } else {
            // Mid-stream init segment: ad<->content transitions reuse the same
            // SourceBuffer with a fresh init (new encoder config/timescales).
            // The write-once cache left every downstream indexer on the first
            // stream's parameters — scan/rewrite/indexing all corrupt (rank-1,
            // sec1zt609). Refresh the cache and reset the parser timeline.
            let init_len = webm_init_len(&bytes).or_else(|| fmp4_init_len(&bytes));
            if let Some(len) = init_len && len > 0 {
                let differs = self.init_cache.borrow().as_slice() != &bytes[..len];
                if differs {
                    eprintln!(
                        "[mse] new-init track={} len={} — stream discontinuity, refreshing parser state",
                        self.track_id.get(),
                        len
                    );
                    *self.init_cache.borrow_mut() = bytes[..len].to_vec();
                    self.recent_append_fingerprints.borrow_mut().clear();
                    self.append_tail.borrow_mut().clear();
                    self.webm_indexer.borrow_mut().reset();
                    self.has_fmp4_start.set(false);
                    self.seq_append_end.set(0.0);
                    // Engine half of rank-1: the demuxer cannot adopt a
                    // mid-stream init — mark the track for in-band resequence
                    // so stream-start/caps/segment precede the new headers.
                    self.pending_resequence.set(true);
                }
            }
        }
        if self.needs_init_refeed.get() {
            self.needs_init_refeed.set(false);
            let cache = self.init_cache.borrow();
            let already_has_init = webm_init_len(&bytes).is_some() || fmp4_init_len(&bytes).is_some();
            if !cache.is_empty() && !already_has_init {
                let mut joined = cache.clone();
                joined.extend_from_slice(&bytes);
                bytes = joined;
            }
        }
        // timestampOffset: reposition fmp4 media on the timeline by rewriting
        // tfdt decode times in place. WebM offset application is unimplemented
        // (cluster timecode vint resizing) — the sites that need offsets are
        // hls.js-class fmp4 transmuxing. No-op when the offset is zero.
        let offset = self.timestamp_offset.get();
        // Rewrite whenever moof boxes are present — tfdt only exists inside
        // media segments, so concatenated init+media appends are safe too.
        if bytes.len() >= 8 && crate::dom::media::ebml::fmp4_has_moof(&bytes) {
            if self.mode.get() == AppendMode::Sequence || offset != 0.0 {
                eprintln!(
                    "[mse] append track={} mode={:?} offset={}",
                    self.track_id.get(),
                    self.mode.get(),
                    offset
                );
            }
            if self.mode.get() == AppendMode::Sequence {
                // Sequence-mode rebase: shift the append so its first frame
                // lands exactly at the accumulated timeline end. The delta is
                // in SECONDS — the rewrite converts per-track timescales.
                if let Some(native_start) = crate::dom::media::ebml::scan_first_tfdt_seconds(
                    &bytes,
                    &self.init_cache.borrow(),
                ) {
                    let shift = self.seq_append_end.get() - native_start +
                        self.stream_shift.get();
                    crate::dom::media::ebml::rewrite_tfdt_offsets(
                        &mut bytes,
                        shift,
                        &self.init_cache.borrow(),
                    );
                }
            } else {
                // Continuation-rebase composition: post-backward-seek the
                // stream namespace is shifted, and every new append must
                // carry the same shift to stay monotonic with the refed
                // content it follows.
                let total = offset + self.stream_shift.get();
                if total != 0.0 {
                    crate::dom::media::ebml::rewrite_tfdt_offsets(
                        &mut bytes,
                        total,
                        &self.init_cache.borrow(),
                    );
                    self.last_applied_rebase_shift.set(total);
                } else {
                    self.last_applied_rebase_shift.set(0.0);
                }
            }
        }
        // Exact-retransmission overlap suppression. YouTube/SABR can deliver
        // the same byte slice repeatedly while recovering network responses;
        // the MSE coded-frame overlap rules make such exact overlap idempotent,
        // but concatenating the bytes again produces duplicate demuxed frames
        // and multiplies decode cost. This is deliberately byte-exact and
        // bypassed around init/reset/refeed transitions, where re-appending
        // bytes is required to reconstruct pipeline state.
        let duplicate_fingerprint = if !append_contains_init &&
            self.mode.get() != AppendMode::Sequence &&
            self.timestamp_offset.get() == 0.0 &&
            self.refeed_queue.borrow().is_empty() &&
            !self.pending_resequence.get()
        {
            let digest: [u8; 32] = Sha256::digest(&bytes).into();
            Some((digest, bytes.len()))
        } else {
            None
        };
        if let Some(fingerprint) = duplicate_fingerprint &&
            self.recent_append_fingerprints
                .borrow()
                .iter()
                .any(|existing| *existing == fingerprint)
        {
            eprintln!(
                "[mse] skip exact duplicate append track={} bytes={}",
                self.track_id.get(),
                bytes.len()
            );
            self.queue_append_complete();
            return Ok(());
        }
        // Byte-precise overlap removal. YouTube/SABR retransmits the same media
        // stream in different chunk boundaries; those chunks are not whole-append
        // duplicates, but their overlapping prefix is byte-identical to the tail
        // already accepted. Concatenating that overlap rewinds/scrambles the live
        // demuxer bytestream. Trim exactly the matching suffix/prefix region, and
        // treat chunks fully contained in the recent tail as successful no-ops.
        let overlap_eligible = !append_contains_init &&
            self.mode.get() != AppendMode::Sequence &&
            self.timestamp_offset.get() == 0.0 &&
            self.refeed_queue.borrow().is_empty() &&
            !self.pending_resequence.get();
        if overlap_eligible && bytes.len() >= 64 {
            let mut skip_overlap = false;
            let mut overlap = 0;
            {
                let tail = self.append_tail.borrow();
                if contains_subslice(&tail, &bytes) {
                    skip_overlap = true;
                } else {
                    overlap = suffix_prefix_overlap(&tail, &bytes);
                }
            }
            if skip_overlap {
                eprintln!(
                    "[mse] skip contained overlap append track={} bytes={}",
                    self.track_id.get(),
                    bytes.len()
                );
                self.queue_append_complete();
                return Ok(());
            }
            if overlap >= 64 {
                eprintln!(
                    "[mse] trim overlap append track={} overlap={} bytes={}",
                    self.track_id.get(),
                    overlap,
                    bytes.len()
                );
                bytes.drain(..overlap);
            }
        }
        // Look ahead through the streaming WebM indexer before deciding whether
        // these bytes may enter the demuxer. The clone lets overlap rejection
        // leave the indexer's byte-contiguity state untouched.
        let prev_indexed_tc = self.webm_indexer.borrow().last_timecode();
        let mut accepted_webm_indexer = None;
        let timecodes = if self.container_kind.get() != 2 {
            let mut lookahead = self.webm_indexer.borrow().clone();
            let scanned = lookahead.feed(&bytes);
            accepted_webm_indexer = Some(lookahead);
            scanned
        } else {
            Vec::new()
        };
        // <https://w3c.github.io/media-source/#dom-sourcebuffer-appendbuffer>
        // updating flips synchronously, the append completes in a queued task
        // with updatestart/update/updateend — real player JS loops on these.
        // Quota enforcement: push into the engine FIRST and bail with
        // QuotaExceededError when the track buffer is full (the engine rejects
        // the push) — spec-compliant backpressure; real players respond by
        // removing buffered ranges. Rejected bytes are never indexed, keeping
        // the buffered index consistent with what the engine actually holds.
        if let Some(ref ms) = *self.media_source.borrow() {
            if !self.refeed_queue.borrow().is_empty() {
                // Post-seek refeed in flight: divert player appends onto the
                // tail of the refeed queue instead of pushing directly. The
                // reset demuxer needs ONE coherent byte stream — refeeded
                // fragments re-cover media from the seek target up to the
                // retention end, and the player's continuing appends extend
                // exactly where the retention stops, so FIFO-through-the-queue
                // is contiguous fmp4 (moofs are position-independent). Direct
                // pushes interleave the two byte streams into garbage —
                // qtdemux dies with bogus-atom errors (sec1zt555).
                if std::env::var("FEATHER_MEDIA_DBG").is_ok() { eprintln!("[mse] divert append into refeed queue track={} size={}", self.track_id.get(), bytes.len()); }
                self.refeed_queue.borrow_mut().push_back(bytes.clone());
                // keep the delivery chain alive
                self.refeed_retained(0.0, 1, 0);
            } else {
                if self.pending_resequence.get() {
                    self.pending_resequence.set(false);
                    if std::env::var("FEATHER_MEDIA_DBG").is_ok() { eprintln!("[mse] firing owed resequence track={}", self.track_id.get()); }
                    ms.resequence_track(self.track_id.get());
                }
                if !ms.push_appended_data(self.track_id.get(), bytes.clone()) {
                    return Err(Error::QuotaExceeded {
                        quota: None,
                        requested: None,
                    });
                }
            }
            if append_contains_init {
                ms.activate_source_buffer(self);
            }
        }
        if let Some(indexer) = accepted_webm_indexer {
            *self.webm_indexer.borrow_mut() = indexer;
        }
        {
            // Video bitstreams can move through the 2 MiB audio-oriented
            // horizon in seconds at high bitrates, while retransmitted SABR
            // chunks may arrive much later. Keep a larger byte-precision
            // horizon for video; it is still small compared with decoder and
            // compositor memory for the same video.
            let append_tail_limit = if self.mime_type.str().starts_with("video/") {
                8 * 1024 * 1024
            } else {
                2 * 1024 * 1024
            };
            let mut tail = self.append_tail.borrow_mut();
            tail.extend_from_slice(&bytes);
            if tail.len() > append_tail_limit {
                let excess = tail.len() - append_tail_limit;
                tail.drain(..excess);
            }
        }
        if let Some(fingerprint) = duplicate_fingerprint {
            let mut recent = self.recent_append_fingerprints.borrow_mut();
            recent.push_back(fingerprint);
            while recent.len() > 256 {
                recent.pop_front();
            }
        }
        self.updating.set(true);
        // fmp4 path: webm scan finds nothing in mp4 — fall back to tfdt scanning
        // so buffered indexing works for twitch/vimeo-class mp4 appends.
        let mut fmp4_ranges = Vec::new();
        if timecodes.is_empty() && self.container_kind.get() != 1 {
            fmp4_ranges = crate::dom::media::ebml::scan_fmp4_timecodes(&bytes, &self.init_cache.borrow());
        }
        let mut retained_range = None;
        if !fmp4_ranges.is_empty() {
            let mut ranges = self.buffered.borrow_mut();
            // Per-track ranges (av-interleaved fmp4) are all on the shared
            // media timeline after correct per-track timescale conversion —
            // index each. Contiguity bridging uses the first (primary) track.
            // Namespace correction (sec-win21): the scan reads post-rewrite
            // tfdt values — inflated by the continuation shift — but player.js
            // computes live edges and seek targets in the ORIGINAL media
            // timeline. Indexing the inflated values fed the inflation loop
            // measured on twitch boot: buffered.end read 3886 (pts+shift),
            // player.js seeked there, the next rebase continuation inflated
            // again — positions doubled away from real content and the clock
            // future-trapped permanently. Index in the original namespace by
            // subtracting exactly the shift this append was rewritten with.
            // timestampOffset excepted (sec-media-tsoffset): the correction
            // must cover only the INTERNAL continuation rebase (stream_shift)
            // — the page's explicit timestampOffset is the spec-mandated
            // timeline placement, not engine namespace machinery, and
            // subtracting it back out indexed offset-shifted media at its
            // pre-offset position: buffered never reflected the second pass
            // of a timestampOffset-multi-append stream (measured: [0..8]
            // only despite correct appends to 16), and duration — derived
            // from buffered — stuck at the first pass's end. hls.js-class
            // adaptive players key every append decision off those values.
            let shift_correction = if self.mode.get() == AppendMode::Sequence {
                0.0
            } else {
                self.stream_shift.get()
            };
            for (i, (fs, fe)) in fmp4_ranges.iter().enumerate() {
                let fs = fs - shift_correction;
                let fe = fe - shift_correction;
                if i == 0 && self.has_fmp4_start.get() {
                    let prev_start = self.last_fmp4_start.get();
                    if fs > prev_start && fs - prev_start < 30.0 {
                        let _ = ranges.add(prev_start, fs);
                    }
                }
                let _ = ranges.add(fs, fe);
            }
            let (fs, fe) = fmp4_ranges[0];
            self.last_fmp4_start.set(fs - shift_correction);
            self.has_fmp4_start.set(true);
            // Retention keys bytes by the full span of the append — with
            // coherent per-track values the min/max span is tight.
            let rs = fmp4_ranges.iter().map(|r| r.0).fold(f64::INFINITY, f64::min);
            let re = fmp4_ranges.iter().map(|r| r.1).fold(f64::NEG_INFINITY, f64::max);
            retained_range = Some((rs, re));
            // Append-order observability (sec1zt569 open question): whether
            // players re-append overlapping/out-of-order ranges — the suspected
            // cause of backward demuxed pts with zero seeks.
            eprintln!(
                "[mse-append] track={} range={:.2}..{:.2} prev_end={:.2}",
                self.track_id.get(),
                rs,
                re,
                self.last_append_end.get()
            );
            self.last_append_end.set(re);
        }
        if let (Some(first), Some(last)) = (timecodes.first(), timecodes.last()) {
            // Segments are appended in presentation order by real players;
            // extend the trailing range or start a new one. Estimating the
            // tail duration from cluster spacing is refined in later stages.
            eprintln!(
                "[mse-append-webm] track={} first={:.3} last={:.3} n={} prev_indexed={:?} bytes={}",
                self.track_id.get(),
                first,
                last,
                timecodes.len(),
                prev_indexed_tc,
                bytes.len()
            );
            let mut ranges = self.buffered.borrow_mut();
            // span estimate: prefer in-batch spacing; otherwise use the gap
            // from the previous append's last cluster — real players (youtube
            // verified) often append one cluster per call, so in-batch spacing
            // is unavailable and a fixed 1s guess fragments the ranges.
            let span = if timecodes.len() > 1 {
                (last - first) / (timecodes.len() - 1) as f64
            } else if let Some(prev) = prev_indexed_tc {
                let gap = *first - prev;
                if gap > 0.05 && gap < 30.0 { gap } else { 1.0 }
            } else {
                1.0
            };
            let _ = ranges.add(*first, last + span);
            retained_range = Some((*first, last + span));
        }
        // Sequence-mode timeline bookkeeping: advance the append end to the
        // highest indexed end (post-rewrite) so the next append lands
        // contiguously after this one.
        if self.mode.get() == AppendMode::Sequence && !fmp4_ranges.is_empty() {
            let re = fmp4_ranges
                .iter()
                .map(|r| r.1)
                .fold(0.0f64, f64::max);
            if re > self.seq_append_end.get() {
                self.seq_append_end.set(re);
            }
        }
        // Fragment retention (spec-persistent buffering): keep the appended
        // bytes keyed by their time range so seeks can re-feed without the
        // page re-appending. Bytes are the post-timestampOffset-rewrite
        // canonical stream. Eviction is oldest-end-first once over the cap.
        // CONTIGUITY INVARIANT: retain EVERY append in insertion order —
        // MSE appends for a track are a contiguous byte stream (the demuxer
        // originally consumed exactly this concatenation), so insertion order
        // IS the correct byte order. The old time-keyed capture silently
        // dropped every append whose slice contained no cluster head (most
        // of them — slices are smaller than clusters), and the time-sort
        // scrambled the rest: holes + duplicated regions glued mid-cluster,
        // the deterministic demux corruption (sec1zt135). Keys still serve
        // eviction; keyless fragments inherit the previous fragment's end.
        {
            let prev_end = self.retained.borrow().last().map(|(_, fe, _)| *fe).unwrap_or(0.0);
            let (fs, fe) = retained_range.unwrap_or((prev_end, prev_end));
            let mut retained = self.retained.borrow_mut();
            retained.push((fs, fe, bytes.clone()));
            let total: usize = retained.iter().map(|(_, _, b)| b.len()).sum();
            if total > MAX_RETAINED_BYTES {
                let mut excess = total - MAX_RETAINED_BYTES;
                // Eviction must NOT re-sort: front IS oldest in a contiguous
                // append-order stream. Re-sorting scrambles byte order.
                while excess > 0 && retained.len() > 1 {
                    let (_, _, b) = retained.first().unwrap();
                    let len = b.len();
                    if len > excess + MAX_RETAINED_BYTES / 2 {
                        break;
                    }
                    excess = excess.saturating_sub(len);
                    retained.remove(0);
                }
            }
        }
        if let Some(ref ms) = *self.media_source.borrow() {
            ms.mirror_buffered_to_core();
        }
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_append_complete: move |cx| {
                let this = this.root();
                this.fire_simple_event_cx(cx, Atom::from("updatestart"));
                this.fire_simple_event_cx(cx, Atom::from("update"));
                this.updating.set(false);
                this.fire_simple_event_cx(cx, Atom::from("updateend"));
            }));
                Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-abort>
    fn Abort(&self) -> Fallible<()> {
        // Spec discontinuity primitive: the next append starts a fresh media
        // segment sequence (real players fire this at ad transitions). The
        // no-op stub left indexer/retention state straddling two unrelated
        // streams — corrupting sequence rebases and refeeds (rank-2, sec1zt609).
        self.recent_append_fingerprints.borrow_mut().clear();
        self.append_tail.borrow_mut().clear();
        self.webm_indexer.borrow_mut().reset();
        self.has_fmp4_start.set(false);
        self.seq_append_end.set(0.0);
        self.refeed_queue.borrow_mut().clear();
        self.retained.borrow_mut().clear();
        // Init is SourceBuffer state, not queued media: keeping it across
        // aborts lets media-only fmp4 appends keep their real timescales.
        self.updating.set(false);
        if std::env::var("FEATHER_MEDIA_DBG").is_ok() { eprintln!("[mse] abort track={} — parser state reset", self.track_id.get()); }
        // Abort declares a discontinuity: the next append is a new stream
        // whose init the demuxer cannot adopt mid-flow — resequence in-band.
        // Owed, not fired: the player may not be registered yet, and the mark
        // must land immediately before the new stream's first bytes.
        self.pending_resequence.set(true);
        Ok(())
    }

    /// <https://w3c.github.io/media-source/#dom-sourcebuffer-remove>
    fn Remove(&self, start: Finite<f64>, end: Finite<f64>) -> Fallible<()> {
        if self.updating.get() {
            return Err(Error::InvalidState(None));
        }
        if *end <= *start || start.is_nan() || end.is_nan() {
            return Err(Error::Type(c"Invalid removal range".into()));
        }
        self.updating.set(true);
        // The bytes were already handed to the pipeline; removal is honest
        // index bookkeeping so eviction loops see the ranges they expect.
        let (rs, re) = (*start, *end);
        let mut kept = crate::dom::timeranges::TimeRangesContainer::default();
        {
            let ranges = self.buffered.borrow();
            for i in 0..ranges.len() {
                if let (Ok(a), Ok(b)) = (ranges.start(i), ranges.end(i)) {
                    if b <= rs || a >= re {
                        let _ = kept.add(a, b);
                    } else {
                        if a < rs {
                            let _ = kept.add(a, rs);
                        }
                        if b > re {
                            let _ = kept.add(re, b);
                        }
                    }
                }
            }
        }
        *self.buffered.borrow_mut() = kept;
        // Retention must follow the same eviction: fragments overlapping the
        // removed range are dropped (spec removes the coded frames in range;
        // re-feeding them afterward would resurrect media the page discarded).
        self.retained
            .borrow_mut()
            .retain(|(fs, fe, _)| *fe <= rs || *fs >= re);
        self.recent_append_fingerprints.borrow_mut().clear();
        self.append_tail.borrow_mut().clear();
        let this = Trusted::new(self);
        self.global()
            .task_manager()
            .media_element_task_source()
            .queue(task!(mse_remove_complete: move |cx| {
                let this = this.root();
                this.fire_simple_event_cx(cx, Atom::from("updatestart"));
                this.fire_simple_event_cx(cx, Atom::from("update"));
                this.updating.set(false);
                this.fire_simple_event_cx(cx, Atom::from("updateend"));
            }));
        Ok(())
    }

    event_handler!(updatestart, GetOnupdatestart, SetOnupdatestart);
    event_handler!(update, GetOnupdate, SetOnupdate);
    event_handler!(updateend, GetOnupdateend, SetOnupdateend);
    event_handler!(error, GetOnerror, SetOnerror);
    event_handler!(abort, GetOnabort, SetOnabort);
}

/// Length of the webm init portion (everything before the first Cluster), or
/// None if the buffer doesn't start a fresh webm stream.
fn webm_init_len(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 4 || bytes[..4] != [0x1A, 0x45, 0xDF, 0xA3] {
        return None;
    }
    let mut pos = 4;
    while pos + 4 <= bytes.len() {
        if bytes[pos] == 0x1F && bytes[pos + 1] == 0x43 && bytes[pos + 2] == 0xB6 &&
            bytes[pos + 3] == 0x75
        {
            return Some(pos);
        }
        pos += 1;
    }
    // No cluster yet — the whole buffer is init.
    Some(bytes.len())
}

/// Length of the fmp4 init portion (everything before the first moof box), or
/// None if the buffer doesn't carry fmp4 init (no ftyp/moov in head).
fn fmp4_init_len(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 8 {
        return None;
    }
    let is_mp4ish = &bytes[4..8] == b"ftyp" || &bytes[4..8] == b"moov" || &bytes[4..8] == b"styp";
    if !is_mp4ish {
        return None;
    }
    let mut pos = 0;
    while pos + 8 <= bytes.len() {
        if &bytes[pos + 4..pos + 8] == b"moof" {
            return Some(pos);
        }
        pos += 1;
    }
    Some(bytes.len())
}
