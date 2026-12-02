# Increment 176 — the "freeze" was never real: title-forwarding starvation root-caused and fixed

## Resolution

inc-142/171/173 documented an intermittent event-loop freeze on the Xvfb harness (timer chains stopping ~2s post-load). A network-oracle probe — page fires `fetch` per timer tick, server counts hits, fully independent of rendering and title channels — proves:

- **The loop completes**: 30/30 ticks reached the server while the window title sat frozen at t22-24
- **Servo delivers every title notification**: instrumented delegate received all 32 mutation notifications
- **The starvation is feather-side application**: the window title is applied inside the egui repaint pass (`app.rs` `send_viewport_cmd(ViewportCommand::Title)`); static pages produce no repaints, so the title starved at whatever the last repaint showed

Fixed in feather#739: `notify_page_title_changed` now sends `UiRefresh` (same pattern as the status-text path), forcing the pass that applies the title. Post-fix the probe tracks to t29/30.

## Real-usage impact (was not harness-only)

Passive title-updaters — notification-count titles `(3) …`, countdown timers — froze in real usage until unrelated activity forced a repaint. This was a genuine user-visible feather defect, found by chasing a harness anomaly. The harness noise and the real defect were the same mechanism.

## Corrections to the record

- inc-171's "throttle artifact freezes all event-loop tasks" — refuted. There is no throttle; observer notifications and timers all run.
- inc-173's intermittent-freeze discussion — superseded; the mechanism is now known and fixed.
- The longstanding harness lesson "servo throttles pipelines ~2s after load when unfocused; xdotool raise+focus releases it" — refuted in mechanism. Focus/raise appeared to help because winit focus events trigger repaints, flushing title updates. (Focus management is still required for input injection.)
- Pre-fix frozen-probe readings across the audit arc are suspect; positive readings remain valid (a completed probe can't be a starvation artifact). Negative verdicts that mattered were already re-verified by instrumentation or network-oracle-class evidence (LCP, requestPermission deadlock, SW lifecycle).

## Methodology lesson (the meta-one for the whole arc)

**The probe channel is part of the system under test.** Three of the audit arc's negative hypotheses (SW wedge, timer freeze, paint-never-fires) were artifacts of the title-probe channel itself, and each was only resolved when verification moved to a channel independent of it: instrumentation eprintlns, server-side network oracles. For any future negative result: before accepting it, ask what channel the evidence rode in on, and re-verify through an independent one. Network oracles are the cheapest independent channel for event-loop liveness.
