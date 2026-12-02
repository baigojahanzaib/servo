# Audit increment 127 — microsoft.com crash defect (Unstyled layout node)

**Date**: 2026-12-03 (windows session). **Status**: confirmed reproducible crash on a top-10 property.

## Repro

microsoft.com consistently panics on load (2/2 attempts, release binary):
```
panic at components/script/layout_dom/servo_layout_element.rs:357:14: Unstyled layout node?
```
The crash is contained — the shell survives and renders the crash page with backtrace. But the site is unusable.

## Mechanism

The panic fires in `element_data()`/`element_data_mut()` — layout is traversing an element whose `style_data()` is `None`: a node that entered the layout tree without passing through style resolution. Known servo classes for this:

1. Script-inserted content landing between restyle and layout traversal.
2. `<template>` contents or `display: contents` edge cases where styledness assumptions break.
3. Eager pseudo-element chains (`DetailsContent` etc.) — the same file asserts around pseudo nesting nearby.

This is a style/layout ordering invariant violation — engine-internal, reproducible, and on a top-10 property. Not yet reduced to a minimal test case; microsoft.com's DOM is large and script-heavy.

## Discrimination round 1 (cheap probes)

Initial HTML scan (curl, full homepage): **zero** `<template>` elements, zero custom elements, zero `display:contents`, zero shadow DOM markers. The static-feature classes (2/3 in the mechanism list) are eliminated — the unstyled node almost certainly arrives via **script-created dynamic insertion landing between restyle and layout traversal** (class 1). Blast-radius scoping: apple.com, bing.com, linkedin.com all render — not a universal defect; specific to microsoft.com's mutation timing patterns.

## Dig plan (next session-scale item)

1. Reduce: binary-search the page's DOM/script features (template usage, custom elements, mutation timing).
2. Determine whether the unstyled node is parser-created or script-created (discriminator: reproduce with scripting disabled if harness supports).
3. Inspect whether the node sits inside template contents or a display:contents subtree.

## Significance

First reproducible crash-class defect found on a major property in this window's verification sweep — distinct from the black-paint family entirely. The crash being contained (shell survives) is correct behavior per the crash-isolation arc; the panic itself is the defect.
