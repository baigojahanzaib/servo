# inc-374: Web Animations ready promise

`Animation.ready` is now exposed as a promise and resolves with the animation
after `play()` or `pause()` reaches the next animation-event flush. Servo's
play/pause operations complete synchronously, so that flush is the first
spec-like asynchronous point where the promise can be resolved with a
JSContext.

Exact Linux release validation:

```text
play:  {"readyType":"object","readyIsPromise":true,"readyResolved":"same-animation"}
pause: {"readyType":"object","readyIsPromise":true,"readyResolved":"same-animation"}
```

Known v1 deviation: the same eager promise object is retained across repeated
play/pause transitions instead of being replaced with a fresh pending promise
for each transition. This matches the adjacent finished-promise lifetime
pattern and keeps the common `await animation.ready` consumer path functional.
