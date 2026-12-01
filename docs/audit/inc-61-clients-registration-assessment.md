# Inc 61 — `self.clients` / `self.registration` assessment: architectural, deferred

## State
ServiceWorkerGlobalScope.webidl has both attributes commented out upstream. `skipWaiting` exists (implemented in #313). The `oninstall`/`onactivate`/`onfetch` handler attributes are also commented out, but this is cosmetic — `addEventListener` works for all three and is what real PWAs use.

## Why both remaining attributes are architectural
- **`self.registration`** must be object-identical state-wise with the registration the page observes: same active/waiting/installing slots, same updatefound events. In servo the registration record lives in the ServiceWorkerManager thread; the page-side `ServiceWorkerRegistration` DOM object lives in the page's script thread; a worker-side one would live in the worker thread. Three threads, one logical object — requires either shared-state plumbing or a proxy+sync protocol that doesn't exist.
- **`self.clients`** (Client objects, matchAll, postMessage routing, `clients.claim()`) requires the constellation to track which event loops are controlled/uncontrolled clients of each scope — tracking that doesn't exist yet (per inc-41), plus cross-thread client enumeration, plus the postMessage reverse path.

Both are multi-session structural work, not lane-scale. Deferred per the delegation rule.

## Impact honesty
Real-PWA usage: `clients.claim()` is common in production workers (immediate control without reload) — its absence means first-load-after-install isn't controlled, which feather's current activation model partially masks anyway. `self.registration` is rarely load-bearing in install/activate handlers. Worker→client postMessage is used for cache-update notifications ("new version available" prompts) — nice-to-have, not core offline capability. The core offline-first stack (inc-47 through inc-60) is complete without these.

## If resumed
Entry point: client tracking in the constellation — the constellation already knows every event loop's URL and (post-#316) consultation happens per-fetch, so controlled-client detection partially exists in the net layer; the missing piece is exposing it to the manager as enumerable state.
