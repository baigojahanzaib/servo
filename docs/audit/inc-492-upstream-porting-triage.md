# inc-492: Upstream servo porting triage (fork point 2026-11-23)

Standing series per coordinator directive 2026-12-08: port upstream servo/servo PRs merged since the fork point `170fe92389a` into feather-engine, one-directional, small reviewable PRs. Heavy areas (paint/compositor, animation machinery, anchor/layout, memory reporters) are skipped or flagged for decision.

## Counts

- upstream commits since fork point: **310**
- already ported (PR number appears in feather-engine log): **69**
- heavy-area flagged (conflict review needed): **38**
- clean port candidates: **203**

## Priority 0 — crash/stability candidates

| commit | subject | components |
|---|---|---|
| `09707740d7` | script: Gracefully handle missing editing host in `Node::is_collapsed_line_break` (#50413) | script,wpt |
| `104f54e95d` | base: Extend `is_cjk` to contain Hangul and more obscure variants (#50341) | shared |
| `a795b2a0cb` | script: Dirty `<textarea>` when `cols` attribute changes (#50392) | script,wpt |

## Priority 1 — correctness fixes

| commit | subject | components |
|---|---|---|
| `0ad37176b1` | script: Fix custom element name validation (#50427) | script,wpt |
| `0ed16f7694` | script: Fix lazy initialization of DebuggerGlobalScope for Workers (#50580) | script |
| `1a23561f3f` | android: Fix gstreamer MallocSizeOf missing implementation (#50405) | media |
| `1a9193058c` | servo: Fix a compilation warning related to `GenericSender` when building unit tests (#50324) | servo |
| `262289fea1` | tests: Fix `display-contents-text-line-height-quirks.html` to wait for Ahem to be ready (#50352 | wpt |
| `3a6d1e7c87` | script: Fix servo_build_id using garbage address (#50565) | script |
| `3bef36391b` | storage: Fix the typo in `ClientStorageErrorr` (#50511) | shared,storage |
| `44127b3d96` | build: bump fixedbitset from 0.5.7 to 0.5.9 (#50202) | Cargo.lock |
| `4e3c0623fa` | wpt: Enable more clip-path related WPT (#50505) | wpt |
| `553d004bee` | net: Fix test failure due to missing aws-lc-rs flag (#50339) | net |
| `8a2a9a3fa4` | script: Fix several issues with input content handling (#50292) | script,wpt |
| `ad76308846` | webxr: Remove `"gamepad"` as a transitive WebXR feature dependency, fix dropped `"select"` even | script,script_bindings,servo |
| `cff8098e32` | wpt: Add missing opener relation. (#50343) | wpt |
| `e8df2a4990` | Fix `mach test-wpt` passing `--temporary-storage` twice (#50459) | wpt,wpt |
| `f9f12ca5dd` | servoshell: Fix OpenGL 4.0/4.1 classification in accelerated_gl_media::api (#50464) | servoshell |

## Priority 2 — features/implementations

| commit | subject | components |
|---|---|---|
| `0734dd293b` | script: Implement the `CSSStyleProperties` interface (#50412) | script,script_bindings,wpt |
| `0e2564fbde` | wpt: Avoid timeout with broken implementation. (#50344) | wpt |
| `119506632d` | script: Add error messages for CookieStore (#50561) | script,tidy |
| `2820b6e7c3` | constellation: Add a shared worker manager (#49992) | Cargo.lock,constellation,script |
| `2ccf46dd59` | script: Implement `CSSPositionTryRule` and `CSSPositionTryDescriptors`  (#50508) | script,script_bindings,wpt |
| `2f16f5b7db` | media-audio: Implement DelayNode cycle handling (#48584) | media,wpt |
| `3a8969c601` | build: bump android-gradle-plugin from 9.5.2 to 9.5.3 in /support/android/apk (#50281) | android |
| `3f9c045181` | script: Support WebGL canvases as a DrawImage source. (#50628) | script,wpt |
| `456bb74e7a` | webgl: Implement texSubImage2D with size for TexImageSource (#50280) | script,script_bindings,wpt |
| `59e6d4cb3c` | script: Add error messages for canvas state. (#50626) | script,tidy |
| `6e8c6c31b3` | storage: Implement CacheStorage.keys() (#50569) | Cargo.lock,script,script_bindings |
| `793b3ab930` | script: Implement FontFaceSet.check() (#50571) | script,script_bindings,wpt |
| `9681341d73` | build: bump com.ncorti.ktfmt.gradle from 0.28.0 to 0.29.0 in /support/android/apk (#50530) | android |
| `9685059954` | service workers: implement try_activate (#49861) | script,shared,wpt |
| `a3b5f4e670` | script: Implement `SVGElement.ownerSVGElement` (#46041) | script,script_bindings,wpt |
| `ad58781897` | script_bindings: Atomize supported property names as UTF-16 (#50348) | script_bindings,wpt |
| `b58f3fe6cd` | net: Add backpressure support (#50389) | net,shared |
| `bcc48a0f0e` | script: Implement CookieStore for ServiceWorker (#50570) | Cargo.lock,Cargo.toml,script |
| `cfa4ca8a12` | capi: add servo_webview_evaluate_javascript (#49331) | capi,capi |
| `d105e75464` | script: implement `CSSKeyframesRule.length` (#50367) | script,script_bindings,wpt |
| `e10f8bb5fc` | vedro: Add the vedro-types and vedro crates and move the client storage registry into vedro (#5 | Cargo.lock,Cargo.toml,shared |
| `e61a1d11e5` | mach: Add `--check` option to `fmt` (#50534) | servo |
| `efbe4b182c` | build: bump gradle-wrapper from 9.9.2 to 9.9.3 in /support/android/apk (#50531) | android |
| `f6c9dcd134` | build: bump gradle-wrapper from 9.9.1 to 9.9.2 in /support/android/apk (#50282) | android |
| `feed9efe62` | script: Implement WebDriver "Get Computed Label" method (#50375) | script,shared,webdriver_server |

## Priority 3 — other

| commit | subject | components |
|---|---|---|
| `015bc0a484` | script: Clean up spec comments for `<form>` element submit steps (#50544) | script |
| `02505c9201` | fonts: Only take a `read()` lock when the key already exists in `Font::key` (#48399) | fonts |
| `03a8d4980c` | script: Notify embedder input events that "update the rendering" will never dispatch (#50321) | script,wpt |
| `055503beaa` | android: Simplify alert display logic (#50524) | android |
| `0a9ccb4576` | script: Store frozen iframe name as DOMString. (#50347) | script |
| `0ed528146f` | script: Don't match link elements with :link (#50433) | script,wpt |
| `13e9668aae` | script: Update status of CSS-connected FontFaces (#50415) | fonts,script,wpt |
| `1a17f1bc87` | script: Close a top-level window when pipeline exits (#50097) | script |
| `20389232f8` | script: Enable reflection for various table attributes (#50426) | script,script_bindings,wpt |
| `210a24fdfa` | android: Stop conditionally performing updates (#50559) | android |
| `289ba673ed` | webgpu: Update to wgpu v31 (#50119) | Cargo.lock,Cargo.toml,script |
| `34fde6787b` | script: Introduce `Node::get_root_node_unrooted` (#50520) | script |
| `38649197bc` | script: Ensure selections in `<input>` placeholders are always collapsed (#50470) | script,shared,wpt |
| `38a9b7dd29` | config: Let `layout_css_writing_mode_enabled` enable more Stylo prefs (#50386) | config,wpt |
| `3a0912530d` | replacing borrow_mut with safe_borrow_mut in writablestreamdefaultwriter.rs (#50382) | script |
| `3bca5e9cc1` | webgl: Convert RED and RG DOM sources to float (#50581) | webgl,wpt |
| `3f74806e23` | script: Avoid unnecessary synchronous reflows during aborts. (#50363) | script |
| `40745e65b0` | script: Use `id_map` to match `<label for>` where possible. (#50515) | script |
| `42c74c30c5` | script: Use rooted_vec in Node::fullscreen_removing_step (#50478) | script |
| `42d49f9ee8` | script: Use ensure_blob_referenced_by_url_is_kept_alive in prefetch.rs (#50291) | script |
| `49b73256fd` | script: Introduce `form_owner_unrooted` (#50547) | script |
| `4efd57711a` | script/embedder: Expand the IME API (#49443) | script,servo,shared |
| `538d76323b` | servoshell: Forward accesskit action requests to servo (#50276) | servoshell |
| `5ee9a9fff2` | xhr: Only let upload listeners force a CORS preflight for async requests with a body (#50472) | script |
| `6d8254dd24` | net: Store connection timing attributes in `ConnectionTimingInfo` (#50402) | script,shared |
| `6dfbdc284a` | indexeddb: Persist renaming object stores  (#50498) | script,shared,storage |
| `6fef084abd` | xhr: Clear `responseURL` when setting the response to a network error (#50500) | script,wpt |
| `73ddfed28c` | script: Expose `WebGL2` interfaces in `Worker` (#50476) | script,script_bindings,wpt |
| `757d9b6a66` | script: stub out Speech Synthesis api (#38472) | Cargo.lock,Cargo.toml,config |
| `78570c7b70` | script: Trigger a reflow when the documentElement is dynamically replaced (#50364) | script,wpt |
| `7b5583f62b` | script: Cache the selectors parsed for matches(), closest() and querySelector() (#50187) | script,wpt |
| `81afba3e16` | constellation: Initialize session history immediately for new browsing contexts. (#50361) | constellation |
| `8505749d84` | storage: Ensure storage dir is always respected (#50399) | storage |
| `87f86fa61e` | storage: Decouple the client storage registry engine from IPC and Servo types (#50460) | storage |
| `881701241e` | Distinguish between storage, cache, and configuration directories (#50228) | .gitignore,Cargo.lock,config |
| `88d7461494` | android: Simplify url retrieval logic (#50287) | android |
| `8963ea8428` | android: Extract Activity contents into own functions (#50535) | android |
| `8f5fb69f00` | android: Simplify title retrieval logic (#50108) | android |
| `8fd1e1f074` | script: replace borrow_mut with safe_borrow_mut in servoparser/mod.rs (#50420) | script |
| `90c69f7d69` | script: Create initial about:blank for auxiliary browsing contexts separately from navigations. | script,wpt |
| `9236540138` | cargo: Update mozjs to include SpiderMonkey 153.8 (#50213) | Cargo.lock,Cargo.toml |
| `92b01f97d9` | script: Stop using `Window::layout_reflow_deprecated` for `QueryMsg::ScrollParentQuery` (#50288 | script |
| `96584d44e7` | script: Cache returned collection for some attributes declared [SameObject] (#50165) | script,unit,wpt |
| `985d31dff9` | fonts: Limit the size of `Font`'s shaping cache (#50153) | fonts |
| `9d393448d8` | script: expose image alt text to embedders (#50028) | script,servo,shared |
| `9eeb8a0b70` | fonts: Handle the index of the font in collections in the OHOS font list. (#50293) | fonts |
| `9ff2fc90a2` | script_bindings: Smaller DOMString optimization to convert less (#50458) | script,script_bindings |
| `a334a0b7ea` | servo: geolocation provider for Linux (#49179) | Cargo.lock,Cargo.toml,config |
| `a5b7dcc30d` | script: Use UrlWithBlobClaim::for_url in favicon.rs (#49774) | script |
| `a8b8c135c7` | script: Remove the `:active` state workaround for UA widgets (#50416) | script,wpt |
| `a8f9e6bdba` | base: Update unicode_block.rs (#50345) | shared |
| `a9fbe364df` | indexeddb: Align key handling to spec (#50350) | script,wpt |
| `acae4450ad` | script: Move `DelayNode` `maxDelayTime` constraint check into constructor. (#50572) | script,wpt |
| `af807c2a00` | stylo: Allow LonghandsToSerialize to check for initial value regardless of pref (#50203) | Cargo.lock,Cargo.toml |
| `b22988cf63` | webgl: Validate TexImageSource formats in WebGL 2 (#50590) | script,shared,wpt |
| `b4e3cde3a8` | script: Avoid cloning token lists for read-only consumer (#50289) | script,manual |
| `b6d955627e` | servoshell: Register protocol handler on Android and OHOS (#50519) | servoshell |
| `c142076633` | script: Have cached element unrooted in HTMLCollection::Item (#50489) | script |
| `c1d64d4448` | script, media: Close audio ctx & media elements on doc unload and tab close (#49504) | media,script,wpt |
| `c5aa89a439` | script: Use ensure_blob_referenced_by_url_is_kept_alive in layout_image.rs (#49635) | script |
| `ca435d4c41` | stylo: Pin Stylo to a commit hash in its main branch (#50249) | Cargo.lock,Cargo.toml |
| `cc6e4d303b` | replacing borrow_mut with safe_borrow_mut in transformstream.rs (#50368) | script |
| `d16bc51c60` | fonts: Skip duplicate @font-face rules in diff (#50494) | fonts,wpt |
| `d323c84f3a` | script: Use the child text content for HTMLTextAreaElement.defaultValue (#50369) | script,wpt |
| `d3cf70bc57` | indexeddb: Advance the connection queue in `IndexedDBManager::abort_pending_upgrades` (#50366) | storage |
| `d4691673f3` | script: Always match user and content rules in UA widgets (#50404) | script |
| `d79ce4f60f` | script: Create initial about:blank for nested browsing contexts separately from navigations. (# | script,wpt |
| `d8e207f845` | script: Enable `HTMLHeadingElement.align` reflection (#50398) | script,script_bindings,wpt |
| `d9319bf4c3` | script: Only fire iframe load events for non-initial about:blank documents. (#50346) | constellation,script,shared |
| `d9a5918b64` | capi: let embedders send mouse, wheel and keyboard events (#49334) | shared,capi,capi |
| `dde3fd6608` | script: Extract Window creation and WindowProxy setup into reusable method. (#50388) | script |
| `de42112931` | script: Introduce `containing_shadow_root_unrooted` in `NodeTraits` (#50563) | script |
| `dfa8d957f8` | capi: let embedders start frames with a refresh driver (#49403) | shared,capi,capi |
| `e3044ea810` | replacing borrow_mut with safe_borrow_mut in writablestream.rs (#50370) | script |
| `ec9d436879` | fonts: Share more variation code between platforms (#50175) | fonts |
| `f28516c111` | devtools: Skip locked mutex when reporting memory usage (#50529) | default-resources,devtools,script |
| `f4085321e0` | script: Deduplicate `ImageCache::add_listener` by `PendingImageId` for pending images in `Windo | script,wpt |
| `f4baaccb23` | webgl: Convert DOM sources by format instead of internal format (#50490) | webgl,wpt |
| `f6387a2e7c` | canvas2d: Remove vello backend (#50575) | Cargo.lock,Cargo.toml,canvas |
| `f82f445f6f` | script: Handle two more AccessKit actions. (#50587) | script,servo |
| `f94a03e4f3` | capi: let embedders serve custom URL schemes (#49332) | Cargo.lock,capi,capi |
| `fafd985ed0` | fetch: Allow overriding a disturbed Request's body in the Request constructor (#50499) | script,wpt |

## Priority 4 — infra/tests/deps (port lazily)

| commit | subject | components |
|---|---|---|
| `02d6150c40` | build: bump zstd from 0.14.3 to 0.14.4 (#50354) | Cargo.lock |
| `04cf4be5c0` | build: bump pollster from 1.0.1 to 1.0.3 (#50326) | Cargo.lock |
| `0b15b34c2a` | build: bump jiff-core from 0.1.4 to 0.1.8 (#50334) | Cargo.lock |
| `0b3dbcf295` | deps: Bump Mozilla python packages (#50576) | requirements.txt |
| `0f32080a62` | build: bump clap_lex from 1.1.1 to 1.1.2 (#50200) | Cargo.lock |
| `1863e200ac` | build: bump cfg-expr from 0.20.10 to 0.20.11 (#50207) | Cargo.lock |
| `1a1931a54f` | build: bump errno from 0.3.14 to 0.3.15 (#50303) | Cargo.lock |
| `1e7a9bd485` | wpt: Remove stale shadowrealm expectations in `/streams` (#50633) | wpt |
| `207fbb4363` | wpt: set `layout_css_anchor_positioning_enabled` for css anchor tests (#50506) | wpt |
| `2401150d79` | libservo: Wait for click dispatch in LCP click-and-reload test (#50453) | servo |
| `260c90f497` | build: bump clap from 4.6.7 to 4.6.8 (#50199) | Cargo.lock |
| `2636fc832a` | android: Run `mach` Gradle builds using daemon (#50546) | servo |
| `26b0412ac8` | build: bump zerocopy from 0.8.63 to 0.8.64 (#50330) | Cargo.lock |
| `2a11d36081` | build: bump simd_helpers from 0.1.0 to 0.1.1 (#50443) | Cargo.lock |
| `2bf3b0d78e` | build: bump pin-project-lite from 0.2.17 to 0.2.18 (#50357) | Cargo.lock |
| `2f516d13c6` | deps: Bump curve25519-dalek from 5.0.0 to 5.1.0 (#50337) | Cargo.lock |
| `2f75be05c2` | build: bump crc32fast from 1.5.5 to 1.5.6 (#50442) | Cargo.lock |
| `32699b75f3` | ci: Run wpt in a docker container (#50543) | workflows,ci,servo |
| `36f20058a3` | script: Enable service workers for IndexedDB WPT tests (#50528) | script,wpt |
| `380e7e9cb7` | build: bump pin-project from 1.1.13 to 1.2.0 (#50355) | Cargo.lock |
| `3afe808ea0` | build: bump regex from 1.13.1 to 1.13.2 (#50315) | Cargo.lock |
| `3ebc4575fe` | deps: Upgrade `serde_json` to 1.0.157 (#50578) | Cargo.lock |
| `409df1f26c` | wpt: Track cache storage (#50568) | wpt |
| `49586f7513` | ci: Consolidate setup into shared action (#50396) | actions,workflows |
| `4963127427` | build: bump hyper from 1.12.0 to 1.13.0 (#50440) | Cargo.lock |
| `496a7546c8` | build: bump bpaf from 0.9.28 to 0.9.29 (#50316) | Cargo.lock |
| `4f1e032644` | deps: Bump rustls from 0.23.46 to 0.23.48 (#50556) | Cargo.lock |
| `4f37ca0cfa` | build: bump brotli from 9.1.1 to 9.1.3 (#50208) | Cargo.lock |
| `50c6aee7c0` | build: bump ahash from 0.8.12 to 0.8.13 (#50441) | Cargo.lock |
| `5267842c9d` | build: bump allocator-api2 from 0.2.21 to 0.2.22 (#50333) | Cargo.lock |
| `64958917dd` | build: bump cc from 1.11.3 to 1.12.0 (#50550) | Cargo.lock |
| `74b969f396` | wpt: Enable ServiceWorker for encoding tests (#50631) | wpt |
| `765a3f50cc` | build: bump toml_parser from 1.1.5+spec-1.1.0 to 1.1.6+spec-1.1.0 (#50307) | Cargo.lock |
| `7e112e7f2e` | chore: Remove lingering WebVR references (#50611) | script,shared,manual |
| `83f5e13781` | build: bump serde_with from 3.24.0 to 3.25.0 (#50358) | Cargo.lock |
| `8468a8f317` | Sync WPT with upstream (29-11-2026) (#50309) | wpt |
| `8681de0684` | build: bump walkdir from 2.5.0 to 2.5.1 (#50336) | Cargo.lock |
| `86cac8e4cf` | tests: Disable test which DoS wpt server and rewrite to report request fail (#50410) | wpt |
| `8cdc53d471` | build: bump brotli-decompressor from 6.3.1 to 6.3.2 (#50209) | Cargo.lock |
| `8db99eec27` | build: bump mio from 1.2.4 to 1.2.5 (#50304) | Cargo.lock |
| `93a737e382` | build: bump yeslogic-fontconfig-sys from 6.0.1 to 6.0.2 (#50552) | Cargo.lock |
| `9b26faeb33` | build: bump anyhow from 1.0.104 to 1.0.105 (#50438) | Cargo.lock |
| `9b62fcc169` | build: bump toml_edit from 0.25.18+spec-1.1.0 to 0.25.20+spec-1.1.0 (#50311) | Cargo.lock |
| `9ec913e18d` | build: bump zstd-safe from 8.2.0 to 8.3.0 (#50318) | Cargo.lock |
| `9fb61ff934` | build: bump ctor from 1.0.13 to 1.0.14 (#50204) | Cargo.lock |
| `a0e434f423` | ci: Cancel obsolete pull request `main.yml` runs (#38138) | workflows |
| `a2258eff92` | wpt: Enable service worker for several Fetch tests (#50536) | wpt |
| `a44566636a` | build: bump yuv from 0.8.20 to 0.8.21 (#50437) | Cargo.lock |
| `a4a23742d0` | build: bump zeroize from 1.9.1 to 1.9.2 (#50305) | Cargo.lock |
| `a5fdc4c556` | ci: Only run performance and coverage when pushing to `main` (#50251) | workflows,servo |
| `a61503962f` | build: bump jiff from 1.0.0 to 1.0.2 (#50301) | Cargo.lock |
| `ae0f1e2519` | build: bump postcard from 1.1.3 to 1.2.0 (#50312) | Cargo.lock |
| `aed501cf10` | build: bump compression-codecs from 0.4.47 to 0.4.48 in the compression-related group (#50299) | Cargo.lock |
| `b28111d2cf` | build: bump vello from 0.11.0 to 0.12.0 (#50205) | Cargo.lock,Cargo.toml |
| `b420242df4` | build: bump async-compression from 0.4.52 to 0.4.54 in the compression-related group (#50434) | Cargo.lock |
| `b68ea76970` | build: bump jiff-tzdb from 0.1.9 to 0.1.10 (#50300) | Cargo.lock |
| `b895a4eb87` | build: update tikv-jemallocator to 0.8 (#50621) | Cargo.lock,Cargo.toml |
| `b9fd35a987` | script: Enable service worker for Wasm tests (#50566) | script,wpt |
| `c3e5593794` | build: bump litrs from 1.0.1 to 1.1.0 (#50436) | Cargo.lock |
| `c86cb1f1ed` | build: bump zcheapstr from 1.2.0 to 1.4.0 (#50356) | Cargo.lock |
| `ca936b063a` | wpt: enable CSS anchor positioning tests (#50465) | wpt |
| `cc2b8dd3a5` | wpt: Enable css/css-viewport/zoom tests (#50503) | wpt |
| `cd363d44e7` | build: bump smallvec from 1.16.5 to 1.16.6 (#50331) | Cargo.lock |
| `cf29508491` | wpt: Enable temporary storage on official wpt runner (#50449) | wpt |
| `d253cdfb4b` | build: bump ipnet from 2.12.2 to 2.12.3 (#50560) | Cargo.lock |
| `d2dbe8ba56` | release: Bump version to 0.9.0 (#50383) | Cargo.lock,Cargo.toml,servoshell |
| `d30b05f45f` | build: bump toml from 1.2.1+spec-1.1.0 to 1.2.2+spec-1.1.0 (#50359) | Cargo.lock |
| `d6d66e199e` | capi: Reduce boilerplate for new tests. (#50623) | capi |
| `de3e61a404` | ci: Deny warnings for unit-tests (#50542) | workflows |
| `de6589ebed` | build: bump arrayvec from 0.7.8 to 0.7.9 (#50551) | Cargo.lock |
| `de7ad3c8fe` | build: bump zstd-sys from 2.1.2+zstd.1.5.7 to 2.1.3+zstd.1.5.7 (#50306) | Cargo.lock |
| `e43ee8bf26` | build: bump bytes from 1.12.1 to 1.12.2 (#50328) | Cargo.lock |
| `e654ae1aea` | build: bump h2 from 0.4.20 to 0.4.21 (#50439) | Cargo.lock |
| `ea0fb4647d` | build: bump hashbrown from 0.17.1 to 0.17.2 (#50317) | Cargo.lock |
| `ebfbd00ace` | build: bump warp from 0.4.3 to 0.4.4 (#50332) | Cargo.lock |
| `f4bc574b80` | build: bump cc from 1.11.2 to 1.11.3 (#50313) | Cargo.lock |
| `f7c26f4d14` | build: bump rand from 0.10.3 to 0.10.4 (#50201) | Cargo.lock |
| `f7f4da74ee` | build: bump filetime from 0.2.29 to 0.2.30 (#50302) | Cargo.lock |

## Heavy-area flagged — needs explicit decision per item

| commit | subject | flags |
|---|---|---|
| `5c41beecd2` | layout: Properly handle RTL text in selection painting (#50577) | layout(anchor) |
| `a50fb3f18c` | layout: Add support for `aria-label` (#50512) | layout(anchor) |
| `e9ab968715` | layout: Push BiDi control characters for root of inline formatting contexts (#50583) | layout(anchor) |
| `8f321a5a1c` | layout: Avoid some conversions between logical and physical sizes (#50526) | layout(anchor) |
| `cdcb5acab6` | layout: Have `outline-style: auto` render more like other web engines (#50513) | layout(anchor) |
| `d1318ae998` | paint: Change a couple references to "compositor" to "paint" (#50485) | paint/compositor |
| `e7dc3166bb` | script: Size the fill bar for `<meter>` and `<progress>` logically (#50495) | layout(anchor) |
| `1d9c009316` | layout: Store an `Option` of `ShapedTextSlice` in `TextFragment` (#50510) | layout(anchor) |
| `36daa82de2` | layout: Style `<meter>` with `::-moz-meter-bar` (#50492) | layout(anchor) |
| `e82c622cda` | layout: Expose `id` attribute of elements in the accessibility tree. (#50507) | layout(anchor) |
| `394406230b` | stylo: Remove internal-only `LengthUnit::ServoCharacterWidth` (#50474) | layout(anchor) |
| `0bc4314559` | layout: Change NodeExt::with_fragment to call the callback on an empty slice to avoid cloning F | layout(anchor) |
| `5a5d261798` | layout: add a pref for enabling css anchor positioning (#50486) | layout(anchor) |
| `4f40ee5801` | layout: Some fixes for `<input type="range">` (#50482) | layout(anchor) |
| `a533a8bbc9` | layout: Clamp flex gap to zero when container has no items or lines (#50290) | layout(anchor) |
| `9b668fe54d` | layout: Let intrinsic inline size of `<input>` respect `size` (#50390) | layout(anchor) |
| `9b8eb38bef` | style/layout: Allocate space in the `<input type=range>` widget for the thumb (#48493) | layout(anchor) |
| `1127d08bb6` | layout: Update code comments after resolution of issue in Paint Timing specification (#50477) | layout(anchor) |
| `ce3c63e878` | paint: Avoid copying font data when uploading to WebRender in single process mode (#50452) | paint/compositor |
| `15fd28addc` | layout: Remove code that updates the origin of `BaseFragment`'s rect (#50473) | layout(anchor) |
| `6b4e00715c` | layout: Recalc baselines after `align-content` (#50456) | layout(anchor) |
| `bac970f3bc` | layout: Remove deprecated `LogicalRect` conversion methods (#50467) | layout(anchor) |
| `41bb5619bb` | layout: Start using vertical font metrics in inline layout (#50455) | layout(anchor) |
| `a620bc71ed` | Initialize fragments without a position (#50384) | layout(anchor) |
| `abd1e0510b` | layout: Store `FontRef` on the `TextFragment` (#50454) | layout(anchor) |
| `52b46ae773` | layout: Map more a11y roles from HTML elements (#50411) | layout(anchor) |
| `b7ba37c139` | servoshell: upgrade to egui 0.38 and accesskit 0.25 (#50446) | layout(anchor) |
| `f565343688` | fonts: Add an initial implementation of vertical font metrics (#50378) | layout(anchor) |
| `08b5b6e551` | layout: Switch UA styles to logical properties (#50421) | layout(anchor) |
| `97b23d9b2e` | paint_api,script,layout: Share the logic for determining scroll ranges (#50385) | layout(anchor) |
| `19c8d8fcf3` | layout: Compute a11y heading level from h1-h6 tags.  (#50381) | layout(anchor) |
| `4078b50c7f` | layout: Only use a definite block size for grid items if Taffy says so (#50283) | layout(anchor) |
| `4edd34fa05` | Upgrade Taffy to v0.16.1 (#50371) | layout(anchor) |
| `dc7110bb63` | layout: Let intrinsic inline size of `<textarea>` respect `cols` (#50351) | layout(anchor) |
| `3ee036b9ab` | layout: Correctly implement `<a>` a11y role mapping (#50274) | layout(anchor) |
| `5323cb1d5e` | layout: Map `align` on table sections, rows and cells to `text-align`. (#50349) | layout(anchor) |
| `50a36e4eef` | layout: Compute tentative block size of flex item based on its IFC contents (#50030) | layout(anchor) |
| `88cd1eb088` | layout: Implement support for rendering the top layer (#50040) | layout(anchor) |

## 2026-12-08 scan update — definitive test-application results

Full test-application scan of all 203 clean candidates (cherry-pick onto feather-engine tip):

- **41 apply cleanly with real diffs** — the genuine remaining port surface
- **104 apply empty** — content already present in feather-engine (prior unmarked ports or divergent reimplementations)
- **58 conflict** — need manual review; includes significant features (CookieStore ServiceWorker, CacheStorage.keys, FontFaceSet.check, CSSPositionTryRule, backpressure, wgpu v31, IME API expansion, indexeddb key handling)

Batching order: correctness/crash fixes first, then features, deps/infra lazily. Conflicts queued for manual reimplementation review, not blind cherry-picking.
