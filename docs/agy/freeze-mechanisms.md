### Exhaustive Inventory of Non-User-Gesture / Non-`video.pause()` Pause Paths

In [htmlmediaelement.rs](components/script/dom/html/embedded_content/htmlmediaelement.rs), `paused: Cell<bool>` is private and initialized to `true` ([L477](components/script/dom/html/embedded_content/htmlmediaelement.rs#L477)). Every code path in the engine that sets `paused = true`, calls `internal_pause_steps()` / `Pause()`, pauses the backend player, or leaves `paused == true` despite autoplay intent is enumerated below by subsystem.

---

#### 1. `HTMLMediaElement` State Machine, Load Algorithm, and Autoplay Latching

* **1A. `unbind_from_tree` → `MediaElementMicrotask::PauseIfNotInDocument` (silent pre-data autoplay kill & post-play pause)**
  * **Evidence**: [htmlmediaelement.rs:4531-4545](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4531-L4545) (`unbind_from_tree`), [L4617-L4624](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4617-L4624) (`PauseIfNotInDocument`), [L1064-L1110](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1064-L1110) (`internal_pause_steps`).
  * **Exact trigger**: Whenever `<video>` (or an ancestor) is removed from a connected tree (`context.tree_connected == true`), Servo schedules `PauseIfNotInDocument` at the next microtask checkpoint. If the element is not synchronously re-inserted before that microtask runs (`!is_connected()`), it invokes `internal_pause_steps()`.
  * **Latch / race behavior**:
    * `internal_pause_steps()` sets `self.autoplaying.set(false)` **unconditionally at [L1066](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1066)**, *before* checking `if !self.Paused()` ([L1069](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1069)). If the element was still booting (`paused == true`, `readyState == HAVE_NOTHING`), **no `pause` event is fired**, yet `autoplaying` is permanently cleared to `false`. When segments later arrive and `HaveEnoughData` fires, `eligible_for_autoplay()` ([L1748-L1770](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1748-L1770)) returns `false` and the element stays `paused == true` forever.
    * `HTMLMediaElement` has **no `bind_to_tree` override** ([L4491-L4567](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4491-L4567)): re-attaching `<video>` (e.g. SPA/React portal/layout remount during boot) never resumes or restores `autoplaying`.
  * **Live-MSE boot likelihood**: **HIGH** (very common in React-based players like Twitch during hydration/slot mounting).

* **1B. One-shot `eligible_for_autoplay()` evaluation raced by premature `advance_after_metadata` → `HaveEnoughData` (and missing re-check on `autoplay` mutation)**
  * **Evidence**: [htmlmediaelement.rs:1156](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1156) (no-op if `old_ready_state == ready_state`), [L1248-L1290](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1248-L1290) (only autoplay trigger), [L1748-L1770](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1748-L1770) (`eligible_for_autoplay`), [L3328-L3336](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3328-L3336) (`advance_after_metadata` replay), [L3650-L3677](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3650-L3677) (`playback_state_changed`), [L4516-L4518](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4516-L4518) (`attribute_mutated` for `autoplay`), [player.rs:2870-2872](components/media/backends/gstreamer/player.rs#L2870-L2872) (startup `inner.player.pause()`).
  * **Exact trigger**:
    1. On MSE attach ([htmlmediaelement.rs:1985-2046](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1985-L2046)), GStreamer `setup()` calls `inner.player.pause()` ([player.rs:2870-2872](components/media/backends/gstreamer/player.rs#L2870-L2872)), emitting `StateChanged(Paused)` while `ready_state == HaveNothing`, which latches `advance_after_metadata = true` ([L3654-L3655](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3654-L3655)). Note also `media_element_load_algorithm` **never resets `advance_after_metadata`** ([L2097-L2209](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2097-L2209)).
    2. On the very first `MetadataUpdated`, `playback_metadata_updated` immediately jumps `HaveNothing → HaveMetadata → HaveEnoughData` in one turn ([L3328-L3336](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3328-L3336)).
    3. `eligible_for_autoplay()` is checked **only** on that transition into `HaveEnoughData`. If `autoplay` is set on the element *after* `HaveEnoughData` (e.g., player attaches `src`/`srcObject` before setting `video.autoplay = true`), [attribute_mutated("autoplay")](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4516-L4518) only calls `update_keep_alive()` and never re-evaluates autoplay; subsequent `StateChanged` events hit `old_ready_state == ready_state` ([L1156](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1156)) and return early.
    4. Conversely, **if `MetadataUpdated` itself is dropped** due to `try_lock()` failure in [player.rs:2271-2273](components/media/backends/gstreamer/player.rs#L2271-L2273) (`let Ok(mut inner) = inner_clone.try_lock() else { return; };`) while the script/worker thread holds `inner` during bursty `push_data_track` appends, `ready_state` never leaves `HaveNothing`, so `change_ready_state(HaveEnoughData)` and autoplay **never fire at all** — leaving `paused == true` even as GStreamer decodes/prerolling underneath.
  * **Live-MSE boot likelihood**: **VERY HIGH** (especially the `try_lock()` metadata drop under MSE boot burst contention and the `advance_after_metadata`/one-shot `autoplay` race).

* **1C. `media_element_load_algorithm` resets `paused = true` and aborts play promises when `networkState != NETWORK_EMPTY`**
  * **Evidence**: [htmlmediaelement.rs:2127-2174](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2127-L2174) (specifically [L2164-L2174](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2164-L2174): `self.paused.set(true)` + `AbortError` on pending play promises; [L2202](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2202) sets `autoplaying = true`).
  * **Callers**:
    * `attribute_mutated("src")` ([L4512-L4514](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4512-L4514))
    * `SetSrcObject` ([L4120-L4123](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4120-L4123))
    * `Load()` ([L4146-L4148](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4146-L4148))
    * `set_audio_renderer` ([L3820-L3841](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3820-L3841)), invoked by WebAudio `MediaElementAudioSourceNode::Constructor` ([mediaelementaudiosourcenode.rs:87](components/script/dom/audio/mediaelementaudiosourcenode.rs#L87)).
  * **Exact trigger**: If the player calls `video.play()` before setting `src`/`srcObject` (which moves `network_state` from `Empty` → `NoSource` at [L982-L984](components/script/dom/html/embedded_content/htmlmediaelement.rs#L982-L984) + [L1310](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1310)), or re-assigns `src`/`srcObject`, or attaches a WebAudio `MediaElementAudioSourceNode` after player creation, `media_element_load_algorithm` hits `network_state != Empty` and sets `paused = true` + rejects the `play()` promise with `AbortError`. Note `set_audio_renderer` also calls `detach_media_source()` ([L2098](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2098))!
  * **Live-MSE boot likelihood**: **MEDIUM–HIGH** (depends on whether player calls `play()` before `src`/`srcObject`, re-binds source, or creates a `MediaElementAudioSourceNode`).

* **1D. `end_of_playback_in_forwards_direction` (`reaches_the_end_steps` task) sets `paused = true` without calling `update_media_state()`**
  * **Evidence**: [htmlmediaelement.rs:3026-3084](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3026-L3084) (specifically [L3061-L3074](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3061-L3074)), [L3098-L3108](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3098-L3108) (`playback_end`), [mediasource.rs:64-69](components/script/dom/media/mediasource.rs#L64-L69) (`reopen_if_ended`), [mediasource.rs:202-222](components/script/dom/media/mediasource.rs#L202-L222) (`duration_value`), [player.rs:1986-2006](components/media/backends/gstreamer/player.rs#L1986-L2006) (`connect_end_of_stream`).
  * **Exact trigger**: `PlayerEvent::EndOfStream` arrives while `!seeking` and `playback_position >= self.Duration()` (for MSE without an explicit `MediaSource.duration`, `duration_value()` returns the current max buffered end!). The queued `reaches_the_end_steps` task sets `this.paused.set(true)`, fires `pause` + `ended`, and rejects pending play promises — **and never calls `update_media_state()`**. If the player then re-appends after an ad/preroll EOS (`reopen_if_ended()` flips `MediaSource` back to `Open` without unpausing `<video>`), `paused` remains latched `true`. Moreover, if `connect_end_of_stream`'s `try_lock()` ([player.rs:2000](components/media/backends/gstreamer/player.rs#L2000)) missed, the backend player's `inner.paused` wasn't even flipped to `true`!
  * **Live-MSE boot likelihood**: **MEDIUM** (fires if Twitch runs a pre-roll ad / discontinuity that calls `MediaSource.endOfStream()`, or if `appsrc` hits premature EOS during a reset/priming transition).

* **1E. `time_marches_on` — `TextTrackCue` with `pauseOnExit == true`**
  * **Evidence**: [htmlmediaelement.rs:791-802](components/script/dom/html/embedded_content/htmlmediaelement.rs#L791-L802) (`self.Pause(cx)` at [L801](components/script/dom/html/embedded_content/htmlmediaelement.rs#L801)), [texttrackcue.rs:33,60,164-170](components/script/dom/webvtt/texttrackcue.rs#L164-L170) (defaults to `false`).
  * **Exact trigger**: A hidden or showing `TextTrack` has a cue whose `pauseOnExit` was explicitly set to `true` and exits during monotonic playback.
  * **Live-MSE boot likelihood**: **VERY LOW** (Twitch metadata/caption cues do not set `pauseOnExit = true`).

* **1F. `check_offscreen_eviction` (scroll-triggered offscreen video eviction)**
  * **Evidence**: [htmlmediaelement.rs:940-977](components/script/dom/html/embedded_content/htmlmediaelement.rs#L940-L977) ([L969-L976](components/script/dom/html/embedded_content/htmlmediaelement.rs#L969-L976): `self.internal_pause_steps()` + `self.reset_media_player()`), invoked from [document.rs:1980-1985](components/script/dom/document/document.rs#L1980-L1985) → `scan_media_viewport_eviction` ([document.rs:2010-2020](components/script/dom/document/document.rs#L2010-L2020)).
  * **Exact trigger**: A `Document` `scroll` event runs `check_offscreen_eviction` (500 ms throttle) while `!self.Paused()` and the video's `border_box` satisfies `top > vh * 3.0 || bottom < -vh * 2.0`. (Note: if `border_box` returns `None`, `unwrap_or_default()` yields `0, 0` which does **not** trigger eviction.)
  * **Latch / MSE hazard**: Tears down the player AND sets `paused = true`, `autoplaying = false`. Resume ([L952-L961](components/script/dom/html/embedded_content/htmlmediaelement.rs#L952-L961)) ONLY runs on a subsequent `Document` `scroll` event, and for MSE it calls `invoke_resource_selection_algorithm`, which re-attaches an already-`Open` `MediaSource` (no `sourceopen` re-fired per [mediasource.rs:231](components/script/dom/media/mediasource.rs#L231)).
  * **Live-MSE boot likelihood**: **LOW** (requires both a `Document` scroll event during boot and layout positioning `> 3×vh` / `< -2×vh`, plus it destroys the pipeline rather than leaving a healthy decoding pipeline underneath).

* **1G. Built-in UA media controls (`media-controls.js`)**
  * **Evidence**: [media-controls.js:389-392,439-452](components/script/resources/media-controls.js#L439-L452).
  * **Exact trigger**: Only on trusted `click` on `#play-pause-button` when `controls` attribute is present.
  * **Live-MSE boot likelihood**: **NEGLIGIBLE** (requires explicit user click and `controls` attribute).

---

#### 2. Media Session Integration (`MediaSessionEvent` / `MediaSessionActionType`)

* **Evidence**:
  * Action dispatch: [webview.rs:675-679](components/servo/webview.rs#L675-L679) (`WebView::notify_media_session_action_event`) → [constellation.rs:1461-1463,6893-6903](components/constellation/constellation.rs#L6893-L6903) (`handle_media_session_action_msg`, routes to `self.active_media_session`) → [script_thread.rs:2062-2063,4782-4794](components/script/event_loop/script_thread.rs#L4782-L4794) (`handle_media_session_action`) → [mediasession.rs:75-114](components/script/dom/media/mediasession.rs#L75-L114) (`MediaSession::handle_action`).
  * Handling: If the page registered a `pause` action handler (`action_handlers.get(&action)`), it invokes the JS callback ([L82-L87](components/script/dom/media/mediasession.rs#L82-L87)); otherwise, the default action for `MediaSessionActionType::Pause` calls `media.Pause(cx)` ([L102-L104](components/script/dom/media/mediasession.rs#L102-L104)). `Stop` is a no-op ([L110](components/script/dom/media/mediasession.rs#L110)).
  * Outbound events: [htmlmediaelement.rs:3697-3700](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3697-L3700) registers `self` with `MediaSession` and sends `PlaybackStateChange(Paused | Playing)` → [constellation.rs:2125-2153](components/constellation/constellation.rs#L2125-L2153) → `WebViewDelegate::notify_media_session_event` ([webview_delegate.rs:981](components/servo/webview_delegate.rs#L981)).
* **Exact trigger**: Only if the embedder calls `WebView::notify_media_session_action_event(MediaSessionActionType::Pause)`. In this repo, **`ports/servoshell/` has zero callers** of `notify_media_session_action_event` or `MediaSessionActionType` (an external embedder wiring OS media keys / MPRIS / audio-focus loss could call it, however).
* **Live-MSE boot likelihood**: **LOW** in `servoshell` (not wired); **MEDIUM** only if running under an external embedder that reacts to the initial `PlaybackStateChange(Paused)` event by sending back `MediaSessionActionType::Pause`.

---

#### 3. Autoplay-Policy Blocking

* **Evidence**:
  * [htmlmediaelement.rs:1113-1115](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1113-L1115): `fn is_allowed_to_play(&self) -> bool { true }` — unconditionally `true`.
  * [htmlmediaelement.rs:4165-4195](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4165-L4195): `Play()` has `// TODO Step 1. If the media element is not allowed to play...` — **unimplemented**. Only rejects if `error.Code() == MEDIA_ERR_SRC_NOT_SUPPORTED` ([L4174-L4184](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4174-L4184)).
  * [htmlmediaelement.rs:4086-4088](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4086-L4088) (`SetMuted`) and [L4483-L4485](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4483-L4485) (`SetVolume`): guard `if !self.is_allowed_to_play() { self.internal_pause_steps(); }` is **dead code**.
  * [htmlmediaelement.rs:1760-1766](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1760-L1766): `eligible_for_autoplay()` checks `!document.has_active_sandboxing_flag(SANDBOXED_AUTOMATIC_FEATURES_BROWSING_CONTEXT_FLAG)` — the **only** policy gate in the engine.
* **Live-MSE boot likelihood**: **NONE** for unmuted/gesture autoplay policy (not implemented); **LOW** for iframe sandboxing unless the player runs inside a sandboxed `<iframe>` without `allow-scripts` / automatic features.

---

#### 4. Stall Recovery / Buffering / Network State Logic

* **4A. `PlaybackState::Buffering` downgrade (and broken `waiting` event gate)**
  * **Evidence**: [htmlmediaelement.rs:3678-3690](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3678-L3690) (`playback_state_changed`), [L1210-L1231](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1210-L1231) (`change_ready_state`), [L548-L602](components/script/dom/html/embedded_content/htmlmediaelement.rs#L548-L602) (`update_media_state`), [player.rs:1623-1627](components/media/backends/gstreamer/player.rs#L1623-L1627).
  * **Exact trigger**: `PlaybackState::Buffering` downgrades `ready_state` to `HaveCurrentData` without setting `paused = true` and without pausing the backend (`update_media_state` keys off `!self.paused.get()`, not `readyState`).
  * **Subtle bug found**: At [htmlmediaelement.rs:1224](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1224), the downgrade condition reads `!self.error.get().is_none()` (inverted boolean — requires an error to be present!), so `timeupdate` and `waiting` are **never fired** on starvation downgrades during healthy playback. Additionally, `arm_queue2_buffering_suppression` ([player.rs:1623-1627](components/media/backends/gstreamer/player.rs#L1623-L1627)) is only installed for `StreamType::Seekable`, not `StreamType::MediaSource`.
  * **Live-MSE boot likelihood**: **LOW** as a *direct* engine pause (never writes `self.paused`), though missing `waiting` / skewed `readyState` transitions can confuse page-side stall recovery.

* **4B. `Player::paused()` vs `HTMLMediaElement::paused` desync on MSE attach / `play()` before player creation**
  * **Evidence**: [htmlmediaelement.rs:1060](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1060) (`internal_play_steps` calls `update_media_state` while `self.player` is still `None` before the `ResourceSelection` microtask), [L1985-L2046](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1985-L2046) (`attach_media_source` / `attach_media_source_core` create the player but **do not call `update_media_state()`**), [L1164-L1169](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1164-L1169) (`HaveNothing → HaveMetadata` returns early **without calling `update_media_state()`**), [player.rs:41,1890,2870-2872](components/media/backends/gstreamer/player.rs#L2870-L2872) (`DEFAULT_PAUSED = true`, `setup()` calls `inner.player.pause()`).
  * **Exact trigger**: If `play()` runs before `ResourceSelection` attaches the MSE player, `HTMLMediaElement.paused` is `false` while the backend `GStreamerPlayer` sits in `PAUSED` until `change_ready_state(HaveEnoughData)` finally calls `update_media_state()` ([L1304](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1304)) — which itself is gated on `MetadataUpdated` not being dropped by [player.rs:2271](components/media/backends/gstreamer/player.rs#L2271). (Here the backend is paused while DOM says playing — the inverse of DOM paused, unless page JS stall-detector sees `currentTime` stuck and calls `pause()`.)

* **4C. `playback_need_data` / `playback_enough_data` / `fetch_request`**
  * **Evidence**: [htmlmediaelement.rs:1680-1682](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1680-L1682) (`fetch_request` returns immediately if `is_mse_backed()`). Never sets `paused = true`.
  * **Live-MSE boot likelihood**: **NONE** for MSE.

---

#### 5. Document Visibility / Freeze / Activity / Page-Hide Paths

* **5A. `Document::set_activity` → `ServoMedia::suspend()` (pauses backend without touching DOM `paused`)**
  * **Evidence**: [script_thread.rs:1950,3055-3085](components/script/event_loop/script_thread.rs#L3055-L3085) → [document.rs:1194-1225](components/script/dom/document/document.rs#L1194-L1225) (`if activity != DocumentActivity::FullyActive { media.suspend(&client_context_id); }`, resumes at [L1224](components/script/dom/document/document.rs#L1224)) → [gstreamer/lib.rs:319-325](components/media/backends/gstreamer/lib.rs#L319-L325) → [player.rs:3014-3024](components/media/backends/gstreamer/player.rs#L3014-L3024) (`suspend()` calls `self.pause()`, `resume()` calls `self.play()` only if `can_resume()`).
  * **Exact trigger**: Document transitions away from `FullyActive` (e.g., BFCache / navigation / iframe detachment). Does **not** set `HTMLMediaElement.paused = true` (only pauses GStreamer).
  * **Live-MSE boot likelihood**: **LOW** during normal foreground boot (and pauses the backend, not DOM `paused`).

* **5B. `Document::update_visibility_state(Hidden)` (from `SetThrottled` or `unload`)**
  * **Evidence**: [script_thread.rs:3017-3037](components/script/event_loop/script_thread.rs#L3017-L3037) (`SetThrottled` → `update_visibility_state`), [document.rs:5832-5930](components/script/dom/document/document.rs#L5832-L5930).
  * **Exact trigger**: Does **not** pause `HTMLMediaElement` or `ServoMedia` directly in Rust; only clears layout/image caches, runs GC, and fires DOM `visibilitychange`. (Page JS listening to `visibilitychange` could react if the tab starts throttled/hidden.)
  * **Live-MSE boot likelihood**: **NONE** as an engine-side pause.

---

#### 6. Pause-on-Remove and Pause-on-Navigation / Unload Paths

* **6A. Pause-on-remove (`unbind_from_tree` → `PauseIfNotInDocument`)** — Covered in **1A** above ([htmlmediaelement.rs:4531-4545, 4617-4624](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4531-L4545)).
* **6B. Pause-on-unload (`Document::unload` → `clean_up_media_elements` → `clean_up_on_document_unload`)**
  * **Evidence**: [document.rs:2717-2800](components/script/dom/document/document.rs#L2717-L2800) → `unloading_cleanup_steps` ([L901-L914](components/script/dom/document/document.rs#L901-L914)) → `clean_up_media_elements` ([L963-L974](components/script/dom/document/document.rs#L963-L974)) → `HTMLMediaElement::clean_up_on_document_unload` ([htmlmediaelement.rs:646-655](components/script/dom/html/embedded_content/htmlmediaelement.rs#L646-L655): sets `self.paused.set(true)` at [L650](components/script/dom/html/embedded_content/htmlmediaelement.rs#L650) and calls `reset_media_player` at [L654](components/script/dom/html/embedded_content/htmlmediaelement.rs#L654)).
  * **Exact trigger**: Document unload / navigation away. Tears down the player completely (cannot leave a healthy decoding pipeline).
  * **Live-MSE boot likelihood**: **VERY LOW** for an active foreground stream.

---

### Top-3 Ranked Suspects for the Live-MSE Boot-Time Pause Race

#### #1 — Pre-data `autoplaying = false` Latch via `unbind_from_tree` → `PauseIfNotInDocument` (or One-Shot `eligible_for_autoplay()` Missed at `HaveEnoughData`)
* **Paths**: **1A** ([htmlmediaelement.rs:1066, 4531-4545, 4617-4624](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1064-L1072)) and **1B** ([htmlmediaelement.rs:1156, 1248-1290, 3328-3336, 3650-3662, 4516-4518](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1248-L1290)).
* **Why #1**:
  * Both are **pure boot-window races evaluated before/at first data arrival** that **permanently latch `paused == true` with no resume path**.
  * In **1A**, a single DOM re-parent/remount across a microtask boundary during React player boot silently clears `self.autoplaying = false` ([L1066](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1066)) without even firing a `pause` event if `paused` was still `true`; re-insertion never re-enables autoplay.
  * In **1B**, `setup()`'s initial `inner.player.pause()` latches `advance_after_metadata = true` before any segment arrives, so the very first `MetadataUpdated` jumps straight to `HaveEnoughData` in one shot. If `autoplay` wasn't set yet (or `autoplaying` was cleared), `eligible_for_autoplay()` fails once and is **never re-checked** on `attribute_mutated("autoplay")` ([L4516-L4518](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4516-L4518)) or on future `StateChanged` events ([L1156](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1156)).
  * Furthermore, GStreamer still prerolls/decodes initial buffers in `PAUSED` (or if `play()` wasn't called yet, the pipeline looks healthy while `<video>.paused` stays `true`).
* **Confirming instrumentation**:
  * Log in `internal_pause_steps()` ([L1064](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1064)) with a caller tag (`Pause`, `PauseIfNotInDocument`, `check_offscreen_eviction`), printing `was_paused`, `was_autoplaying`, `ready_state`, `is_connected`.
  * Log in `change_ready_state()` at the `HaveEnoughData` branch ([L1266](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1266)): `old_ready_state`, `autoplaying`, `paused`, `Autoplay()`, `eligible_for_autoplay()`, and log in `attribute_mutated("autoplay")` ([L4516](components/script/dom/html/embedded_content/htmlmediaelement.rs#L4516)) with current `ready_state` and `paused`.

#### #2 — `connect_media_info_updated` Silently Dropping `MetadataUpdated` on `try_lock()` Contention During MSE Burst Appends
* **Path**: **1B / Backend** ([player.rs:2262-2329](components/media/backends/gstreamer/player.rs#L2262-L2329), specifically [L2271-L2273](components/media/backends/gstreamer/player.rs#L2271-L2273), interacting with [htmlmediaelement.rs:3328-3336, 3654-3655](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3328-L3336)).
* **Why #2**:
  * During the first 2–5 seconds of live MSE boot, segments arrive in rapid bursts and `push_data_track` / `seek_with_direction` / `set_mse_stream_shift` repeatedly lock `PlayerInner`'s mutex.
  * When GStreamer's streaming thread fires `media-info-updated`, `let Ok(mut inner) = inner_clone.try_lock() else { return; };` ([player.rs:2271](components/media/backends/gstreamer/player.rs#L2271)) **drops the metadata event with no retry**.
  * Without `MetadataUpdated`, `HTMLMediaElement.ready_state` stays permanently at `HaveNothing` (`advance_after_metadata` sits `true` waiting forever), `change_ready_state(HaveEnoughData)` never runs, and `eligible_for_autoplay()` never flips `paused` from `true` to `false` — while the GStreamer pipeline underneath is completely healthy and decoding frames.
* **Confirming instrumentation**:
  * Add an `eprintln!` on the `Err(_)` branch of `inner_clone.try_lock()` in `connect_media_info_updated` ([player.rs:2271](components/media/backends/gstreamer/player.rs#L2271)) and `connect_state_changed` ([player.rs:2024](components/media/backends/gstreamer/player.rs#L2024)).
  * Simultaneously log `ready_state`, `paused`, `advance_after_metadata`, and `total_presented_frames()` on a 1 s heartbeat or when `VideoFrameUpdated` is early-returned at [htmlmediaelement.rs:3439](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3439) (`ready_state == HaveNothing`!).

#### #3 — `media_element_load_algorithm` (`L2164-L2174`) or `reaches_the_end_steps` (`L3061-L3074`) Flipping `paused = true` Mid-Boot Without Resume
* **Paths**: **1C** ([htmlmediaelement.rs:2164-2174](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2164-L2174)) and **1D** ([htmlmediaelement.rs:3061-3074](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3061-L3074)).
* **Why #3**:
  * **1C (`media_element_load_algorithm`)**: If the player calls `play()` before assigning `src`/`srcObject` (so `network_state == NoSource != Empty`), re-assigns `src`/`srcObject`, or attaches a WebAudio `MediaElementAudioSourceNode` (`set_audio_renderer`), Step 7.6 forces `paused = true` and rejects the `play()` promise with `AbortError`. Note that `advance_after_metadata` is also never cleared on reload.
  * **1D (`reaches_the_end_steps`)**: If a live stream's boot/preroll/ad transition fires `PlayerEvent::EndOfStream` while `current_playback_position >= self.Duration()` (which in MSE defaults to the current buffered end when `MediaSource.duration` is `NaN`), `reaches_the_end_steps` sets `this.paused.set(true)` **without calling `update_media_state()`**, and a subsequent `appendBuffer` reopens `MediaSource` (`reopen_if_ended`) and feeds a live pipeline while DOM `paused` stays permanently `true` — directly matching *"DOM paused while the pipeline underneath is healthy and decoding frames"*.
* **Confirming instrumentation**:
  * Log every write to `self.paused.set(true)` (all 5 non-constructor sites: [L650](components/script/dom/html/embedded_content/htmlmediaelement.rs#L650), [L1071](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1071), [L2166](components/script/dom/html/embedded_content/htmlmediaelement.rs#L2166), [L3065](components/script/dom/html/embedded_content/htmlmediaelement.rs#L3065)) along with `self.paused.set(false)` ([L1005](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1005), [L1274](components/script/dom/html/embedded_content/htmlmediaelement.rs#L1274)), printing `site`, `ready_state`, `network_state`, `duration`, `current_playback_position`, `player.paused()`, and `media_source.ready_state`. Since those are the **only** writes to `self.paused` in the entire engine, a single trace immediately distinguishes an active `paused.set(true)` transition from a missed `paused.set(false)` autoplay transition.
