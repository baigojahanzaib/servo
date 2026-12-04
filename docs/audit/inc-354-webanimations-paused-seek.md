# inc-354: Web Animations paused seek snapshot

Status: fix implemented; exact compile validation passed and release end-to-end
validation is pending.

## Concrete defect

The css-ui `caret-color-019` failure exposed a general Web Animations defect
rather than a caret-color interpolation defect. With this probe:

```js
const player = textarea.animate(
  [{ caretColor: "auto" }, { caretColor: "lime" }],
  { duration: 10, fill: "forwards" },
);
player.pause();
player.currentTime = 5;
```

Servo exposed `getComputedStyle(textarea).caretColor` as the pre-seek
currentcolor (`rgb(255, 0, 255)`), even though the keyframes were parsed and
the seek should select the discrete endpoint at exactly 50% progress.

## Mechanism

Pausing a script animation freezes the compiled stylo animation entry as a
`Paused(progress)` snapshot. `Animation.currentTime` updated only script-side
timing state, so a paused seek left the compiled snapshot at the old progress.
The property interpolation and discrete fallback were already correct; the
stale snapshot prevented them from being sampled at the new seek position.

## Fix

When setting `currentTime` on a paused animation:

- preserve paused/hold state rather than clearing the hold time;
- update the compiled stylo entry's paused progress from the seek position;
- update animation-manager registration so the dirty compiled entry is sampled.

This is intentionally mechanism-level Web Animations behavior, not a
caret-color-specific workaround.
