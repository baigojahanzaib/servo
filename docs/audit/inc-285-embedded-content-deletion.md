# inc-285: deletion across replaced embedded content

## Measured defect

Backward and forward deletion descend into fallback text of replaced embedded content instead of deleting the element atomically. WPT expects replaced elements to be removed as one object while object fallback content remains editable when the object does not load external content.

Examples:

- `abc<iframe>def</iframe>[]ghi` backward-delete should become `abcghi`, not `abc<iframe>de</iframe>ghi`.
- `abc[]<iframe>def</iframe>ghi` forward-delete should become `abcghi`, not `abc<iframe>ef</iframe>ghi`.
- The same atomic behavior is expected for successfully loaded `object`, `meter`, `progress`, control-rendered `audio`, and `video`.
- `<object>abc</object>[]def` without external content should still edit fallback text and become `<object>ab</object>def`.

## Experiment

Treat rendered replaced embedded widgets as atomic deletion boundaries: iframe, embed, canvas, meter, progress, video, control-rendered audio, and object elements with a `data` URL. Do not treat data-less object as atomic so fallback content remains editable.

Validation requires full delete/forwarddelete matrices because inline-boundary descent is shared by all deletion cases.

## Manual validation

Exact release-binary probe results:

- backward/forward iframe, object with `data`, meter, control-rendered audio, and video all become `abcghi`.
- data-less object fallback remains editable: backward gives `<object>ab</object>def`, forward gives `abc<object>ef</object>`.
- inline wrappers do not block atomic behavior: backward `<span>abc<object data="about:blank">def</object></span>ghi` gives `<span>abc</span>ghi`; forward gives `abc<span>ghi</span>`.

## Exact validation

| matrix | before | after | result |
| --- | ---: | ---: | --- |
| delete | 7784/7842 | 7791/7842 | seven compare-innerHTML assertions fixed, zero regressions |
| forwarddelete | 7448/7491 | 7455/7491 | seven compare-innerHTML assertions fixed, zero regressions |
| insertText | 3008/3009 | 3008/3009 | unchanged |

The fixed assertions are the object-with-data, iframe, meter, progress, control-rendered audio, and video cases in both directions. Fourteen exact passing expectations were pruned.
