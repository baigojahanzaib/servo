# inc-266: line-break visibility in collapsed deletion

## Status

Implementation in progress on `devin/inc-266-delete-linebreaks`.

## Defect

Collapsed backward deletion before text after a `<br>` deletes both the break and the preceding character. For example, real WPT evidence and a mutation probe show:

```text
foo<br>[]bar -> fobar
```

while the required result is `foobar`. Mutation order shows the `<br>` removed first and then `foo` changed to `fo`. The delete walk treats the `<br>` as an editable invisible node, removes it as invisible cleanup, descends into the preceding text node, and then performs the ordinary character deletion.

## Root cause

`HTMLBRElement::is_extraneous_line_break` was a placeholder: it returned true essentially for every inline `<br>`. That made most line breaks invisible for editing cleanup. The editing specification instead defines an extraneous line break by visual effect: removing the `<br>` must not change layout.

## Mechanism

Implement the reference-layout test. Temporarily normalize the nearest non-inline ancestor's height constraints, measure its height, hide the `<br>` with `display:none`, measure again, restore both style attributes exactly, and classify the break as extraneous only when the height is unchanged. A zero original height is treated conservatively as not extraneous, and the specification's sole-child-of-`li` exception is preserved.

Servo's editable-content caret placeholders initially contaminated this measurement. Plain Servo layout matches Chromium for trailing breaks (`foo<br>` height unchanged when the break is hidden), but editable content measured one line taller because every editable text run can carry a caret placeholder. The measurement therefore temporarily disables the editing host's `contenteditable` attribute while measuring and restores the exact attribute afterward. This measures document layout rather than caret-affordance layout.

Making that temporary edit exposed a real invalidation defect: changing `contenteditable` did not reconstruct layout boxes, so previously constructed caret placeholders survived the attribute change. `contenteditable` mutations now dirty the element with `NodeDamage::Other`, because caret-placeholder box construction depends on editability.

Two speculative cleanup deviations were tested and rejected: treating collapsed block props themselves as deletion cleanup over-deleted consecutive breaks (`<p>foo<br><br></p><p>[]bar</p>` lost both breaks), and treating their ancestors as invisible during the initial ascent prevented ordinary block merging. The final implementation keeps the specification's invisible-node cleanup tests unchanged.

## Validation

Manual release validation passed all target probes:

```text
foo<br>[]bar                                      -> foobar
<p>foo<br><br></p><p>[]bar</p>                    -> <p>foo<br>bar</p>
<p>foo<br></p><p>[]bar</p>                        -> <p>foobar</p>
foo[]<p><br></p> forward-delete                  -> foo
foo[]<p><span><br></span></p> forward-delete     -> foo
<ol><li>foo</li></ol><p>[]<br></p> backspace     -> <ol><li>foo</li></ol>
foo<br><ol><li>[]bar</li><li>baz</li></ol>       -> foo<div>bar</div><ol><li>baz</li></ol>
```

The mutable measurement instrumentation used during diagnosis was removed. Exact-commit release validation covered all eight delete shards (7,842 assertions) and all eight forwarddelete shards (7,491 assertions):

- `delete`: measured failures decreased from 190 to 163; 34 previously failing assertions passed.
- `forwarddelete`: measured failures decreased from 137 to 109; 28 previously failing assertions passed, with zero newly failing assertions.
- Exact WPT evidence removed 66 stale `delete` expectations and 57 stale `forwarddelete` expectations. These counts include expectations that were already stale before this increment but are now confirmed passing at the exact commit.

Seven delete assertions newly failed in the baseline comparison. Four involve no `<br>` (the bold/whitespace cases) or noneditable-inline spacing and cannot be caused by the visibility change; they are cross-test/canonicalization interactions requiring separate audit. Three are table-cell cases where correct break visibility exposes incomplete table deletion behavior; they remain measured defects rather than being hidden by the old all-breaks-invisible placeholder.
