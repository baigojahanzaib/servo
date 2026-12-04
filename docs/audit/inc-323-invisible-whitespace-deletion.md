# inc-323: invisible collapsible whitespace deletion

## Mechanism

Canonicalize-whitespace runs before collapsed `delete` and `forwarddelete`. At a line start/end it intentionally turns collapsible spaces into non-breaking spaces so later insertion has stable whitespace. That is correct for insertion, but destructive for deletion: whitespace that is invisible because it starts or ends a line became a visible single-character deletion target.

Examples:

- backspace in `<div> []abc</div>` deleted the canonicalized leading space and produced `<div>abc</div>`;
- forward-delete in `<div>abc[] </div>` deleted the canonicalized trailing space and produced `<div>abc</div>`;
- joining `<div>abc  </div> <div>  []def</div>` left one of those invisible spaces behind, producing a visible space after the join.

The fix treats a same-text-node run as invisible only when all of these hold:

- every character before the caret (backward delete) or after it (forward delete) is collapsible ASCII whitespace;
- the inherited whitespace mode is `collapse` (`normal`/`nowrap`);
- the text node follows a line break for backward delete, or precedes one for forward delete.

When detected, canonicalization is skipped and the scan starts at the logical line boundary. If the scan reaches the editing-host boundary without a deletion target, the command is a no-op and the whitespace is preserved. If the scan finds a real block-boundary deletion target, the invisible prefix/suffix is explicitly removed before the boundary selection is deleted, preventing it from becoming visible in the joined block.

## Validation

Exact commit release build.

Targeted WPT evidence:

- `delete ?6795-6825`: `<div> []abc</div>` and `<div> [] abc</div>` compare-innerHTML pass;
- `delete ?6884-6896`: `<div>abc  </div> <div>  []def</div>` compare-innerHTML passes;
- `forwarddelete ?6460-6495`: `<div>abc[] </div>` and `<div>abc[] </div><div>def</div>` compare-innerHTML pass, 36/36 passing in that range;
- `forwarddelete ?6505-6545`: adjacent-boundary whitespace cases pass.

Full generated matrices:

- delete: 7842 results, 14 compare-innerHTML failures;
- forwarddelete: 7491 results, 17 compare-innerHTML failures.

Compared with the inc-292 full-matrix baseline:

- delete compare failures: 17 -> 14, three fixed, zero regressions;
- forwarddelete compare failures: 19 -> 17, two fixed, zero regressions.

Fixed assertions:

- `<div> []abc</div>`;
- `<div> [] abc</div>`;
- `<div>abc  </div> <div>  []def</div>`;
- `<div>abc[] </div>`;
- `<div>abc [] </div>`.

## Remaining measured clusters

This does not yet solve the separate visible-whitespace cluster cases (`nowrap` contiguous whitespace deletion), `pre-line` preserved-newline interaction, table phantom `<br>`, list wrapper merging, or noneditable-island/NBSP cases. Those remain measured failures in the full matrices.
