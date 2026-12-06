# inc-462: select expanded-state cancellation

Embedder-control cancellation now clears a select picker's open state locally when Servo hides the control because the element is disabled, removed, or its document/control owner is torn down. Re-activating an already-open select is also ignored, avoiding duplicate embedder picker controls. Listbox-shaped selects no longer open the transient picker at all; their persistent row interaction remains the rendering-architecture work in inc-457. Previously the visible-control entry was removed before any embedder response could be matched, so the accessibility expanded state could remain stuck open.

Validation: `test_accessibility_select_expanded_state` passes in release mode on macOS arm64, covering trusted activation, open state, embedder submission, closed state, and disabled-control cancellation.
