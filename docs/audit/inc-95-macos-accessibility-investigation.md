# inc-95: macOS accessibility — repaint scheduling blocked web content

## Verdict

**Root cause found and mechanism-level fix verified locally.** Servoshell did receive webview AccessKit `TreeUpdate`s, but queued them indefinitely on static pages because they are forwarded to the platform adapter only during a GUI frame. After accessibility activation, the asynchronous document tree updates arrived without any further repaint being scheduled, so macOS saw only egui shell chrome.

The fix is to request a repaint whenever a webview accessibility tree update is queued. That repaint drains `Gui::pending_accesskit_updates` into the platform adapter. This is not a per-site or macOS-only content workaround; it repairs the shell event scheduling invariant for asynchronous accessibility updates.

## Before-fix evidence

System Events on this macOS VM has accessibility permission and can inspect servoshell. AccessKit activation is lazy: querying only `entire contents` initially returned 0; querying direct window children activates the adapter, after which the egui chrome tree appears.

With `--pref accessibility_enabled=true`, the activated macOS AX tree contained only shell chrome/window controls:

- 17–18 total nodes after activation.
- Present: Back, Forward, Reload, experimental-preferences checkbox, URL text field, tab checkbox, Close/New tab/New window, native window buttons/title.
- Absent: fixture heading, paragraph, link, button, input; initially no AXWebArea or document-content nodes.

Temporary instrumentation showed the updates were not missing at the engine/servoshell boundary. For the real fixture they arrived as:

- webview graft tree: 2 nodes;
- document tree: 18 nodes;
- final empty webview-tree update.

Before the fix there were queue entries but no drain entries. `Gui` only drains `pending_accesskit_updates` in `update_gui`/`update_user_interface_state`, and a static page does not otherwise schedule another frame after the asynchronous updates arrive.

## Fix verification

Uncommitted temporary instrumentation was removed after diagnosis. The verified servoshell change is only in `ports/servoshell/desktop/headed_window.rs`: queue the update as before, then send `AppEvent::RequestRepaint(window_id)` through the existing event-loop proxy.

After the fix, the same activation procedure produced:

- all three queued updates drained in order;
- 22 total AX nodes;
- `AXWebArea` present;
- `Heading` named `Hello heading` present;
- `AXLink` named `Example link` present.

Thus web content is now exposed through the grafted document tree on macOS rather than the AX tree stopping at shell chrome.

## Remaining accessibility gaps

The document tree itself contains 18 nodes and its `RootWebArea` has children for the fixture content, but macOS exposure is still incomplete:

- the heading and link are exposed because their semantic parent nodes carry labels;
- the paragraph is serialized as `Role::Paragraph` with a child `TextRun`, but neither appeared as readable static text in the System Events `entire contents` result;
- the button and input are currently serialized as generic container structure rather than `Role::Button` / a text-input role, so they did not appear as native macOS controls.

Those are separate content-serialization/platform-mapping gaps, not evidence against this scheduling fix. The scheduling fix is the prerequisite for any of that content reaching macOS at all.

## Harness note

While testing, port 8917 had both an old custom IPv4 server and a newer `--directory /tmp/feather-shot-harness` IPv6 server. `127.0.0.1` hit the stale IPv4 listener and loaded the old `static-ok` page, producing a false empty-document tree. Final verification used a single clean listener and confirmed that Servo's DOM really contained the fixture elements.
