# inc-274: inline editing-host placeholder breaks

## Status

Experimental implementation in progress on `devin/inc-274-inline-host-placeholder`.

## Measured defect

Deleting all text in a nested inline editing host currently leaves a real `<br>` child:

```html
<p contenteditable="false"><span contenteditable>[abc]</span></p>
```

Expected empty host; Servo serializes `<span contenteditable=""><br></span>`. See `inc-273-nested-editing-host-placeholder.md` for the exact reproduction.

## Hypothesis under test

`delete_the_selection` step 25 appends a collapsed block prop directly to any editable parent or editing host when its block has no visible children. For an inline parent/host this puts a block placeholder inside an inline wrapper rather than in the block that needs it. The experimental fix skips that insertion when the direct parent is inline.

## Validation required

Run the nested-host manual probe plus full delete/forwarddelete WPT. This is a semantic experiment, not yet an accepted diagnosis.
