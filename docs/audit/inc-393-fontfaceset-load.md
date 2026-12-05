# inc-393: FontFaceSet.load() must initiate matching FontFace loads

## Baseline

After servo#893, the real WPT page `css/css-values/lh-unit-003.html` improved to one pass and one failure. The pre-font `lh` assertion passed, but the post-font assertion failed because the normal line height stayed at the fallback value (`233` for the ten-line test element).

A controlled probe using an explicit `FontFace` plus `document.fonts.load()` showed the same defect:

```text
before=233,233,m1256,after=233,233,m1256,ffstatus=unloaded,loadcheck=true
```

Calling `FontFace.load()` directly in a comparable probe did load the font and did update layout (`233` to `258`), so font metrics and layout invalidation were not the primary defect.

## Mechanism

`FontFaceSet.load()` had an explicit TODO: it did not call `load()` on matching font faces. Instead, it waited for `document.fonts.ready`, which could already be resolved even though the requested font had never started loading.

A second part of the defect was in font matching: `FontFaceSet::query_fonts` ignored every non-CSS-connected `FontFace`. Explicit constructor-created fonts added with `document.fonts.add()` therefore matched nothing. That also explains the misleading baseline `document.fonts.check() == true`: the match list was empty and the implementation treated the family as an always-available system font.

## Implementation

`FontFaceSet.load()` now:

1. finds matching font faces;
2. calls each face's `load()` method;
3. waits for all `[[FontStatusPromise]]` promises with the existing `wait_for_all_promise` helper;
4. resolves with the matching font faces in order, or propagates the first rejection.

Font matching now parses the stored descriptors of non-CSS-connected `FontFace` objects instead of skipping them, while retaining the existing fast path for CSS-connected rules.

## Validation

Exact release validation passes:

```text
controlled: done=yes,before=233,233,m1256,after=258,258,m1256,ffstatus=loaded,precheck=false,loadcheck=true
invalid: done=yes,bad=NetworkError,badstatus=error,empty=resolved0,badcheck=false
```

The controlled probe proves the intended positive path: the explicit font starts unloaded, `check()` is false before loading, `document.fonts.load()` initiates the load, and both normal line height and `lh` update together. The invalid probe proves rejection propagation and empty-match resolution.

The real WPT page `css/css-values/lh-unit-003.html` now reports `Harness status: OK`, `Found 2 tests`, and `2 Pass`. Its failure expectation file is therefore removed in this change.

## Remaining scope

This does not implement the full font matching algorithm. Weight, style, width, feature settings, variation settings, and fallback/system-font behavior remain approximate. It also does not redesign descriptor caching; non-CSS descriptors are parsed during queries, matching the existing TODO rather than solving that performance issue.
