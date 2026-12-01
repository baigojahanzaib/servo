# Inc 64 — a11y shell bridge unblock: accesskit 0.25 upgrade path verified

## The version pin (decisive finding)
The shell bridge was blocked by an accesskit version split, now fully mapped:
- servo engine produces tree updates in accesskit **0.24** types (workspace dep)
- feather shell-new uses egui 0.37, whose entire accesskit chain (egui-winit → accesskit_winit 0.34.2 → accesskit_unix 0.24.1) is accesskit **0.25.2**-typed
- `adapter.update_if_active(|| tree_update)` cannot unify across the two

## Verified: the engine upgrades clean
`accesskit = "0.25.2"` + `accesskit_consumer = "0.39.2"` in the workspace — `cargo check -p servo` passes with ZERO errors. The engine's accesskit usage is version-agnostic across the 0.24→0.25 API diff. (This branch carries exactly that two-line change.)

## Known breakage: ports/servoshell
servoshell uses egui **0.34** (accesskit 0.24 internally) — after the workspace upgrade its delegate impls and adapter calls mismatch BOTH ways (pinning accesskit 0.24 locally breaks the WebViewDelegate trait boundary; not pinning breaks the egui adapter calls). servoshell cannot bridge without either an egui upgrade or a translation layer. **feather never builds servoshell** — shell-new depends only on the `servo` crate, and cargo builds only the dependency graph, so this breakage does not affect feather. Documented here so no one is surprised; if servoshell ever needs to build on feather-engine, the fix is upgrading its egui to match.

## The shell wiring recipe (next session, pure shell work in feather shell-new)
Pattern extracted verbatim from ports/servoshell/desktop/gui.rs — all types now unify at accesskit 0.25:
1. Cargo.toml: egui-winit features `["clipboard", "accesskit"]` — ALREADY EDITED in the shell-new working tree, and resolution verified pulling accesskit_unix 0.24.1 (the AT-SPI adapter).
2. Init: `context.egui_winit.init_accesskit(event_loop, winit_window, event_loop_proxy)` — feather uses `ApplicationHandler<WakerEvent>` with a user-event enum, same shape as servoshell; WakerEvent needs a variant `From<egui_winit::accesskit_winit::Event>`.
3. Event routing: handle `InitialTreeRequested` → `egui_ctx.enable_accesskit()`; `ActionRequested` → `egui_winit.on_accesskit_action_request(req)`; `AccessibilityDeactivated` → `disable_accesskit()`.
4. Web content: implement `WebViewDelegate::notify_accessibility_tree_update` (currently default-noop in shell-new's EngineDelegate at engine.rs:198) → push to a pending vec; per frame drain into `egui_winit.accesskit.as_mut().update_if_active(|| tree_update)`; track `sent_webview_accesskit_trees: HashSet<TreeId>`; prune against live webviews; before first focus of a webview widget ensure its tree (via `webview.accesskit_tree_id()`) was sent. Also needed: `webview.set_accessibility_active(true)` gating (see servo.rs viewport-change resend logic).
5. Verify with the pyatspi harness (/tmp/a11ywalk.py + a11ytest.html): discriminators — feather app on AT-SPI desktop, link/button/heading roles with correct names.
