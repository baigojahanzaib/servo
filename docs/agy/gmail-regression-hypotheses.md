### Ranked Root-Cause Hypotheses (Correct Once → Permanently Broken Layout)

Ranked by explanatory fit to **Feather’s custom stack** (crash-durable HTTP disk cache, cross-restart warm-tier seen-set, SpiderMonkey XDR module bytecode cache, pre-fix broken WA-API) and the **differential observation** (Gmail marketing + Google sign-in are warm-cache deterministic).

---

#### Rank 1: Warm-Tier Seen-Set Activates Buggy XDR Bytecode Path on Run #2+ (Non-Crashing Layout/Hydration Failure)
- **Run #1 → Run #2+ Mechanism:**
  - **Run #1 (cold seen-set):** Gmail’s massive Closure/Boq bundles (`_/scs/mail-static/_/js/k=gmail.main.../m=...`) and ES modules are absent from the persisted warm-tier seen-set. Feather compiles from raw JS source → layout hydration, dynamic `<style>` injection, and flex sizing run cleanly → **correct flex layout**. Run #1 records URLs in the seen-set and writes SpiderMonkey XDR entries to disk.
  - **Run #2+ (warm seen-set hit):** Feather enters the **XDR decode path for the first time**. A non-crashing XDR defect (see Deep Dive below: combo-URL key truncation/collision, compressed-body lazy-delazification offset mismatch, lost `import.meta.url`, or mutable-shell revision skew) causes a layout-critical Closure module or deferred `ResizeObserver`/CSS-class-toggling callback to either execute the wrong chunk or throw inside Gmail’s `try/catch` (`_DumpException`) / Promise boundary. The app shell stays alive without crashing, but flex containers never receive hydrated classes or computed inline dimensions → reverts to broken/pre-hydration layout forever.
- **Why marketing & sign-in pass:** Small declarative HTML+CSS pages; rarely trigger large multi-chunk Closure module hydration, long `m=` combo URLs, or lazy-delazified layout controllers.
- **Profile Evidence to Confirm / Eliminate:**
  - **Confirm:** Deleting *only* the XDR bytecode directory/table (or resetting the warm-tier seen-set while keeping cookies, `localStorage`, IDB, SW, and HTTP body cache intact) restores the correct layout for **exactly one run**, then breaks again on the next restart.
  - **Inspect:** Compare XDR cache keys vs. full `mail-static` URLs (look for truncation, dropped `m=`/`rs=`/`am=` segments, or duplicate keys), check whether XDR `ScriptSource` offsets point at compressed (`br`/`gzip`) vs. decoded disk bodies, and check console/stderr for swallowed `SyntaxError` / `TypeError` / `_DumpException` / failed dynamic `import()` only on Run #2+.
  - **Eliminate:** Disabling XDR decode (force source compile) still reproduces the broken layout on Run #2+ with the same profile.

---

#### Rank 2: Gmail Service Worker Registration on Run #1 → SW-Controlled Broken Fetch/Shell Path on Run #2+
- **Run #1 → Run #2+ Mechanism:**
  - **Run #1 (uncontrolled):** No Service Worker controls `/mail/u/0/` yet. Initial HTML, `gstatic.com` CSS, and boot JS load via normal HTTP → **correct flex layout**. During Run #1, Gmail registers its offline/app-shell SW (`/mail/u/0/sw.js`) and populates `CacheStorage`. By spec, the new SW does not control the already-loaded Run #1 document.
  - **Run #2+ (SW-controlled):** Every navigation and subresource fetch now routes through the SW `FetchEvent`. Three Servo-class SW failure modes silently break layout without crashing:
    1. **Opaque / cross-origin CSS drop:** SW intercepts `ssl.gstatic.com` / `www.gstatic.com` stylesheets; `Cache.put`/`Cache.match` mishandles opaque (`no-cors`) responses or drops `Content-Type: text/css` (strict CSS parser silently discards stylesheet).
    2. **Quirks-Mode regression:** SW-synthesized/streamed app-shell HTML drops or prepends bytes before `<!DOCTYPE html>`, silently switching Servo into **Quirks Mode** (breaks flex/percentage-height resolution, mimicking an old broken layout).
    3. **SW + HTTP/XDR cache key desync:** SW-served synthetic `Response` objects collide on a synthetic/empty HTTP cache key or serve stale cached CSS against a fresh HTML shell.
- **Why marketing & sign-in pass:** Neither registers Gmail’s inbox Service Worker.
- **Profile Evidence to Confirm / Eliminate:**
  - **Confirm:** Presence of an active SW registration for `https://mail.google.com/mail/u/0/` and populated `CacheStorage` entries in the profile; unregistering the SW + wiping `CacheStorage` alone restores the flex layout for one run.
  - **Inspect:** Check `document.compatMode` (`BackCompat` vs `CSS1Compat`) on Run #2+, check `document.styleSheets.length` / failed CSS loads, and inspect stored `CacheStorage` response headers (`content-type`, `content-encoding`, status `0` opaque entries).
  - **Eliminate:** No SW registered in the profile (or Feather doesn’t activate Gmail’s SW), or unregistering SW + deleting `CacheStorage` does not restore layout.

---

#### Rank 3: Persisted Layout Geometry / Degradation Flag in `localStorage` or Cookies (Amplified by Pre-Fix Broken WA-API)
- **Run #1 → Run #2+ Mechanism:**
  - **Run #1 (clean storage):** No persisted UI state exists. Gmail boots with pure CSS flex defaults → **Feather’s flex fix is visibly working**.
  - **State written during Run #1 (two concrete Gmail paths):**
    1. **Corrupted Pane/Nav Geometry Persistence:** Gmail persists sidebar width/collapse state, reading-pane split dimensions, right-rail add-on state, and density prefs in `localStorage`/IDB. Because WA-API (`element.animate`) **never played/finished** in the user’s build, an animated pane transition stayed stuck at its start frame (`0px` / collapsed / pre-layout state) or never resolved `animation.finished` to commit final bounds — writing bogus pixel dimensions/collapsed flags to `localStorage`. On **Run #2+**, Gmail hydrates those persisted inline `style="width:...px"` / `flex-basis` / legacy classes *immediately*, overriding CSS flex defaults permanently.
    2. **Boot/Animation Watchdog Degradation:** Gmail tracks boot stage completion (`GM_START_TIME`, splash `#loading` teardown, crash/hang counters) and client capability flags in `localStorage` / cookies (`GMAIL_IMP`, `GMAIL_STAT`, experiment/fallback keys). An unresolved `element.animate().finished` promise or abrupt close before the post-boot "healthy" checkpoint leaves a dirty-boot/degraded marker; **Run #2+** enters a degraded/legacy layout fallback path.
- **Why marketing & sign-in pass:** No inbox pane-geometry persistence, no Gmail boot watchdog, no WA-API-gated workspace state.
- **Profile Evidence to Confirm / Eliminate:**
  - **Confirm:** Wiping *only* `localStorage` (and/or `mail.google.com` non-auth cookies, keeping HTTP/XDR/SW intact) immediately restores the layout — and on the post-WA-API-fix build, it *stays* fixed across subsequent restarts.
  - **Inspect:** Diff `localStorage` keys for `https://mail.google.com` after Run #1 vs. empty — look for serialized pane widths (`0`, `NaN`, negative, or fixed px), density/split-view keys, or boot-failure/watchdog counters; inspect cookies for `mail.google.com` (`GMAIL_*`, `COMPASS`, `OTZ`).
  - **Eliminate:** Wiping `localStorage` + `IndexedDB` + non-auth cookies leaves Run #2+ broken (proves the poison is in HTTP/XDR/SW cache, not origin storage).

---

#### Rank 4: HTTP Disk Cache Key Truncation / Large-Bundle Truncation / `Vary` Defect Unique to Inbox Assets
- **Run #1 → Run #2+ Mechanism:**
  - **Run #1:** Assets stream live from network (correct layout) while being written asynchronously / promoted to the crash-durable disk cache.
  - **Run #2+ (disk read path):** Two Inbox-specific patterns bypass the marketing/sign-in sanity check:
    1. **CSS Silent Truncation:** Gmail’s combined `mail-static` CSS bundles are huge (`br`-compressed, chunked). If crash-durable persistence truncates bodies above a block/WAL/spill threshold on flush, CSS error recovery **silently applies rules before the cut and drops later flex-override rules** — zero errors, looks exactly like reverting to an older layout.
    2. **Long-URL Key Truncation / `Vary` Collision:** Gmail’s `mail-static` CSS/JS URLs routinely exceed 255–1000+ chars with identical prefixes (`.../k=gmail.main.<hash>.O/am=...`) and differentiating `m=`/`rs=` at the tail. If disk-cache keys truncate or ignore `Vary: Accept-Encoding, Cookie`, Bundle B overwrites Bundle A on disk during Run #1; Run #2 serves Bundle B for Bundle A.
    3. **Stale Dynamic HTML Shell Cached:** Ignoring `Cache-Control: no-cache, no-store, max-age=0, must-revalidate` or `private` on `/mail/u/0/` serves a stale shell referencing mismatched/expired subresource tokens.
- **Why marketing & sign-in pass:** Short URLs (<255 bytes), small CSS/JS files (below chunk/spill thresholds), unauthenticated static HTML.
- **Profile Evidence to Confirm / Eliminate:**
  - **Confirm:** Deleting *only* the HTTP disk cache body/index directory (leaving origin storage, SW, and XDR metadata) restores layout for Run #1.
  - **Inspect:** Compare `Content-Length` / decompressed byte size of cached `mail-static` CSS/JS entries on disk against a fresh `curl`/network fetch (check for truncation or raw `br` bytes served without decompression); check index for key-length caps, duplicate hashes, or cached `/mail/u/0/` HTML with `no-store`.
  - **Eliminate:** Cached `mail-static` CSS/JS disk payloads match byte-for-byte with fresh network responses (and headers including `Content-Encoding`/`Content-Type` match).

---

#### Rank 5: BigTop (`bt`) IndexedDB Offline-First Hydration Corruption
- **Run #1 → Run #2+ Mechanism:**
  - **Run #1 (empty IDB):** Gmail’s BigTop client boots in fresh online-bootstrap mode, pulling clean server view models and layout flags → **correct layout**. During Run #1, BigTop creates its IDB databases and writes initial sync/config/UI snapshots.
  - **Run #2+ (IDB-first boot):** BigTop hydrates from IDB before network sync. A Servo IDB bug (structured-clone losing typed/boolean fields, partial commit on abrupt close, or corrupt index cursor) causes BigTop to read malformed UI/experiment config or catch an IDB error and fall back to a degraded/legacy rendering path permanently.
- **Why marketing & sign-in pass:** Neither uses BigTop or IndexedDB-first UI hydration.
- **Profile Evidence to Confirm / Eliminate:**
  - **Confirm:** Deleting *only* `IndexedDB` for `mail.google.com` restores layout for one run; console shows IDB `DOMException` or BigTop fallback warnings on Run #2+.
  - **Eliminate:** Deleting `IndexedDB` alone has no effect.

---

### Deep Dive: SpiderMonkey XDR Bytecode Cache × HTTP Disk Cache × Gmail Versioned Bundles (Non-Crashing Failure Modes)

Why a stale or mismatched XDR entry breaks Gmail’s layout **persistently without crashing the engine**:

| Mechanism | Why Run #1 Works | Why Run #2+ Fails Silently (No Crash) | Exact Discriminating Signal |
| :--- | :--- | :--- | :--- |
| **1. Long Combo-URL Key Aliasing** (`mail-static/.../rs=.../m=<modules>`) | Run #1 executes Bundle A and Bundle B from fresh JS source; disk write of XDR_B overwrites XDR_A under a truncated/normalized key. | Run #2 requests Bundle A → decodes **valid XDR_B**. Closure’s `ModuleManager` wraps module eval in `try/catch` (`_DumpException`); Bundle B re-registers harmlessly while Bundle A’s flex/layout controller never registers. | Two distinct `mail-static` URLs map to the same XDR file/key hash; `ModuleManager` logs missing/duplicate module IDs. |
| **2. Mutable Shell / Revalidated Script vs. Stale XDR Sidecar (Closure Class-Name Skew)** | Run #1 fetches HTML + CSS + JS from same build `R1`; Closure-mangled class names (`.aAy`) match across JS & CSS. | Run #2 fetches fresh HTML/CSS (`R2`, class `.bBz`) or HTTP `304`/`200` updates a mutable entry-point/loader script, **without invalidating its XDR sidecar**. Valid `R1` XDR toggles `.aAy` (or `querySelector('.aAy')` returns `null`, skipped by `if (el)`) against `R2` CSS → unstyled/broken flex, zero crash. | HTTP cache entry `ETag`/`Last-Modified`/body hash ≠ XDR sidecar’s recorded body hash; DOM has class names absent from loaded stylesheets. |
| **3. Lazy Delazification Source-Buffer Mismatch** | Run #1 keeps decoded UTF-8/UTF-16 source in RAM; lazy inner functions parse cleanly at exact byte offsets. | Run #2 decodes top-level XDR cleanly (boot succeeds!), then a deferred `ResizeObserver`/layout callback invokes a **lazy inner function**. SpiderMonkey delazifies from the HTTP disk cache body, which is **still `br`/`gzip`-compressed**, BOM-shifted, or truncated → `SyntaxError` trapped inside async callback/Promise; layout fixup never runs. | Forcing eager/full parse before XDR encode (no lazy functions) fixes Run #2+; or XDR decode succeeds at top-level while async callbacks log `SyntaxError` at bogus line/col. |
| **4. Module `Stencil` Metadata / `CompileOptions` Drift** (specific to *module* XDR) | Run #1 parses source with full module context (`import.meta.url`, `requestedModules`, strict/module flags, execution order). | Run #2 decodes XDR with missing/stale `import.meta.url` (breaking relative dynamic `import()` of Gmail layout chunks → 404 caught by loader), dropped side-effect CSS-injection imports, or wrong `CompileOptions` (`isRunOnce`/module bit) causing out-of-order evaluation *before* stylesheets load (locking `0px` measurements into inline styles). | Dynamic `import()` 404s only on Run #2+; `JS::CompileOptions` hash mismatch between encode and decode; disabling module-XDR while keeping classic-XDR fixes it. |
| **5. Warm-Tier Seen-Set Gating (`N=1` Promotion)** | Run #1 is *unseen* → skips XDR read path completely (compiles from source), writes URL to seen-set + writes XDR. | Run #2+ is *seen* → activates any of defects #1–#4 deterministically forever. Explains "correct **once**, then broken **forever**" with zero external server change needed. | Clearing *only* the seen-set flips Run #N back to working for exactly one run. |

---

### Fastest Surgical Isolation Sequence (On a Reproducing Profile)

Copy the broken profile directory and run **one-layer-at-a-time deletions** (relaunch Feather after each, keeping all other layers intact):

1. **Delete XDR bytecode cache + warm-tier seen-set only** → If layout fixes for 1 run then re-breaks: **Rank 1 confirmed** (inspect XDR key lengths, body-hash binding, and lazy-source decompression).
2. **Delete `ServiceWorker` + `CacheStorage` only** → If layout fixes for 1 run then re-breaks: **Rank 2 confirmed** (check `document.compatMode`, opaque `gstatic.com` CSS responses).
3. **Delete `localStorage` + non-auth `mail.google.com` cookies only** → If layout fixes (and stays fixed on post-WA-API-fix build): **Rank 3 confirmed** (diff saved pane-width/watchdog keys).
4. **Delete HTTP disk cache bodies/index only** → If layout fixes for 1 run then re-breaks: **Rank 4 confirmed** (diff disk-cached `mail-static` CSS/JS bytes & headers against live network).
5. **Delete `IndexedDB` only** → If layout fixes for 1 run then re-breaks: **Rank 5 confirmed** (inspect BigTop IDB errors on boot).
DONE
