# inc-232 — wheel listener hit-state fix

`horizontal_wheel_input_state` now includes `PipelineDetails::has_document_non_passive_wheel` in addition to per-hit-test-item flags. Window/document-level non-passive wheel listeners do not necessarily tag the hit-tested element itself; omitting this pipeline-level bit allowed browser-history swipes through pages that explicitly preventDefault wheel input. `cargo check -p servo --lib` passes on macOS.
