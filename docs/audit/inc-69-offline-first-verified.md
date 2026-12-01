# Inc 69 — offline-first PWA VERIFIED end-to-end (server-dead navigation served from SW cache)

## The strongest possible verification of the SW arc
A navigation succeeded with the server **confirmed dead** — no listener on the port, curl unreachable — and the page rendered entirely from the service worker cache. Nothing but the SW stack could have produced the render.

## Sequence
1. **Boot 1 (server up, fresh profile)**: `appshelltest.html` → full chain in the beacon log: `appshell-loaded → INSTALL-CACHE-POPULATED → sw-active-navigating → NAV-FETCH-EVENT → NAV-MATCH-RESOLVED hit=yes → SHELL-HTML-EXECUTED`
2. **Kill everything**: feather dead, dripserver dead, `curl http://localhost:8912/` unreachable, no listener on 8912 — verified before proceeding.
3. **Boot 2 (server dead, same profile)**: navigate directly to `http://localhost:8912/shell.html` → page renders **APP-SHELL-CACHED-CONTENT** (screenshot evidence: inc69-offline-proof.png). Registration restored from disk, worker respawned into the active slot, navigation intercepted, `caches.match` hit, response served — all with zero network.

## What this closes
Every layer of the offline-first stack now has end-to-end proof in the strictest configuration: persistence across restarts (inc-54/57), install-time population with addAll (inc-52), navigation interception with spec-real mode/destination (inc-45/46), caches.match hit serving (inc-53), and now **cold offline operation** — the defining promise of the PWA model. The one residual the scoreboard cares about: fully-offline cold start of an unvisited navigation (architectural, inc-58) — everything a real PWA does after first visit is verified working.

## Harness notes
- The pkill self-match gotcha strikes twice in one run: `pkill -f dripserver` in the same exec as a curl against localhost:8912 kills the invoking shell (the command text contains the pattern). Kills must run in an exec with no other references.
- swlog beacons obviously cannot fire when the server is dead — offline verification must be visual/screenshot-based.
