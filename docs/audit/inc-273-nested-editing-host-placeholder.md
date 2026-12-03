# inc-273: nested editing-host placeholder break

## Status

Investigation documented on `devin/inc-273-nested-host-placeholder`; implementation not yet validated.

## Measured defect

WPT delete and forwarddelete expectations agree that deleting all text in a nested inline editing host leaves the host empty:

```html
<p contenteditable="false"><span contenteditable>[abc]</span></p>
```

Expected after deletion:

```html
<p contenteditable="false"><span contenteditable=""></span></p>
```

Servo instead serializes:

```html
<p contenteditable="false"><span contenteditable=""><br></span></p>
```

The same failure occurs with an unknown inline element as the nested editing host, in both delete directions.

## Exact-release reproduction

`/home/ubuntu/wltest/inc273-nested-host-probe.html` creates the same range explicitly. The range starts and ends in the same text node at offsets 0 and 3, is noncollapsed, and `execCommand("delete")` returns true. Afterward the nested span contains a real DOM `<br>`; this is not merely a layout caret placeholder because it appears in `innerHTML`.

## Refuted hypotheses

- `delete_the_selection` step 21, the same-text-node path, does execute for this shape and does not append a `<br>`.
- `canonicalize_whitespace` does not append `<br>` elements.
- Layout caret placeholders do not explain the result, because they are rendering artifacts rather than DOM children visible to `innerHTML`.

## Open diagnosis

The insertion site remains unidentified. Candidate areas are selection/caret mutation side effects or formatting state restoration. The next implementation step should instrument the editing `<br>` creation sites or bisect `restore_states_and_values` in the same-text deletion path, then validate both delete and forwarddelete because they share `delete_the_selection` for noncollapsed ranges.
