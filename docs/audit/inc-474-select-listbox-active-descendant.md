# inc-474: select listbox active descendant

Date: 2026-12-06

## Problem

Inc-473 added an internal keyboard-focused option for multiple-selection
listboxes, but that focus is currently visual-only. Assistive technology is not
told which row is active because the select accessibility node has no
`aria-activedescendant` relationship.

## Constraints

- The focused row is generated inside the select's closed UA shadow tree rather
  than being the light-DOM `option` element itself.
- Rows may be nested inside optgroup group containers after inc-472.
- Positional row reuse means a row's identity is stable across ordinary state
  updates, but it does not necessarily represent the same light-DOM option
  after structural mutation.
- The relationship must be derivable without mutating author-visible light-DOM
  ARIA attributes or assigning document-unique HTML ids to internal rows.
- The active descendant relationship should exist only while the select control
  has focus; blur must clear it.

## Mechanism

1. Focused UA-shadow option rows carry the internal
   `data-servo-select-focused-option` attribute. This attribute lives only in
   the closed shadow tree and is synchronized with the existing visual focus
   state, so blur and listbox-mode changes remove it naturally.
2. Layout accessibility serialization records that internal attribute on the
   row's `AccessibilityNode` without exposing the attribute itself in AccessKit.
3. Tree-wide relationship resolution scans each native select listbox's
   accessibility descendants for the focused row and directly writes the
   resulting AccessKit active-descendant node relationship. No generated HTML
   ids or author-visible `aria-activedescendant` mutations are involved.
4. Accessibility coverage resolves the relationship through the normal
   AccessKit tree rather than querying shadow DOM directly, then verifies
   initial focus, Ctrl+Arrow movement and blur clearing.

## Non-goals / open questions

- This does not make shadow rows themselves focusable DOM elements; the select
  retains DOM focus.
- Exact platform-native behavior for whether active descendant persists while
  blurred should be treated as deferred if Chromium retains it.

## Coverage

`test_accessibility_select_listbox_active_descendant` passes: it resolves the
AccessKit active descendant for initial focus, verifies that Ctrl+Arrow moves
the relationship to the next row without changing selection, and verifies that
blur clears the relationship.

## Refuted first approach

The first implementation attempt generated `servo-select-option-row-N` HTML ids
and wrote the host select's author-visible `aria-activedescendant` attribute as
a bridge into the generic idref resolver. It also initially used
`set_string_attribute` for `id`, which panicked because HTML `id` requires an
atomic attribute value. Although fixing that made the test pass, the approach
was rejected before banking because it leaked implementation state into page-
observable DOM and could overwrite author-supplied ARIA state.
