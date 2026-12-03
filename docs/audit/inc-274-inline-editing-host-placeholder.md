# inc-274: inline editing-host placeholder breaks

## Status

Experimental implementation in progress on `devin/inc-274-inline-host-placeholder`.

## Measured defect

Deleting all text in a nested inline editing host currently leaves a real `<br>` child:

```html
<p contenteditable="false"><span contenteditable>[abc]</span></p>
```

Expected empty host; Servo serializes `<span contenteditable=""><br></span>`. See `inc-273-nested-editing-host-placeholder.md` for the exact reproduction.

## Hypothesis and manual validation

`delete_the_selection` step 25 appends a collapsed block prop directly to any editable parent or editing host when its block has no visible children. For an inline parent/host this puts a block placeholder inside an inline wrapper rather than in the block that needs it. The experimental fix skips that insertion when the direct parent is inline.

## Validation required

Run the nested-host manual probe plus full delete/forwarddelete WPT. Manual exact-release validation confirms the hypothesis behaviorally: after the change the probe serializes `<span contenteditable="true"></span>` rather than `<span contenteditable="true"><br></span>`. Full WPT validation passed without regressions.


The exact control flow is still noteworthy: the same-text deletion step appears superficially unrelated to step 25, yet guarding the step-25 insertion eliminates the observed `<br>`. Treat step 25 as the measured insertion site and avoid a broader claim until full WPT results are available.

## Full real-WPT validation

Exact-release generated matrices:

```text
delete:
  before: 7842 assertions, 7736 passing / 106 failing
  after:  7842 assertions, 7739 passing / 103 failing
  fixed: 3, new failures: 0

forwarddelete:
  before: 7491 assertions, 7395 passing / 96 failing
  after:  7491 assertions, 7398 passing / 93 failing
  fixed: 3, new failures: 0
```

The fixed assertions are the nested inline editing-host cases for `<span>` and unknown elements in both deletion directions. Six stale WPT expectations were removed.
