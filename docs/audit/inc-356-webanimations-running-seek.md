# inc-356: Web Animations running seek

Status: implementation prepared; compile and end-to-end validation are pending.

## Concrete defect

After the paused-seek fix in inc-354, seeking a running script animation still
did not affect rendering. Exact probe:

```js
const player = textarea.animate(
  [{ caretColor: "auto" }, { caretColor: "lime" }],
  { duration: 1000, fill: "forwards" },
);
player.currentTime = 500;
```

Approximately 30ms later the script-side `currentTime` advanced normally past
530ms and `playState` was `running`, but computed `caretColor` remained the
pre-seek currentcolor instead of crossing the discrete 50% endpoint.

## Mechanism

`Animation.currentTime` updated only script-side timing state. For a running
animation, the compiled stylo entry kept its original `started_at`; when the
entry had not compiled yet, the pending script input likewise kept its original
start time. Rendering therefore continued on the old timeline even though the
Web Animations API object reported the correct new current time.

## Fix

Propagate non-paused seeks into whichever representation exists:

- update `started_at` on pending script animation inputs;
- update `started_at` on already-compiled stylo entries;
- mark the containing animation set dirty so the next sample uses the new timeline.

This is the running-animation counterpart to inc-354's paused-seek fix.
