# Increment 28 — text input + contenteditable: IMPLEMENTED, verified end-to-end

Real-keystroke verification: typed text lands in both a plain input (`input=[inp]`) and a contenteditable div (`cedit=[ced]`), with caret rendering in the contenteditable. DOM focus tracking correct throughout. **Verdict: IMPLEMENTED — typing in web content fully works.** Upgrades contenteditable/forms-input rows.

**Two harness artifacts that masked this (lessons for all future input verification)**:
1. Xvfb has no window manager, so NO window holds X input focus by default — xdotool type goes nowhere. Must `xdotool windowfocus <id>` first. Mouse clicks are unaffected (xdotool targets windows directly), which is why click-based tests always worked.
2. Feather session-restore reopens the previous session's tabs on launch — the restored tab shows IN FRONT and the launch URL may not be the visible tab. Tests that assume the launch URL is visible must delete `/tmp/swcfg2/cfg/feather/session.json` before launch. This artifact falsified several earlier test rounds (stale "canceltest/dndtest" pages appearing).
