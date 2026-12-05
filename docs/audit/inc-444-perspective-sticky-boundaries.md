# inc-444: sticky containing-block boundaries in perspective contexts

## Question

Shared-perspective sticky support places the sticky compensation node below the
perspective reference frame. That placement must not change the containing-block
limits that stop a sticky element once its position box reaches the end of its
containing block. It also must not pull sticky compensation outside an
intermediate transformed container: sticky displacement is layout-space
compensation and must be transformed together with the containing content.

## Chromium reference behavior

In a 100×200 programmatic scroller with a 300px-high `perspective: 300px` host,
a 100px filler, and a 100px-high sticky child with `top: 50px`, Chromium
produces:

- scroll 300: sticky offset 0 — the element has reached the containing-block end;
- scroll 350: offset -50 — it recedes with that end;
- scroll 400: offset -100 — recession continues.

With a `transform: translateY(100px)` container between the perspective host and
the sticky element, Chromium reports offset 150 at scroll 200. This proves that
sticky compensation remains inside the intermediate transformed container rather
than being applied directly below the outer perspective node.

## Servo validation

Servo integration tests replicate all of the above offsets using
`getBoundingClientRect()` geometry. The transformed-container case is especially
important because it distinguishes the correct spatial ordering

```text
perspective → intermediate transform → sticky compensation → element
```

from the incorrect flattening

```text
perspective → sticky compensation → element
```

which would produce offset 50 rather than 150.

## Result

No additional layout code change was required. The merged spatial ordering keeps
containing-block recession and intermediate-transform composition correct in the
tested shared-perspective cases. These tests guard the boundary behavior as a
regression while deeper preserve-3d painting/intersection behavior remains a
separate limitation.
