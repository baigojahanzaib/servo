# Increment 229 — scroll-paint re-confirmation: current release paints scrolled content on both real display and Xvfb

## Result

The scroll-paint failure described in inc-186 is **not reproducible at the
current `feather-engine` tip** with a controlled programmatic-scroll probe.
The scrolled-to target paints correctly on both displays tested:

| display | result |
|---|---|
| real desktop `:0` | 625,601 target-green pixels; `SCROLL TARGET` visible after `scrollY=2500` |
| Xvfb `:99` | 625,601 target-green pixels; `SCROLL TARGET` visible after `scrollY=2500` |

The tab title reported `scrolled 2500`, so the scroll itself executed. The
screenshot pixel count was not a false positive from the initial viewport:
the target begins at document y=2500 in a 1280x900 window and is outside the
initial viewport.

This means inc-186 must no longer be treated as an active scroll-blocking
defect. The current evidence does not prove which historical explanation is
correct:

1. inc-186's original Xvfb-artifact conclusion may have been correct for the
   binary/harness state then under test; or
2. an intervening compositor/paint fix repaired the Xvfb-visible failure; or
3. the original reproduction depended on additional page or timing state not
   captured by this simplified probe.

Because the original inc-186 probe page/binary combination is not available
unchanged here, this is a current-state confirmation, not a bisected root-cause
assignment.

## Probe

Page (`/home/ubuntu/wltest/scrolltest.html`):

- body height 5000px, dark background;
- lime target `#00ff00`, 900x700px, absolute at y=2500;
- black `SCROLL TARGET` heading inside/near the target;
- script after 1.5s: `scrollTo(0,2500)` and title `scrolled ${scrollY}`.

Harness (`/home/ubuntu/wltest/check_scroll_paint.py`):

- launched the release binary `/home/ubuntu/repos/feather/shell-new/target/release/feather-ui`
  with `FEATHER_START_URL=http://127.0.0.1:9421/scrolltest.html`;
- waited 7s, captured the full X root window with ImageMagick `import`;
- counted pixels matching the target color (`g>180,r<80,b<80`).

Release binary contained the merged inc-228 animated-image work, but no
scroll-specific patch was made for this probe.

## Consequence for audit state

- inc-186 remains historically useful for its harness warning: display/input
  channels are part of the measurement system.
- Cluely or other below-fold site-specific conclusions that depended on the
  inc-186 defect remain suspect, but they are not automatically revalidated by
  this simplified probe.
- Future scroll regressions need exact binary/page/display matrix evidence;
  an Xvfb-only negative is insufficient, and a current Xvfb positive is no
  longer impossible.
