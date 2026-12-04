# inc-339: UI spin phase attribution

## Question

Real-hardware YouTube sessions produced repeated UI-event-pump stalls. inc-310 time-sliced embedder/network/constellation message handling, but paint-message draining at the start of `Servo::spin_event_loop` remains unbounded. Before changing paint scheduling, measure which phase actually consumes UI time.

## Instrumentation

`SERVO_UIPROF=1` now aggregates every UI spin into five-second windows and prints average/maximum phase costs:

```text
[uiprof] spins=… paint_msgs=… paint_recv_avg/max=… paint_handle_avg/max=… embedder_avg/max=… updates_avg/max=…
```

This is attribution only: it does not reorder, defer, drop, or coalesce any additional messages.

## Validation

Exact release-build validation with an onboarded profile:

YouTube watch-page load, `/home/ubuntu/wltest/inc339-youtube.log`:

- first 5s navigation burst: 251 spins, 296 paint messages;
- paint receive average 0us/max 9us;
- paint handling average 8us/max 129us;
- embedder handling average 9us/max 186us;
- paint updates average 0us/max 16us;
- later windows had only a handful of spins because the local run did not reach playback, but all maxima remained at or below 16us.

Direct 1080p playback control, `/home/ubuntu/wltest/inc339-direct.log`:

- steady windows spun about 570-604 times per 5s with about 450 paint messages;
- paint receive average 0-1us, with one 707us outlier and all other maxima at or below 17us;
- paint handling average 4us/max 45-82us;
- embedder handling average 2us/max 5-144us;
- paint updates average 0us/max at most 10us;
- zero panics.

## Verdict

The unbounded paint-message drain is not a measurable local UI-stall mechanism at current tip. Even during active playback, paint receive/handle, embedder handling, and paint updates are tens of microseconds in aggregate per spin, with sub-millisecond outliers. This refutes the need for speculative paint-message time-slicing on the measured Linux path.

Real-hardware `spin_event_loop` stalls therefore need hardware `ui_stall` phase evidence before further scheduling changes. If stalls persist there, the next suspects are outside these Servo message-drain phases: shell GUI frame production, rendering/swap/present, input processing, or content-process stalls that merely surface as pump starvation.
