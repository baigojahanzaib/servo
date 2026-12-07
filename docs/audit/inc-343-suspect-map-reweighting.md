# inc-343 — suspect-map re-weighting: GC-root-tracer evidence retracted; framebuffer-lifetime validation

## Correction (external analysis, relayed by coordinator 2026-12-07)

The crash capture originally attributed to SpiderMonkey's GC root tracer
(engine#759, "github.com racy crash root-caused to mozjs GC root-tracing")
has been re-identified as feather's OWN crash-handler stack scan:
the instruction pattern, the 512-word scan limit and the address-range
check all match shell#825's capture machinery, not mozjs. That capture is
therefore NOT reliable evidence that the heap overwrite originates in or
near SpiderMonkey's GC.

## Re-weighted suspect map

- DEMOTED: "mozjs GC root tracing writes adjacent native memory" — the
  supporting capture was an artifact of our own instrumentation. The GC
  proximity inference from it is void.
- STANDING: the inc-332+ captures remain the reliable evidence base:
  - verifier stop 0xF corrupted-suffix on exactly-0x118-byte (280) native
    allocations, corruption address exactly one-past-end (linear overflow);
  - victim object byte-identical across 4/4 captures (9 nonzero bytes,
    sentinel qwords at 0x58/0x68), freshly-initialized state;
  - requires github-class content (wikipedia/simple-DOM negative);
  - JIT exonerated (3/3 stops with NO_JIT), media-GL exonerated,
    injection/timer/transparency/bytecode/composite exonerated;
  - servoshell immune (0/9); feather-specific.
  - NT-heap victim → allocation side is C/C++ (mozjs/gstreamer territory)
    — this inference is from the heap type, independent of the retracted
    capture, and stands.
- UNDER VALIDATION: servo#1076 framebuffer-lifetime fencing. Code-confirmed
  ownership gaps (deferred blits capturing numeric GL framebuffer names
  across resize/replace/present; make_current failure fall-through issuing
  GL ops against non-current context; drop-order releasing parent context
  before framebuffer destruction). The author's own acceptance doc is
  honest: correct GL implementations should reject invalid names rather
  than corrupt CPU heap — so this is a candidate only via the Windows
  ANGLE/D3D shared-surface path, and the empirical corruption-incidence
  battery (before/after in a hot era) is the decisive test.

## Validation state of #1076 (this session)

- Diff reviewed: generation-ticket epoch design is sound for feather's
  consumption pattern — feather re-acquires render_to_parent_callback()
  every frame and the blit executes inside gui.paint() before present(),
  so tickets never falsely reject in the standard frame sequence.
- Branch is stacked on unmerged #1069/#1070/#1075 — validation cherry-picks
  the 4 actual commits (cc7200f, 5d61eda, 34592d4, 3472c68) onto current
  feather-engine as branch val-1076.
- Compile + unit tests + feather smoke + hot-era incidence battery: in
  progress at time of writing.
