# Audit increment 53 — devtools evaluateJS silent failure on heavy pages (windows lane)

## Symptom-index entry

- symptom: devtools `evaluateJS` never returns a response on heavy production
  pages (cnn.com — reproducible across 5+ attempts with correct tab targeting,
  unique devtools ports, zero zombie instances, 90+ seconds of retry budget),
  while the identical harness reliably evaluates light pages (localhost test
  pages) and mid-weight ones (weather.com returned, though with an empty body).
  Suspect locations: the console actor's eval path contending with a saturated
  script thread (cnn's main thread is continuously busy — eval tasks may starve
  rather than fail), or packet interleaving in the devtools transport when the
  page floods console/network events. Undiagnosed — harness-level investigations
  consumed the lane budget; a servo-side repro with logging in the console actor
  is the next step if this matters for future verification digs.
- negative result: the failure is NOT caused by zombie-instance port collisions
  or singleton-pipe forwarding — reproduced with rigorous hygiene. (Those DO
  cause a separate contamination failure mode — see inc-52 — but eliminating
  them does not fix heavy-site eval.)

## Consequence for verification methodology

Devtools-eval introspection is currently unreliable exactly where it is most
wanted (heavy production sites). Lightweight reproductions of target behavior
should be preferred for mechanism verification; where production-site
introspection is unavoidable, budget for the eval starvation or use
log-stream evidence instead.
