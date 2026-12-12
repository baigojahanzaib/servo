# inc-520: stylesheet-connect storm deadlock (css-view-transitions crash cluster)

## Summary

`css/css-view-transitions/parsing/pseudo-elements-invalid.html` (675 subtests)
CRASHes the browser in WPT runs: the browser stops responding entirely and the
webdriver harness times out. Root-cause digging established the crash is **not
view-transitions specific, not selector specific, and not deterministic**: it is
a lost-wakeup style deadlock in servo's event plumbing triggered by connecting
many `<style>` elements, independent of anything the test is actually testing.

## Minimal reproduction

```html
<!doctype html><body><script>
for (let i = 0; i < 675; i++) {
  const s = document.createElement('style');
  document.body.append(s);   // empty sheets, zero rules — sufficient
}
</script></body>
```

~100 iterations complete; ~300+ deadlock. Deterministic at 675 on an idle
machine (3/3 reproductions). The same deadlock reproduces with rules inserted
via `insertRule` on detached sheets (what the WPT test does), with valid or
invalid selectors, attached or detached elements — the common necessary
ingredient is the stylesheet-connect lifecycle itself. Control: 675 `<div>`
appends complete fine.

## Evidence chain

- gdb on the deadlocked process: **every thread idle** — script thread parked in
  the outer `recv` of `handle_messages`, constellation parked in `select`,
  style/layout/webrender worker pools cold, zero CPU, flat RSS. No thread is
  executing or blocked inside application work: classic lost wakeup — the event
  that would resume the pipeline never arrives (or was never sent).
- querySelector with every invalid selector the test uses (including
  `:not()`/`:has()` pseudo-element combinations): throws correctly, no hang.
- insertRule with the same selectors: throws correctly, no hang.
- 675 repetitions of one-shot insertRule into a single reused sheet: 10ms total.
- **Not campaign-introduced**: the file CRASHed in the full-wpt runs of
  2026-12-05 and 2026-12-09, passed 675/675 in the 2026-12-11 post-sync
  measurement, CRASHed again 2026-12-12. Intermittent across runs — scheduling-
  dependent race, previously mis-attributed as a deterministic campaign
  regression in the measurement audit.
- Bisect-by-build is impractical: verdicts are noise at this intermittency, and
  each step is a 20-90 minute build.

## Assessment

The trigger is generic: any real-world page that programmatically connects
hundreds of stylesheets (CSS-in-JS runtimes do exactly this) can deadlock the
browser. The defect lives in the stylesheet-registration → style-invalidation →
event-loop plumbing, upstream-inherited (the campaign never touched
htmlstyleelement/stylesheet machinery). Root-causing requires concurrency
archaeology in the script/constellation/paint messaging graph — realistically a
multi-day lane with race-verification uncertainty at the end.

## Disposition

Quarantined: the file is marked expected-CRASH in wpt metadata so harness
accounting is honest, and this document banks the reproduction and evidence.
Revisit if the joint re-costing prioritizes stability archaeology over
conformance mass — the minimal repro is the starting point either way.
