# Feather/servo completeness audit — master roadmap inventory

Systematic inventory of missing/partial web platform capability in servo
`feather-engine` vs what Chrome ships. Ground truth: the 608 WebIDL interface
files in `components/script_bindings/webidls/` for interface existence, plus
the engine implementation state verified in the Linux lane's compat work
(scoreboard, perf arc, media arc). Verdicts:

- **IMPLEMENTED** — works on real sites (verified or strong evidence)
- **PARTIAL** — ships but with significant gaps (named)
- **STUBBED** — interface exists, throws or no-ops behind it
- **ABSENT** — no interface at all

Daily-driver impact ranking: **P0** breaks common sites outright, **P1**
degrades major-site UX visibly, **P2** niche/modern-feature absence,
**P3** edge or enterprise.

## 1. Storage

| API | verdict | impact | evidence |
|---|---|---|---|
| localStorage/sessionStorage (`Storage`) | IMPLEMENTED | P0 | WebIDL + used across all swept sites |
| IndexedDB (full IDB* family) | IMPLEMENTED | ~~P0~~ | operation-level conformance verified at Chrome parity 27/27 incl. multiEntry/cursors/abort-rollback/versionchange (inc-78); cross-restart durability verified incl. unclean kill; key layer panic-free (#445). Residual: large-dataset performance unmeasured |
| CacheStorage/Cache | IMPLEMENTED | P1 | full cache API verified incl. offline cold-boot serving (inc-69/inc-72) |
| CookieStore | IMPLEMENTED | P3 | present |
| StorageManager (estimate/persist) | IMPLEMENTED-verified | P2 | all surfaces spec-shaped; quota accounting accurate — 1MB IDB write measured correct delta (inc-199) |
| FileSystemHandle family (showOpenFilePicker etc) | **ABSENT** | P2 | no WebIDL — File System Access API missing entirely |

## 2. Workers & service workers

| API | verdict | impact | evidence |
|---|---|---|---|
| Dedicated workers | IMPLEMENTED | P0 | full Worker/DedicatedWorkerGlobalScope; used by youtube/twitch |
| Shared workers | IMPLEMENTED-verified | P2 | inc-157 CORRECTED: echo roundtrip works — the original negative was probe-self-contamination (the probe page froze itself with requestPermission). Verified working post servo#554 |
| Service workers | IMPLEMENTED-core | **P1** | registration/interception/respondWith/byte-fidelity/full CacheStorage/persistence/lifecycle all verified; offline-first PWA verified server-dead (inc-69). Residual: clients API + controllee-claiming gap (pages not controlled after activation) — the SW arc's substantive items are closed |
| Worklets (paint/audio) | PARTIAL | P3 paint module loading verified working but paint() output never composites — half-wired (inc-200); AudioWorklet absent |
| WebAssembly | IMPLEMENTED-verified | P0 | all 13 canonical wasm-feature-detect vectors pass identically to Chrome — SIMD/memory64/tailCall/relaxedSimd/exceptions included (inc-156); only inverse deviation is ungated SharedArrayBuffer (inc-155) |
| WebTransport | **ABSENT** | P3 | no WebIDL |

## 3. Media

| capability | verdict | impact | evidence |
|---|---|---|---|
| Progressive media (h264/HEVC/mp4/webm) | IMPLEMENTED | P0 | verified: plays across test matrix (gstreamer backend) |
| MSE (MediaSource/SourceBuffer) | PARTIAL | **P0** | youtube plays end-to-end — but **large seeks (>30s/backward) terminally break playback**; architectural, docs/mse-seek-analysis.md. Small near-playhead seeks work |
| Adaptive bitrate switching | PARTIAL | P1 | quality-selector present on twitch/youtube; mid-stream init-segment switches partially handled (resequence machinery) |
| EME/DRM (Widevine/PlayReady) | **STUBBED** | **P1** | only `EncryptedMediaExtensions.webidl` skeleton; no MediaKeys/MediaEncryptedEvent — netflix/prime-video-class playback impossible |
| WebCodecs (AudioDecoder/VideoDecoder/VideoFrame/encoders) | **ABSENT** | P2 | no WebIDL at all — breaks modern editors/players (mux.js-free pipelines) |
| MediaRecorder | **ABSENT** | P2 | no WebIDL |
| WebRTC (RTCPeerConnection family) | **STUBBED** | **P1** | full interface family present but no real transport stack — no video calls (meet/zoom/discord impossible) |
| MediaDevices/getUserMedia | PARTIAL | P2 | surface verified (inc-190): enumerateDevices correct, getUserMedia now rejects with proper NotFoundError (servo#614); real capture hardware-blocked + gated off behind the gstreamer webrtc-backend panic (feather engine.rs:966) |
| MediaSession | IMPLEMENTED-linux | P3 | metadata surface present + shell MPRIS bridge verified end-to-end (feather#700) — Linux media keys work |
| Audio (WebAudio full graph) | IMPLEMENTED | P1 | full AudioNode family present |
| Autoplay policy | IMPLEMENTED | P1 | defect 7 CLOSED/exonerated — github/twitch non-autoplay was viewport geometry (intersectionRatio gate unreachable in small test windows), not an engine gap; video autoplays with correct geometry, no engine change |

## 4. Graphics

| API | verdict | impact | evidence |
|---|---|---|---|
| Canvas 2D | IMPLEMENTED | P0 | full interface; verified across sweep |
| WebGL1/2 | IMPLEMENTED | P1 | full interface family incl. extensions; presentation verified in workers (#244/#246) |
| WebGPU | **STUBBED** | P2 | single `WebGPU` interface file; no GPU/GPUAdapter/GPUDevice — shader demos fail (vercel hero) |
| OffscreenCanvas | IMPLEMENTED | P2 | closed in #244/#246 arc |
| ImageBitmap/ImageCapture | IMPLEMENTED/ABSENT | P3 | createImageBitmap decode path verified functional incl. error shapes (inc-202); ImageCapture confirmed absent (camera-blocked class) |

## 5. Permissions-gated APIs

| API | verdict | impact | evidence |
|---|---|---|---|
| Notifications | IMPLEMENTED-verified | P2 | full chain works end-to-end: spec-correct async engine (servo#554 fixed the script-thread deadlock), feather prompt UI, persisted decisions — verified with real user click (inc-157 closure) |
| Clipboard | IMPLEMENTED | P1 | interface present; read/write works in shell |
| Geolocation | IMPLEMENTED | P2 | shell-new has geolocate.rs |
| Fullscreen | IMPLEMENTED | P1 | verified end-to-end (servo#368): spec-correct TypeError rejection without gesture (inc-75 — TypeError is spec-mandated, not a defect), resolve+exit with real click |
| Pointer lock | **ABSENT** | P2 | no WebIDL — breaks gaming/3D sites |
| WakeLock | IMPLEMENTED-spec-visible | P3 | promise resolves with live sentinel after feather shell auto-grant fix (inc-74); engine-side was correct all along |
| WebShare | **ABSENT** | P3 | no WebIDL |
| BatteryManager | **ABSENT** | P3 | no WebIDL |
| Vibration | **ABSENT** | P3 | mobile-only, no WebIDL |
| PushManager | **ABSENT** | P2 | no push infrastructure |
| USB/HID/Serial/NFC | INTENTIONAL-SHELL | P3 | presence-only shells by design (inc-76) — anti-fraud sign-in compatibility, #251; genuine hardware access unsupported (no backend). NFC absent |
| Gamepad | IMPLEMENTED | P3 | full interface family |
| WebXR | PARTIAL | P3 | XR interfaces + FakeXR test infrastructure present |
| Sensors (accelerometer etc) | **ABSENT** | P3 | no WebIDL |

## 6. CSS

Verified session evidence: container queries implemented (#240-series);
bg-clip:text renders solid block with glyphs INVISIBLE (verified inc-198);
backdrop-filter/filter/aspect-ratio/subgrid/has()/color-mix() are visually
verified in simple probes (inc-343); mask is confirmed non-rendering;
gap/scroll-timeline/content-visibility remain empirically unverified.
Broad CSS2.1+CSS3 base is IMPLEMENTED (15+ major sites render correctly).

| feature | verdict | impact |
|---|---|---|
| core cascade/flex/grid | IMPLEMENTED | P0 |
| animations/transitions | IMPLEMENTED | P1 — narrow transform-only dynamic-binding path implemented (inc-235/236/237); full compositor-driven transform/opacity animation remains absent |
| bg-clip:text | PARTIAL | P2 — solid-block, glyphs invisible — verified inc-198 |
| compositor animations | PARTIAL | P1 — narrow transform-only path exists; full transform/opacity compositor animation structural gap remains |
| print/media print | **STUBBED** | P3 — no print pipeline |

## 7. Platform misc

| API | verdict | impact | evidence |
|---|---|---|---|
| Navigation API | **ABSENT** | P2 | no NavigateEvent/Navigation — SPA frameworks fall back to history API (works) |
| Drag & drop | IMPLEMENTED-surface | P2 | full API surface verified incl. setData/getData roundtrip (inc-201); interactive path harness-blocked |
| Accessibility tree | PARTIAL | P1 | accesskit integration exists (ReflowPhasesRun accessibility paths); completeness unverified |
| IntersectionObserver/ResizeObserver/MutationObserver | IMPLEMENTED | P0 | all present, used by major sites |
| PerformanceObserver | IMPLEMENTED-verified | P2 | paint/LCP/longtask/resource/navigation/mark/measure all verified working (inc-170..174; LCP was implemented-but-pref-gated, enabled servo#570). Only layout-shift (CLS) absent — scoped architectural, defer recommended (inc-178) |
| EyeDropper/IdleDetector/ScreenDetailed | **ABSENT** | P3 | no WebIDL |
| PaymentRequest | **ABSENT** | P2 | no WebIDL |
| WebAuthn/passkeys | **STUBBED** | P2 | PublicKeyCredential/CredentialsContainer present but no platform authenticator bridge |
| Popover API | PARTIAL | P2 | attribute-based; CloseWatcher present |
| document.write in iframes | IMPLEMENTED (fixed #263) | P0 | was the defect-6 root cause — churn-limiter drop fixed |
| multi-process iframes | IMPLEMENTED | P0 | verified across sweep |

## 8. Networking/security

| capability | verdict | impact |
|---|---|---|
| HTTP/HTTPS+h2 | IMPLEMENTED | P0 |
| TLS fingerprint vs Chrome | PARTIAL | P1 — ClientHello hygiene shipped (#255); residual fingerprinting surface documented in #252 — datacenter-IP bot walls remain environmental, not engine |
| WebSocket | IMPLEMENTED | P0 — WS shipped in earlier arc |
| Fetch/XHR | IMPLEMENTED | P0 |
| CSP | IMPLEMENTED | P1 — CSPViolationReportBody present |
| cookies/SameSite | IMPLEMENTED | P0 |

## Ranked daily-driver gaps (the master priority list)

1. **P0: MSE large-seek** — youtube scrubbing breaks playback. Architectural (multi-week, qtdemux push-mode).
2. ~~**P0: IndexedDB completeness verification**~~ — CLOSED inc-78: 27/27 Chrome-parity operation conformance + cross-restart durability verified. Residual is large-dataset performance, not correctness.
3. **P1: EME/DRM absence** — netflix/prime-class impossible. Upstream-scale (CDM integration).
4. **P1: WebRTC stub** — no video calling. Upstream-scale.
5. **P1: compositor-driven animations** — narrowed: transform-only dynamic bindings exist (inc-235+), but opacity/full lifecycle-aware compositor animation remains structurally absent.
6. ~~**P1: service worker completion**~~ — SUBSTANTIVELY DONE: offline-first verified server-dead (inc-69); residual is the clients-API/controllee-claiming gap (multi-session structural).
7. ~~**P1: autoplay trigger chain** (defect 7)~~ — CLOSED/exonerated: viewport geometry, not an engine defect.
8. **P1: accessibility tree completeness** — Linux end-to-end bridge shipped (feather#689 AT-SPI, merged): feather is screen-reader-visible; node coverage/role completeness vs Chrome still the open verification question.
9. **P2: File System Access, WebCodecs, MediaRecorder, pointer lock, WebAuthn bridge, push, Navigation API, bg-clip:text glyph path.**
10. **P3: everything else in the tables above.**


## Appendix A — concrete stub evidence (increment 2)

Hard `unimplemented!()`/`todo!()` sites in script/dom (crash-on-hit, not silent gaps):

| site | verdict detail |
|---|---|
| cssrule.rs ×10 | CORRECTED (inc-158/159): no crash — `@counter-style`/`@font-palette-values` parse fine and are silently DROPPED from CSSOM (cssRules iteration shows them absent, no panic). Silent-absence, not crash-class |
| indexeddb/key.rs | multiEntry index keys unsupported — IDB PARTIAL confirmed concretely |
| servoparser/mod.rs | XML tokenizer plaintext state — XHTML edge |
| webxr/xrlayer.rs, xrreferencespace.rs | XR niche paths |

Correction to §6 SUPERSEDED (inc-158/159): the crash claim is stale — both at-rules parse and survive CSSOM iteration without any panic; they are silently absent from cssRules (dropped), which is spec-noncompliant but harmless. Off the crash-watch list.

## Appendix B — corrections (increment 3)

- **IndexedDB upgraded**: there IS a dedicated durable backend — `components/storage/` with rusqlite/sea-query and an `indexeddb/` submodule. Verdict: **IMPLEMENTED-core** — durable sqlite-backed storage with full object-store/index/transaction structure; the concrete gaps are narrower: multiEntry index keys unsupported (crash-path in key.rs) and edge-case conformance. Remaining risk is conformance-class, not absence-class.
- Fullscreen: `fullscreenEnabled` machinery present in document.rs — PARTIAL stands, shell-level fullscreen presentation untested.

## Appendix C — per-interface stub census (increment 4, automated)

Impl files containing unimplemented!/todo!/NotSupported markers (count is marker occurrences — proxy for partial implementation, not exact method coverage):

| interface | markers | impl file |
|---|---|---|
| CustomElementRegistry | 21 | node/customelementregistry.rs |
| CSSRule | 19 | css/cssrule.rs |
| HTMLElement | 12 | html/htmlelement.rs |
| ElementInternals | 11 | html/internals/elementinternals.rs |
| ConvolverNode | 8 | audio/convolvernode.rs |
| HTMLMediaElement | 8 | html/embedded_content/htmlmediaelement.rs |
| Document | 7 | document/document.rs |
| XRWebGLBinding | 7 | webxr/xrwebglbinding.rs |
| AudioNode | 6 | audio/audionode.rs |
| XRSession | 5 | webxr/xrsession.rs |
| BluetoothRemoteGATTCharacteristic | 4 | bluetooth/bluetoothremotegattcharacteristic.rs |
| CredentialsContainer | 4 | credentialmanagement/credentialscontainer.rs |
| DedicatedWorkerGlobalScope | 4 | workers/dedicatedworkerglobalscope.rs |
| Navigator | 4 | navigator/navigator.rs |
| BaseAudioContext | 3 | audio/baseaudiocontext.rs |
| DOMException | 3 | domexception.rs |
| PannerNode | 3 | audio/pannernode.rs |
| StereoPannerNode | 3 | audio/stereopannernode.rs |
| XRMediaBinding | 3 | webxr/xrmediabinding.rs |
| EventTarget | 2 | event/eventtarget.rs |
| FakeXRDevice | 2 | webxr/fakexrdevice.rs |
| IIRFilterNode | 2 | audio/iirfilternode.rs |
| LockManager | 2 | lockmanager.rs |
| Range | 2 | range/range.rs |
| Request | 2 | fetch/request.rs |
| XRLayer | 2 | webxr/xrlayer.rs |
| AnalyserNode | 1 | audio/analysernode.rs |
| AudioBuffer | 1 | audio/audiobuffer.rs |
| AudioBufferSourceNode | 1 | audio/audiobuffersourcenode.rs |
| BiquadFilterNode | 1 | audio/biquadfilternode.rs |
| Bluetooth | 1 | bluetooth/bluetooth.rs |
| ChannelMergerNode | 1 | audio/channelmergernode.rs |
| ChannelSplitterNode | 1 | audio/channelsplitternode.rs |
| CompressionStream | 1 | stream/compressionstream.rs |
| ConstantSourceNode | 1 | audio/constantsourcenode.rs |
| DataTransfer | 1 | datatransfer/datatransfer.rs |
| DecompressionStream | 1 | stream/decompressionstream.rs |
| DelayNode | 1 | audio/delaynode.rs |
| FontFaceSet | 1 | css/fontfaceset.rs |
| GainNode | 1 | audio/gainnode.rs |
| GamepadHapticActuator | 1 | gamepad/gamepadhapticactuator.rs |
| HTMLIFrameElement | 1 | html/embedded_content/htmliframeelement.rs |
| HTMLInputElement | 1 | html/form_controls/htmlinputelement.rs |
| HTMLVideoElement | 1 | html/embedded_content/htmlvideoelement.rs |
| ImageBitmap | 1 | canvas/imagebitmap.rs |

Interfaces with no direct same-named impl file: 36 of 608 (mixins, codegen-only, or renamed impls — weak signal, not evidence of absence).
## Appendix C caveat (increment 4b)

The census counts include spec-mandated `NotSupportedError` throws (e.g. CustomElementRegistry's spec-required duplicate-definition throw) — those are correct behavior, not gaps. The true gap signal is `unimplemented!()`/`todo!()`/`not yet supported` only; treat the table as an upper bound and cross-check per interface before acting on any row.

## Appendix D — true crash-path census (increment 5, unimplemented!/todo! only)

Total: 24 crash-path markers across just 5 files. Hitting any of these panics the script thread — the worst failure class (one stylesheet feature can take down the entire page's JS):

| markers | impl file | what crashes |
|---|---|---|
| 19 | css/cssrule.rs | CSSOM access to `@view-transition`, `@scope`, `@position-try`, `@margin`, `@font-palette-values`, `@document`, `@custom-media`, `@counter-style` rules — note: stylo PARSES these fine; the crash is when JS reads them through CSSOM (cssRules iteration). Mostly modern/niche features except `@counter-style` |
| 2 | webxr/xrlayer.rs | XR layer paths (niche) |
| 1 | webxr/xrreferencespace.rs | XR reference space (niche) |
| 1 | servoparser/mod.rs | XML tokenizer plaintext state (XHTML edge) |
| 1 | indexeddb/key.rs | IDB multiEntry index keys |

**Key insight**: the crash surface is remarkably narrow — servo's implementation breadth is high; the gaps are almost entirely silent-absence (missing interfaces per Appendix A/inventory) rather than crash-paths. The one daily-driver-relevant crash class is `@counter-style` via CSSOM; the rest are niche.

## Appendix E — forms/DOM breadth verification (increment 6)

| area | verdict | evidence |
|---|---|---|
| HTML input types | IMPLEMENTED (22 types) | full `form_controls/input_type/` modules: button checkbox color date datetime-local email file hidden image month number password radio range reset search submit tel text time url week — full spec coverage including the rare ones |
| HTML elements | IMPLEMENTED breadth | 72 HTML*Element WebIDL interfaces — near-complete HTML5 surface |
| DOM events | IMPLEMENTED breadth | 63 Event interfaces |
| Shadow DOM | IMPLEMENTED | `attach_shadow` in element.rs:699 + ShadowRoot IDL — verified working implicitly across sweep (site UI components render) |
| Custom elements | PARTIAL | CustomElementRegistry present with spec-mandated validation; ElementInternals carries the highest unimplemented-marker count (11) — form-associated custom elements incomplete |
| dynamic import() | IMPLEMENTED | 7 refs in script module machinery — post-#259 modules execute |
| popover | IMPLEMENTED-verified | `showPopover`/`hidePopover`/`:popover-open` all functional (inc-155); anchor-positioning itself confirmed ABSENT (moderate impact — kits fall back to JS positioning) |
| contenteditable/execCommand | IMPLEMENTED-verified-core | core editing at Chrome parity — selection/bold/insertText produce identical DOM (inc-154); native undo/redo stack absent (architectural, low impact — real editors use own undo models); cosmetic font-wrapper divergence |

**Pattern across increments 4-6**: servo's DOM/HTML/forms breadth is high — the failure modes are concentrated in (a) entirely absent interface families (WebCodecs/EME/FSAccess/etc), (b) a small set of CSSOM crash paths, (c) deep-feature fidelity within otherwise-implemented areas (editing, custom-element internals, accessibility tree). This inverts the naive expectation: feather is closer to completeness on the classic-web surface than on the modern-app surface.

## Appendix F — media-graph/graphics/perf-API depth (increment 7)

| area | verdict | evidence |
|---|---|---|
| WebAudio node graph | IMPLEMENTED (27 node types) | full graph minus three: **AudioWorkletNode, DynamicsCompressorNode, WaveShaperNode absent** — most music/pro-audio apps work; custom-processing apps break |
| WebGL extensions | IMPLEMENTED breadth | 18 extension interfaces (EXT*/OES*/WEBGL*/KHR*/ANGLE*) — mainstream extension coverage |
| Performance API | PARTIAL | Performance/mark/measure/navigation/resource/paint present; **longtask added in fork (#258)**; layout-shift/event-timing/first-input/LCP absent (engine-deep) |
| ARIA mixin | IMPLEMENTED (surface) | ARIAMixin present — attribute reflection works; full a11y-tree exposure completeness unverified (P1 verify candidate) |
| Serial API | PARTIAL | `Serial` interface exists but no `SerialPort` — unusable |
| wasm SIMD/threads/exceptions | VERIFIED-parity | all three pass canonical detection identically to Chrome (inc-156) |


## Appendix J — empirical verification results (increment 11)

Harnesses: /tmp/restylebench/idbtest.html, swtest.html over localhost http. Debug binary of feather-engine tip.

| API | prior verdict | empirical result | upgraded verdict |
|---|---|---|---|
| IndexedDB basic ops | IMPLEMENTED-core | upgrade/write/count/read all pass | IMPLEMENTED (confirmed) |
| IndexedDB index queries | IMPLEMENTED-verified | **STALE — SUPERSEDED (inc-177): the inc-12 verdict aged out upstream. get/getKey/getAll/getAllKeys/count all implemented and verified live (`get:2|getKey:2|getAll:2|count:2` for a two-match index probe). Only the newest getAllRecords batch API absent** | IMPLEMENTED |
| Service worker registration | PARTIAL | `navigator.serviceWorker.register()` resolves, correct scope | IMPLEMENTED (registration) |
| **Service worker activation** | IMPLEMENTED-verified | **STALE — SUPERSEDED (inc-152): activation completes, `ready` resolves, offline capstone passes end-to-end (servo#530)** | activation verified working |

Two new concrete lane-scale dig targets surfaced: (1) IDB index query hang — likely backend query path or event completion, (2) SW install→activate stall — lifecycle state machine. Both are bounded engine investigations with reliable 10-second repro harnesses.

## Appendix K — correction note (increment 12)

The increment-11 "index queries hang" diagnosis was wrong: ground-truth WebIDL inspection shows IDBIndex's query methods are commented out entirely — `getAll` is undefined, so the harness threw TypeError rather than hanging. Lesson applied: empirical harnesses need try/catch around every step to distinguish absence-class from hang-class failures. The SW activation stall verdict stands (state observable, no exception involved).

## Appendix L — IDBIndex implementation dig notes (increment 13, execution-ready)

- Script side: `idbindex.rs` has only openCursor/openKeyCursor; mirror IDBObjectStore's Get/GetAll pattern (convert_value_to_key_range + IDBRequest::execute_async with AsyncReadOnlyOperation::{GetItem,GetAllItems,Count,GetKey,GetAllKeys}).
- Async ops are generic and already exist (components/shared/storage/indexeddb.rs:286) — but they carry no index-vs-store discriminator; the enum or execute path needs an index-name/object-store-source parameter.
- Backend: sqlite schema already maintains `index_data` and `unique_index_data` tables (engines/sqlite.rs:347-351 deletion paths) + `object_store_index_model` module — index writes are maintained; what's missing is query support against them in `get_all`/get paths (sqlite.rs:178-228) which currently target the object store only.
- Scope estimate: half-day lane-scale — plumb source discriminator through execute_async → backend query dispatch → index tables; mirror 6 methods in idbindex.rs; uncomment WebIDL. Repro harness ready: /tmp/restylebench/idbtest.html (index getAll).
||||||| 947ef310846
## Appendix G — CSS feature-gate verification (increment 8)
Servo pref-gates 18+ CSS features with upstream defaults of **false** (const_default). Feather's shell explicitly opts in. Actual feather runtime state (shell-new/src/engine.rs):
| feature | feather | impact verdict |
|---|---|---|
| container queries | **ENABLED** | IMPLEMENTED (verified in perf arc) |
| backdrop-filter | ENABLED | IMPLEMENTED-verified — visual parity with Chrome for blur/saturate/brightness/invert, static AND under-motion (inc-188) |
| has() selector | ENABLED | IMPLEMENTED breadth |
| subgrid | ENABLED | PARTIAL — definite parent tracks work; fr/indefinite tracks degrade to stacking (inc-189 — documented phase-1 scope, phase-2 architectural) |
| writing-mode + text-orientation | ENABLED | IMPLEMENTED (CJK-capable) |
| font-variations | ENABLED | IMPLEMENTED |
| hyphens | ENABLED | IMPLEMENTED |
| scroll-behavior smooth | ENABLED | IMPLEMENTED |
| appearance | ENABLED | PARTIAL — native-widget theming approximate |
| starting-style | ENABLED | IMPLEMENTED |
| webkit-text-fill-color | ENABLED | IMPLEMENTED |
| **masking** | **DISABLED** | **PARTIAL/ABSENT — mask-image/mask-composite don't render: sites with masked imagery (hero gradients, avatar crops) show unmasked or missing imagery. One-flag fix candidate** |
| columns (multicol) | **DISABLED (default)** | PARTIAL — `columns`/`column-count` layouts degrade to block flow; affects magazine/news layouts |
| ellipse-corners | disabled | P3 niche |
| text-overflow, line-clamp | enabled | IMPLEMENTED |
**Actionable**: masking + columns are single-flag opt-ins pending render-fidelity verification — cheap experiment: enable both, sweep, compare. If clean, they close a visible rendering-gap class for zero engine work.
## Appendix H — wasm/editing/print/a11y depth (increment 9)
| area | verdict | evidence |
|---|---|---|
| WebAssembly core + tiering | IMPLEMENTED | `js_wasm_enabled/baseline/ion` all default **true** — full SpiderMonkey wasm with both tiers; SIMD/threads/exceptions ride SpiderMonkey defaults (verification deep-dive not done) |
| contenteditable/execCommand | IMPLEMENTED breadth | 27 dedicated command modules (bold/italic/insert*/indent/font*/hilite/sub/superscript etc) — the classic editing command surface is complete; modern InputEvent/beforeinput fidelity unverified (P1 verify for docs-class apps) |
| print | **ABSENT functional** | no print pipeline in compositing/layout — window.print() has no backend; `@media print` stylesheets parse but nothing consumes them |
| accessibility tree | PARTIAL | accesskit integrated in compositing+script (2 crate refs) — tree construction exists; node coverage/role completeness unverified end-to-end with a screen reader (P1 product-story verify) |
## Synthesis — what the audit says about feather's position
1. **Classic web surface is near-complete**: DOM, HTML, forms, CSS core, canvas, WebGL, WebAudio, storage, workers, events — implemented breadth across the board, verified on 15+ real sites.
2. **The modern-app surface is the gap**: WebCodecs/EME/WebRTC/FileSystemAccess/WebGPU-absence block the 2020s application class (video editors, DRM streaming, video calls, local-file apps, ML demos).
3. **Crash surface is tiny but pointed**: one `@counter-style` CSSOM access kills a script thread — cheap to fix (return empty rule objects), high value per line.
4. **Single-flag wins exist**: masking + multicol are disabled-by-default opt-ins that downstream feather can enable after a verification sweep.
5. **Media is the P0 frontier**: MSE large-seek (architectural), autoplay trigger-chain (lane-scale), EME (upstream-scale) — in that order of tractability.
## Appendix I — correction to increment 8 (increment 10)
The masking/columns "single-flag win" recommendation was wrong — corrected by feather shell's own documented pref audit (shell-new/src/engine.rs comments, citing sec-spec-comp-2 evidence):
- **masking**: parsing-only — zero mask-image paint code exists in components/layout. Enabling the pref would make `@supports(mask-image)` lie and render icons as solid boxes. Verdict stays **ABSENT-functional**; the fix is WebRender mask painting (lane-scale-plus, not trivial but bounded).
- **multicol**: parsing-only — zero multicol layout implementation. Same lying-supports failure mode. Verdict **ABSENT-functional**.
**Revised actionable list**: no free flags remain — every disabled pref is disabled because the implementation behind it is absent. The cheap high-value items are instead: (1) `@counter-style` CSSOM crash fix (return empty rule objects rather than panic — small), (2) WebRender mask painting (bounded, visible win on icon-heavy sites), (3) autoplay trigger-chain dig (defect 7).

## Appendix L-correction — IDBIndex scope reassessment (increment 15)

Increment 13's "backend already maintains index tables, implementation is plumbing" was **wrong** — verified false on implementation attempt:
- `index_data`/`unique_index_data` tables exist in schema (create.rs:55-69) but are **never written** — zero INSERT statements anywhere in the backend; only deletion cascades reference them.
- `create_index` only registers metadata in `object_store_index` — no backfill of existing records.
- Index keys cannot be extracted backend-side: values are opaque structured-clone blobs; key-path evaluation is script-side knowledge that must be computed at write time and passed with PutItem — script-side write path doesn't do this today.
- Even index **cursors** are suspect: `AsyncReadOnlyOperation::Iterate` carries no index-vs-store discriminator — an index cursor's backend iterate targets the object store, so ordering/keys are wrong-by-construction for index iteration, not just the commented-out methods.

True scope: index-key extraction on writes + backend index-table maintenance + create_index backfill + query plumbing + script methods + WebIDL — multi-session, borderline upstream-scale. **Reclassified OUT of lane-scale P0**; the audit's P0 lane-scale slot is now empty. Recommendation: treat as a planned feature arc if IDB-dependent app-class sites justify it, not a quick win.

## Appendix M — SW activation stall root cause pinpointed (increment 14)

`serviceworker_manager.rs:418` — `try_activate_registration` is literally `// TODO: implement.` (empty body, unused param). The install→activate lifecycle dead-ends by construction: FinishInstall messages arrive, find the registration, call try_activate, which does nothing. Workers stall in `installing` forever, exactly as measured.

Scope estimate for real SW activation: the spec Try Activate steps are bounded (waiting-worker transition, activate event dispatch, controllee claiming) but activation is useless without fetch interception — which is the bigger half (navigation/resource routing through active workers). Honest sizing: activation alone lane-scale (~half day incl. verification), activation+interception multi-day/upstream-scale. Recommend: implement activation + activate-event first as a standalone correctness increment (unblocks SW-dependent sites' non-fetch paths), scope interception separately.

## Appendix N — empirical API presence matrix (increment 16, measured not assumed)

Runtime feature-detection on feather debug build (apitest harness, localhost secure-ish context). Corrects several assumption-based verdicts:

**Present that the audit had marked absent** (presence ≠ function — stub status unverified): `serial`, `usb`, `hid`, `wakelock` (navigator.wakeLock), `share` (navigator.share), `gamepad`, `BroadcastChannel`, `SharedWorker`, Notification (permission=default — full API surface present).
**Confirmed absent**: File System Access (showOpenFilePicker/showDirectoryPicker), Navigation API, WebCodecs (VideoEncoder), WebTransport, speech recognition + synthesis, MIDI, bluetooth, vibrate, DeviceMotion, EyeDropper.
**pointerlock**: `"pointerLockElement" in document` false — confirmed absent.
**clipboard**: present including readText — functional verification still needed (presence of the object proves nothing about the permission/IO path).
**webrtc/webauthn/webgpu**: present as interfaces — consistent with the audit's present-but-stubbed verdicts.

Correction applied: the "55 absent interfaces" census overstates absence for serial/usb/hid/wakelock/share — those interfaces EXIST; their verdict class shifts to unverified-stub. The accurate absence list narrows to: FS Access, Navigation API, WebCodecs, WebTransport, pointer lock, speech (both), MIDI, bluetooth, EyeDropper, PaymentRequest, PushManager.

## Appendix O — functional discrimination of present interfaces (increment 17, measured)

Promise-level probing (functest harness) — presence-vs-function verdicts:

**Real implementations** (calls resolve with meaningful results):
- **clipboard writeText + readText** — full round-trip works
- **wakeLock.request("screen")** — resolves with sentinel object
- **storage.persist/estimate** — persist resolves true, quota ~1GB
- **permissions.query** — resolves states
- **gamepad API** — present, functional shape (0 slots on VM expected)

**Misleading shells** — interfaces exist but methods missing entirely (`getDevices is not a function` on usb/serial/hid): these are empty object shells, worse than honest absence — feature detection passes then blows up at call time. Sites doing `if (navigator.usb)` then calling methods will throw. Verdict: STUBBED-hostile, should either implement or hide.

**Spec-mandated throws**: navigator.share → NotSupportedError (correct behavior for unsupported, but functionally absent).

**webgpu**: requestAdapter resolves null — no GPU backend behind the interface (expected on VM but the null-resolution path confirms no software fallback wired).

**sw-controller**: not-controlled after activation — consistent with the documented controllee-claiming gap; SW activation (#276/#277) does not yet make pages controlled.

## Appendix P — second empirical round: modern UI primitives + boundary APIs (increment 18, measured)

**Present**: popover, CloseWatcher, DragEvent/InputEvent constructors, beforeinput, selection API, all observer classes incl. ReportingObserver, webauthn platform-authenticator surface, SharedWorker construction (constructs successfully).
**Absent**: View Transitions, ScrollTimeline, PaymentRequest, PushManager, IdleDetector, ContactPicker, documentPictureInPicture.
**Boundary verdicts**:
- fullscreen: rejects without user gesture (spec-plausible path — API machinery exists, gesture-gated behavior unverified)
- notifications: requestPermission resolves granted (promise machinery works; real prompt UX untested in auto-grant env)
- **WebRTC honest error confirmed**: `NotSupportedError WebRTC is not available: backend failed to initialize` — the no-transport verdict is exact: construction itself fails cleanly, so sites can feature-detect failure via try/catch but NOT via interface presence (misleading-shell class again, though it at least errors on construction rather than later).

**Net correction to the master list**: the modern-app-surface gap is confirmed as WebCodecs/EME/WebRTC-transport/FSAccess/WebGPU-backend/Navigation-API; the modern-UI-primitive surface (popover/closewatcher/observers/clipboard/wakelock) is largely PRESENT — feather's app-compat gap is narrower than raw interface counting suggested: concentrated in media/DRM/transport/file-access, not UI primitives.
