# inc-461: select expanded state

Single-select `<select>` comboboxes now expose live expanded state from the element's `ElementState::OPEN` picker state. The state becomes true while the embedder-owned picker is open and returns to false when the picker response or cancellation is processed. Explicit `aria-expanded` and native disclosure state still take precedence.

Validation: `test_accessibility_select_expanded_state` passes in release mode on macOS arm64, covering trusted activation, open state, embedder submission, and closed state.
