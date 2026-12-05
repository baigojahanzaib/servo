# inc-388: WebVTT vertical percentage cues

## Result: blocked by missing vertical writing-mode layout

Vertical-writing WebVTT cues are excluded from cue positioning and fall back to the default horizontal bottom-centered caption layout. Exact baseline for `vertical:rl line:20% position:10%,line-left size:40% align:start`:

```text
video box=12,138,640,360
cue box=249,399,165,42
```

A scoped implementation was prototyped: apply `writing-mode:vertical-rl/lr`, use position/size on the vertical inline axis, percentage line on the horizontal axis, and line alignment as horizontal translation. Exact validation did **not** establish correct rendering: the cue text appeared at `box=263,170,42,165` rather than the expected narrow vertical cue near `x=140,y=174`.

The blocker is more general than WebVTT. A direct absolutely positioned probe with `writing-mode:vertical-rl;font:20px sans-serif;line-height:1.15` still laid out as horizontal text:

```text
width=92.3833333333333px height=23px
```

Correct vertical layout would be narrow and tall. Because Servo's vertical writing-mode layout/intrinsic sizing is missing or ineffective, the WebVTT patch would only move incorrect geometry around. The prototype was reverted as an honest negative.

## Open mechanism

Implement vertical writing-mode inline layout and correct intrinsic sizing first, then revisit vertical WebVTT cue positioning. Integer snap-to-lines vertical positioning, regions, overlap avoidance, and bidi-dependent position alignment also remain open.
