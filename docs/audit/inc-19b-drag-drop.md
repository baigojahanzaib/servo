# Increment 19b — drag-drop discrimination

Synthetic-event probing: dragstart/dragover/drop events fire and listeners run; `dataTransfer` is null on synthetic DragEvents — **spec-correct** (synthetic events only carry a constructor-passed dataTransfer), not a defect. Code-verified: `components/script/drag/html_drag.rs` implements the UA-initiated drag session machinery and full DataTransfer/DataTransferItem(ItemList) classes exist.

Verdict: drag-drop **IMPLEMENTED-presumed** — remaining unverified step is a real mouse-driven drag end-to-end (needs physical input simulation, not js).
