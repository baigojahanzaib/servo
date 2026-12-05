# inc-382: Web Animations finish events

Exact baseline Linux validation showed `Animation.finish()` latched the finished
state and end time but never resolved `animation.finished` or fired `finish`:

```text
state=finished events= current=1000
```

The implementation queues explicit finishes through the same pending-finish
flush used when compiled animations finish naturally. The flush resolves the
finished promise and dispatches the `finish` event, while animation presence
stays armed until delivery.

Post-fix exact Linux release validation:

```text
state=finished events=event,promise current=1000
```

No panic or critical was emitted.
