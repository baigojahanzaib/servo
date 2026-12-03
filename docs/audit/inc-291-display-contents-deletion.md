# inc-291: display-contents flex/grid deletion

## Evidence

Post-inc-290 matrices still fail sixteen display-contents flex/grid compare-innerHTML assertions: eight backward delete and eight forwarddelete across flex and grid. The shapes are:

```text
<span>abc</span><span style=display:contents>[]def</span>
<span>abc</span><span style=display:contents><span>[]def</span></span>
<span style=display:contents>abc</span><span>[]def</span>
<span style=display:contents><span>abc</span></span><span>[]def</span>
```

inside `<div style=display:flex>` or `<div style=display:grid>`, plus the corresponding forwarddelete forms.

Backward cases that begin in a following ordinary item currently delete the preceding display-contents contents outright: for example `<span style=display:contents>abc</span><span>[]def</span>` becomes `<span>def</span>`. Generated WPT expects `abcdef` inside the display-contents wrapper.

## Diagnosis

`display: contents` is represented as outside `None` plus inside `Contents`. Editing visibility used only the outside value, so it treated display-contents subtrees as if they were `display:none`. That makes editable content inside the wrapper invisible to deletion scans. Backward scans can therefore remove the whole wrapper as an invisible node instead of merging across the flex/grid item boundary.

The first experiment distinguishes exact `display:none` from `display:contents` for editing visibility. This is not the refuted inc-282 block-classification-only experiment: it corrects the spec visibility prerequisite before any block-merging design. Display-contents elements still do not themselves become block nodes merely because their children are flex/grid items.

## Block-merge design constraint

Visibility alone is not expected to solve every case. When a display-contents wrapper directly contains bare text inside a flex/grid container, layout creates an anonymous item but deletion has no ordinary DOM block to use as the merge endpoint. The wrapper is the only DOM node that can represent that item in `delete_the_selection`. When the display-contents wrapper contains a span, that span is itself blockified and should remain the merge endpoint, preserving the generated wrapper structure.

Therefore the likely combined design is:

1. exact `display:none` visibility, so contents subtrees are not invisible;
2. a narrow block-proxy classification for direct display-contents children of flex/grid containers, so bare-text contents can act as merge endpoints;
3. measured preservation/removal of wrappers in `delete_the_selection` rather than wholesale classification changes.

## First experiment result

Exact `display:none` visibility alone fixed eight of sixteen manual cases: every variant where the display-contents wrapper contains an inner span. Those inner spans are already blockified flex/grid items and act as correct merge endpoints once they are visible. The remaining failures are precisely the bare-text variants:

- plain item before display-contents bare text: the transparent wrapper is moved inside the preceding item instead of being unwrapped;
- display-contents bare text before a plain item: following text is extracted as a bare sibling instead of merging into the transparent wrapper.

This confirms the anonymous-item endpoint hypothesis. The next experiment combines visibility with the narrow display-contents flex/grid item block proxy. Unlike the refuted inc-282 classification-only experiment, this retains the visibility correction that prevents scans from deleting the subtree as invisible.

Chrome control measurements partially diverge from generated WPT. Chrome matches the nested-span expectations, merges bare `def` into the preceding item but leaves an empty display-contents `<br>` wrapper, and leaves `def` as a bare sibling when the preceding content is bare text inside display contents. Generated WPT instead requires complete wrapper cleanup or merging into the transparent wrapper. This increment targets generated WPT while recording that divergence.

## Combined manual validation

The combined visibility + display-contents item-proxy implementation passes all sixteen manual target shapes in both flex and grid:

- plain item before display-contents bare text → `abcdef` inside the plain item;
- plain item before display-contents inner span → `abcdef` inside the plain item;
- display-contents bare text before plain item → `abcdef` inside the display-contents wrapper;
- display-contents inner span before plain item → `abcdef` inside the inner span, preserving both expected wrappers.

Full WPT matrix validation is required because the block proxy affects shared editing classification.

## Final WPT validation

Full matrix comparison against the exact post-inc-290 baseline (`inc290full`):

```text
delete        7814/7842 -> 7822/7842, 8 fixed assertions, 0 regressions
forwarddelete 7463/7491 -> 7471/7491, 8 fixed assertions, 0 regressions
insertText    3008/3009 -> 3008/3009, unchanged
```

Pruned exact passing metadata: eight delete and eight forwarddelete display-contents compare-innerHTML assertions. The combined mechanism is required: exact `display:none` visibility prevents scans from treating contents subtrees as invisible, while the narrow flex/grid item proxy gives bare text inside a transparent wrapper a DOM block endpoint for selection block merging.
