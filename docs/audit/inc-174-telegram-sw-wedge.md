# Audit Increment 174 — telegram web blank: service-worker boot wedge

## Defect

web.telegram.org/k/ renders a completely blank white page. The window title
updates ("Telegram Web"), the document loads 176 resources and reaches
`readyState: complete`, but `document.body` has height 0 and contains only the
static HTML shell — the application never mounts.

## Evidence chain (all verified on the tip binary via devtools probes)

1. The main bundle (`index-*.js`, type=module) loads and — when re-imported
   manually — evaluates **without any error**. Execution is not the problem.
2. `navigator.serviceWorker.getRegistration()` on the telegram page **never
   resolves** — the promise stays pending forever (15s+ observation).
3. Control measurements:
   - example.com (no service worker): `getRegistration()` resolves `undefined`
     correctly and quickly. `serviceWorker.ready` pending is spec-correct there.
   - localhost minimal registration test (trivial sw.js):
     `register()` **resolves** and `getRegistration()` resolves — the servo
     service-worker machinery is functional for simple cases.
4. Conclusion: the wedge is in the real-world registration path. Telegram's
   service worker registration job appears to wedge the SW manager, and every
   subsequent SW query (including `getRegistration()`) queues behind it
   forever. Telegram's boot sequence awaits SW state, so the app never mounts.
   No error surfaces anywhere — the failure mode is a silent infinite pend.

## Blast radius

- x.com and app.slack.com render their shells (72/84 content samples) — most
  SPAs treat SW as progressive enhancement and boot without it.
- Telegram Web is particularly SW-boot-dependent, so it shows the defect most
  starkly. Other hard-SW-dependent PWAs will hit the same class.

## Eliminated hypotheses (negative results, do not re-tread)

- NOT blob-url workers generally: blob workers succeed on both
  http (localhost) and https (example.com) simple pages.
- NOT https-specific: example.com https passes all worker/idb probes.
- NOT CSP: web.telegram.org/k/ serves no Content-Security-Policy header.
- NOT missing APIs: BroadcastChannel, SharedWorker, serviceWorker,
  crypto.subtle, WebAssembly all present and basic-functional on the page.
- NOT a JS execution failure: the bundle evaluates cleanly when imported.
- github.com blob-worker failure is a SEPARATE observation (error event, not
  the telegram hang) — github.com ships a restrictive worker-src CSP, so
  blocking blob workers there may be spec-correct enforcement, not a defect.

## Dig plan for a future session

1. Capture whether telegram's sw.js resource actually finishes loading
   (resource timing entries), and whether the SW global scope ever executes.
2. Instrument or probe the servo SW job queue: does the register job complete,
   error, or hang? The job-completion callback path in
   `serviceworkercontainer.rs` (JobResultValue handling) is the pin point.
3. Repro ladder: localhost test with increasingly complex sw.js (large file,
   importScripts, cache API usage, fetch handlers) until the wedge reproduces.
4. Check whether the SW manager is single-threaded per-process — a wedge in
   one registration blocking ALL SW queries browser-wide would be the
   architectural fact determining fix shape.

## Significance

Service workers are load-bearing infrastructure for a growing class of major
web apps. This defect class (silent promise-never-resolves wedge) is worse
than an error because apps wait forever instead of falling back. Medium-high
priority, session-scale dig.
