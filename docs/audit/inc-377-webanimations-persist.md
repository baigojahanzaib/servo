# inc-377: Web Animations persist/replaceState

`Animation.replaceState` is exposed and `persist()` now marks it `persisted`.
Servo does not automatically replace script animations, so recording the state
is currently the complete observable behavior.

Exact Linux release validation:

```text
{"initialState":"active","persistedState":"persisted"}
```
