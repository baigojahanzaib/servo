# Increment 381: selections crossing outside editing hosts

## Problem

A document selection can start before a contenteditable host, end inside it, start inside and end after it, or fully contain it while both endpoints are outside. The host-local accessibility text object cannot represent the non-editable portions, but it must still expose the editable intersection rather than dropping the selection entirely.

The initial clamping investigation exposed a second mechanism bug in the selection-damage tracking added for editing hosts. Damage tracking only treated a host as selection-dependent when one endpoint had that host as its editing host. A selection fully containing a host has neither endpoint inside the host, so the tracker cleared its record. When the selection then moved completely after the host, no further damage was generated and the stale clamped selection remained visible to assistive technology.

## Mechanism

Forward serialization now compares light-DOM boundary points and intersects the document selection with the host:

- endpoints inside the host resolve normally;
- an outside start endpoint clamps to the start of the host;
- an outside end endpoint clamps to the end of the host;
- selections wholly outside the host expose no selection on that host;
- collapsed carets inside the host are never treated as outside merely because they have no width.

Script-side accessibility damage now tracks every editing host intersected by the selection, not only hosts containing an endpoint. This covers both a host fully contained by the selection and multiple sibling editing hosts intersected by one selection. Previously exposed hosts are damaged again on the next selection mutation so stale host-local selection state can clear.

## Validation

Linux validation, not native macOS VoiceOver validation:

- `cargo check` compilation of the `servo` accessibility test target passes;
- `test_accessibility_contenteditable_selection_crossing_host_is_clamped` passes in about 0.2 seconds, covering before→inside `(0,2)`, inside→after `(2,6)`, before→after `(0,6)`, backward inside→before `(2,0)`, and disjoint after→after removal;
- focused embedded-object forward and reverse selection tests pass;
- `test_accessibility_contenteditable_selection_spanning_multiple_hosts` passes in about 0.24 seconds, covering two sibling hosts fully contained in one selection and subsequent stale-state removal from both;
- the full isolated accessibility suite passes 165/165.

## Boundaries

Only the host-local intersection is exposed. Non-editable outside portions still cannot be represented inside the host's text object, which is the correct ownership boundary for this representation. This does not affect visual selection painting, editing commands, or native macOS adapter behavior directly.
