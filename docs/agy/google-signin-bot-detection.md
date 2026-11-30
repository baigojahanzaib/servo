### 1. Measured Gaps Ranked by Rejection Likelihood

1. **Missing `navigator.userAgentData` (and `Sec-CH-UA*` headers) — Highest:** Google's edge and BotGuard (`bg`) VM cross-check the UA string against User-Agent Client Hints. Claiming `Chrome/158` without UA-CH (mandatory since Chrome 90) is a deterministic spoofing contradiction.
2. **Missing `window.chrome` — High:** BotGuard probes Chromium-only globals (`window.chrome.runtime`, `csi`, `loadTimes`). Claiming Chrome with `window.chrome === undefined` immediately flags a spoofed or embedded browser.
3. **`navigator.webdriver === undefined` — Medium-High:** Real Chrome defines `navigator.webdriver` as boolean `false` on `Navigator.prototype`. Returning `undefined` leaks a non-Chromium WebIDL implementation.
4. **Empty `navigator.plugins` & `pdfViewerEnabled: false` — Medium:** Desktop Chrome exposes 5 hardcoded PDF viewer entries and `pdfViewerEnabled === true`. Zero plugins and `false` match classic headless/automation heuristics in BotGuard scoring.

### 2. Unmeasured Signals Likely Failing (Ranked by Impact)

1. **JS Engine (SpiderMonkey vs. V8) Tells — Critical:** BotGuard's bytecode VM checks V8 invariants: `Error.captureStackTrace`, stack-trace format, `Math` transcendental precision (e.g., `Math.tan(-1e300)`), `Function.prototype.toString()`, and `performance.memory`. Claiming Chrome on SpiderMonkey is trivially caught.
2. **TLS (JA3/JA4) & HTTP/2 Fingerprinting — Critical:** Google Front End (GFE) fingerprints ClientHello (BoringSSL ciphers, GREASE, ALPS, post-quantum key shares) and H2 `SETTINGS`/frame order. A Servo stack (e.g., `rustls`/Hyper) contradicts a Chrome UA before JS runs.
3. **Blink/DOM & Rendering Fingerprints — High:** Missing Blink CSS/DOM APIs, WebGL/Canvas/AudioContext anomalies, and mismatched `Worker`/`iframe` environments.
4. **Timing, Behavioral & Version Signals — Medium:** BotGuard execution timing profiles, `PointerEvent`/keyboard metadata (`isTrusted`, cadence), and UA version plausibility (`Chrome/158` ahead of stable).
5. **WebAuthn / Passkey Probing — Low-Medium:** Calls to `PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable()` and conditional mediation; abnormal failures add risk weight but rarely reject alone.

### 3. Passing Probability & Decisive Remaining Blockers

**Realistic probability of passing: ~5–15% (near 0% reliably).** Surface shims leave severe "claims Chrome, behaves non-Chrome" contradictions. Decisive blockers, ranked:

1. **Resolve the UA-vs-Engine Lie (Highest leverage):** Spoofing Chrome on SpiderMonkey triggers hard anti-spoofing flags. Spoofing a current **Firefox** UA aligns SpiderMonkey JS fingerprints with the claimed browser and avoids fake-Chrome/embedded-WebView rejections.
2. **Transport & Header Consistency:** Staying on a Chrome UA requires matching `Sec-CH-UA*` HTTP headers plus BoringSSL/Chromium-like TLS and HTTP/2 fingerprints.
3. **Deep Chromium/V8 Parity:** Set `navigator.webdriver` to `false` (not `undefined`), populate `window.chrome` sub-objects, and use a current stable Chrome version—though V8-specific BotGuard probes remain very hard to emulate on SpiderMonkey.
4. **Session & IP Trust:** Warmed cookies and clean IPs lower risk thresholds but cannot overcome deterministic engine-spoofing mismatches.

DONE
DONE
