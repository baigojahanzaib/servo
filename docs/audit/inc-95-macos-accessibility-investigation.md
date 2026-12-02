# inc-95: macOS accessibility investigation — web content missing from AX tree (in progress)

## Current evidence

System Events on this macOS VM has accessibility permission and can inspect servoshell. AccessKit activation is lazy: querying only `entire contents` returned 0; querying direct window children activates the adapter, after which the egui chrome tree appears.

Fixture: heading, button, input, link, paragraph at `a11y.html`.

Without `--pref accessibility_enabled=true`, only shell chrome is expected because the servo pref defaults false. With `--pref accessibility_enabled=true`, the macOS AX tree still contains only shell chrome/window controls:

- 18 total nodes after activation.
- Present: Back, Forward, Reload, experimental-preferences checkbox, URL text field, tab checkbox, Close/New tab/New window, window buttons/title.
- Absent: fixture heading, paragraph, link, button, input; no AXWebArea or document-content nodes.

This is a genuine macOS accessibility gap candidate, not merely an absent pref. Next step: instrument servoshell's AccessKit update path to determine whether webview `TreeUpdate`s reach `Gui::pending_accesskit_updates` and the platform adapter, then distinguish engine-no-update vs shell-drop vs accesskit-macOS graft exposure failure.
