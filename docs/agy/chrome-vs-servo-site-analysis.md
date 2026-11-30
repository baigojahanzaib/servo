Here is a ranked browser-engine analysis comparing Chrome (Blink/V8/cc) against a Servo-class engine (Stylo/Layout 2020+/SpiderMonkey/WebRender) for each site.

---

### 1. YouTube (`youtube.com`)
*Why the user saw **all three** at once (no scroll + no hover + no icons) while your Linux repro didn't:* this triad strongly points to a **state/environment-gated divergence** (EU consent/sign-in overlay, HiDPI scale factor, or A/B Polymer bundle) rather than a deterministic layout bug.

**Ranked by likelihood:**

1. **Invisible/broken modal backdrop swallowing all input (`pointer-events` / top-layer / WA-API) — *Explains no-scroll + no-hover + non-repro***
   - **Chrome:** Correctly renders and dismisses YouTube's Polymer/Wiz modals (`ytd-consent-bump-v2-lightbox`, sign-in prompts, `tp-yt-iron-overlay-backdrop`), supports HTML `<dialog>`/Popover top-layer stacking, and plays reveal/dismiss animations.
   - **Servo-class failure:** If an EU GDPR consent wall or sign-in modal fires for the user (but not on your IP/cookies/session), YouTube sets `overflow: hidden` on `ytd-app`/`html` (killing scroll) and mounts a full-viewport backdrop. If the modal itself fails to paint (e.g., WA-API `opacity: 0` stuck, missing top-layer `<dialog>`, or stacking-context bug) while its hit-test box remains active, the page renders behind an **invisible full-screen input shield**—no hover, no scroll.

2. **`<yt-icon>` SVG registry / Custom Elements / Shadow DOM hydration failure — *Explains "icons never load"***
   - **Modern YouTube does NOT rely on icon fonts or CSS sprites** for primary UI icons; it uses `<yt-icon>` Custom Elements that clone/stamp inline `<svg>` paths from JS-registered `<iron-iconset-svg>` / `yt-icon-shape` dictionaries into Shadow DOM (or `<svg><use href="#...">`).
   - **Chrome:** Full Custom Elements v1 upgrade ordering, `document.adoptedStyleSheets` / `CSSStyleSheet.replaceSync()`, SVG2 `href` (without `xlink:href`), and `MutationObserver`/`requestIdleCallback` scheduling.
   - **Servo-class failure:** Any early JS exception in YouTube's Polymer/Wiz boot (e.g., missing `TrustedTypes`, `adoptedStyleSheets`, `CSSStyleSheet` constructability, or `ResizeObserver`/`AbortSignal` edge case) aborts iconset registration, leaving empty `<yt-icon>` boxes even if thumbnails/text render. Secondary vector: SVG `<use href="...">` (no `xlink:`) or cross-shadow-boundary `<use>` references failing to resolve.

3. **`IntersectionObserver` + lazy media (`yt-img-shadow`, `loading="lazy"`, WebP/AVIF, `fetchpriority`)**
   - **Chrome:** `IntersectionObserver` accurately computes clipped intersection rects across nested `overflow: hidden`/`clip`, `position: sticky`, and CSS `transform` ancestors; supports `loading="lazy"`, `fetchpriority="high"`, and negotiates `image/avif` / `image/webp` (plus `-webkit-image-set` / `image-set()` for some legacy/promo chrome assets).
   - **Servo-class failure:** YouTube's `yt-img-shadow` and deferred icon chunks trigger off `IntersectionObserver` (with `rootMargin` and fractional rects). If IO fails to fire on containers whose initial height is `0` before `aspect-ratio` resolves, or miscomputes intersections under `position: fixed`/`sticky` mastheads, lazy images and deferred UI icons stay permanently unhydrated. (Missing AVIF/WebP decode only breaks thumbnails if `Accept` header misadvertises support—less likely if your repro rendered thumbnails.)

4. **Compositor hit-testing & scroll-container routing (HiDPI / `position: fixed` / passive wheel listeners)**
   - **Chrome:** Threaded `cc` LayerTree hit-testing handles HiDPI (`devicePixelRatio != 1`), nested `overflow-y: auto` scrollers inside `ytd-app`, `overscroll-behavior`, passive wheel listeners by default on `window`/`document`, and `scroll-behavior: smooth` without blocking main-thread hover.
   - **Servo-class failure:** WebRender spatial-node hit-test mismatches at fractional/HiDPI scaling (e.g., user on Wayland/1.5x–2x vs your 1x Linux repro) or `contain: layout`/`will-change: transform` creating misaligned hit-test regions can silently break both `:hover` and wheel scroll routing.

---

### 2. GitHub (`github.com`)
*Beyond the confirmed WA-API `element.animate()` stub (which also breaks Framer Motion's `await animation.finished` / `onfinish` state machine that cleans up inline `opacity: 0` and mounts subsequent sections):*

**Ranked by likelihood:**

1. **Compositing & paint-ordering of large `position: sticky` / `position: fixed` / `isolation` layers**
   - **Chrome:** CompositeAfterPaint (CAP) strictly preserves CSS stacking-context paint order when promoting large hero canvases, videos, `backdrop-filter: blur()` headers, `mix-blend-mode` glow backdrops, and negative-`z-index` children inside `isolation: isolate`. Critically, Chrome distinguishes `overflow: clip` (does **not** break `position: sticky`) from `overflow: hidden` (breaks sticky).
   - **Servo-class failure:** Treating `overflow: clip` like `overflow: hidden` breaks GitHub's sticky hero narrative sections (collapsing or clipping them offscreen). Mis-ordered WebRender stacking contexts or promoted `canvas`/`video`/transformed layers painting *over* normal-flow foreground text can blank entire sections even once `opacity: 0` is fixed.

2. **Scroll-driven reveals (`IntersectionObserver` + CSS `animation-timeline: view()/scroll()`)**
   - **Chrome:** Supports CSS Scroll-Driven Animations (`view()`, `scroll()`, `animation-range`) and reliable `IntersectionObserver` firing on `opacity: 0` / transformed elements inside sticky wrappers.
   - **Servo-class failure:** Below-the-fold GitHub marketing blocks stay hidden if IO doesn't trigger for transformed/sticky elements, or if a CSS rule using `animation-timeline` falls back to a stuck keyframe (`animation-fill-mode: both` at 0%).

3. **Modern CSS features used by Primer/marketing (`:has()`, `@container`, `color-mix()`, `subgrid`)**
   - **Chrome:** Full support across Primer's responsive layout and dark/light theme tokens.
   - **Servo-class failure:** Dropped `@container` rules or `:has()` selectors can collapse hero grid tracks to `0px`; unsupported `color-mix()` / `oklch()` declarations can cause foreground text to fall back to the same color as the dark hero background (appearing "blank").

4. **`content-visibility: auto` & `contain-intrinsic-size`**
   - **Chrome:** Skips offscreen layout/paint cleanly and un-skips synchronously as the viewport approaches.
   - **Servo-class failure:** Partial `contain: paint`/`content-visibility` support can leave skipped sections zero-height or stuck un-painted on scroll.

---

### 3. Gmail (`mail.google.com`)
*Core diagnostic clue:* **worked on first run (cold state), then reverted to broken layout persistently after close/reopen (warm persisted state).**

**Ranked by likelihood:**

1. **Persisted HTTP Disk Cache bug (`Vary` mismatch, stale shell/CSS pairing, or non-atomic shutdown flush)**
   - **Chrome:** Triple-keyed partitioned HTTP cache (`SimpleCache`) with atomic writes, strict `Vary: Cookie, User-Agent, Accept-Encoding` enforcement, and clean `304` revalidation.
   - **Servo-class failure:** On run #1 (empty cache), Gmail fetches fresh HTML + matching versioned CSS cleanly (your flex fix renders). On reopen, a nascent disk cache that:
     - ignores `Vary` headers (serving a pre-auth/redirect/different-experiment CSS or HTML shell cached under the same URL),
     - drops/corrupts a CSS chunk across unclean browser close, or
     - serves a cached HTML shell pointing to mismatched/evicted hashed CSS bundles
     causes Gmail to fall back to broken/unstyled or legacy layout every run until cache is cleared.

2. **Persisted client state (`localStorage` / IndexedDB / Service Worker Cache API) triggering a different code path on run #2**
   - **Chrome:** Full ACID IndexedDB persistence and spec-compliant Service Worker lifecycle (`CacheStorage`, `navigationPreload`, byte-diff updates).
   - **Servo-class failure:** Gmail writes substantial boot metadata, UI/density/experiment flags, and offline/app-shell state to `localStorage`, IndexedDB, and Service Worker caches during run #1. Two common failure modes on run #2:
     - Gmail's own boot watchdog detects a slow/errored run #1 (e.g., missing `BroadcastChannel`/`SharedWorker` or stalled hydration) and persists a flag forcing a **degraded/fallback layout** on subsequent opens.
     - Partially implemented SW Cache API or corrupted/desynced IndexedDB state across restart serves a stale/partial app shell or throws mid-hydration before Gmail applies its flex layout classes.

3. **Cold-vs-warm load timing exposing incremental-layout / intrinsic-size caching nondeterminism (Flex + Grid + Table + `ResizeObserver`)**
   - **Chrome:** Strict render-blocking CSS before first JS measurement, deterministic forced synchronous layout (`getBoundingClientRect()`/`offsetWidth` always flushes dirty style+layout), and complete upward dirty-bit invalidation across nested flex/grid/`table-layout: fixed` intrinsic-size caches (note: Gmail's virtualized message list mixes flex shells with legacy `<table>`/`display: table` rows and JS pixel sizing via `ResizeObserver`, not CSS `subgrid`).
   - **Servo-class failure:** On run #1 (network latency), CSS, webfonts (`Google Sans`/`Roboto`), and Gmail's layout JS arrive staggered—triggering a full layout pass after CSS settles (looks right). On run #2 (warm cache), CSS/fonts/JS resolve in a tighter/different order:
     - Gmail's JS measures container widths/heights before final flex/font layout settles, or
     - an incremental restyle/relayout fails to invalidate a cached flex/table min-content/max-content size (or misses a `ResizeObserver` callback), locking virtualized list panes into the old broken dimensions.

4. **JS Bytecode Cache validation mismatch — *Lowest likelihood (unless Feather added a custom persistent cache)***
   - **Chrome:** V8's persistent code cache is strictly version- and source-hash-keyed alongside HTTP cache metadata, auto-invalidating on mismatch.
   - **Servo-class:** Stock Servo/SpiderMonkey does **not** persist an HTTP-coupled XDR bytecode cache across restarts by default. Only suspect this if Feather specifically added a persistent JS bytecode cache without full source-hash/encoding validation (which would cause silent parse/eval failures skipping Gmail's layout script on run #2).

---

### Fast Triage Discriminators (if you want to isolate in <2 minutes)
- **YouTube:** Test with EU VPN/incognito (consent overlay) and `devicePixelRatio=2` (hit-test), and check console for first uncaught JS error during `<yt-icon>` boot.
- **Gmail:** Compare reopening with **only HTTP cache cleared** vs **only `localStorage`/IDB/SW storage cleared** vs **network throttled (Slow 3G)**—that cleanly separates #1 (HTTP cache), #2 (persisted app state), and #3 (warm-cache layout race).
