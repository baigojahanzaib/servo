# Audit increment 105 — a11y node coverage measured end-to-end: graft works, form controls/lists/images/text absent from web tree

Linux lane, 2026-12-02. Answers the master list's open P1: "accessibility tree completeness — unverified end-to-end with a screen reader." Verified with a real AT-SPI client (pyatspi tree walk against the live registry) on the release binary incl. feather#689.

## Harness (banked — the setup is non-obvious)

- pyatspi works only on /usr/bin/python3 (not pyenv).
- accesskit_unix registers the application ONLY when `org.a11y.Status IsEnabled` is true on the session bus — it watches the property and connects to the a11y bus on transition. IsEnabled is directly settable: `gdbus call --session --dest org.a11y.Bus --object-path /org/a11y/bus --method org.freedesktop.DBus.Properties.Set org.a11y.Status IsEnabled "<true>"`.
- Abstract-socket session buses survive VM restarts (`~/.dbus/session-bus/*-0`); the at-spi PATH socket `~/.cache/at-spi/bus_0` does not — recreate the dir and re-query `org.a11y.Bus.GetAddress`.

## Measured tree (semantic probe page: nav links, h1/h2, article, form with labeled text+email inputs, checkbox, submit button, ul/li, img alt, standalone link, footer)

**Present and correct**:
- Shell chrome: application→frame→panels; named controls — tab titles, "New tab (Ctrl+T)", "Reload (Ctrl+R)", "Bookmark this page", omnibox `entry`, "Shields: 11 blocked", "Downloads", "Profile", "Menu". Feather is genuinely screen-reader-visible end-to-end.
- Web content graft: `document web` node present with real content structure — `landmark` (nav/main/footer), `link` nodes WITH CORRECT NAMES (NavLinkOne/NavLinkTwo/StandaloneLink), `heading` nodes with correct names, `article`, `paragraph`.

**Absent — systematic, not load-timing (page fully loaded, structural nodes present)**:
- ALL form controls: both labeled text/email inputs, the checkbox, the submit button — none appear.
- List structure: no `list`/`listitem` nodes.
- The `img` with alt text — no node.
- Text content: `paragraph` node exists but carries NO text run children/names — text leaf content absent throughout.

## Assessment

- Role MAPPING is not the gap: `components/layout/accessibility/accessibility_node.rs` `input_role()` correctly maps every input type (checkbox→CheckBox, email→EmailInput, submit→Button etc.), and host-general-role resolution exists. The roles are implemented.
- The gap is in tree POPULATION/traversal: form controls, list items, images, and text runs never make it into the tree that reaches the embedder. Whether they're filtered during box-tree walking, dropped as zero-area, or excluded by some damage/epoch path is the open dig — entry point: `components/layout/accessibility/accessibility_tree.rs` update_tree + the box-tree-to-a11y-node traversal.
- Shell-chrome roles surface as AT-SPI `unknown` even for named buttons — egui-side role assignment gap (egui accesskit integration), separate from web content, cosmetic-by-comparison since names do come through.

## Impact restatement

Screen-reader users can navigate feather's chrome and the document's landmark/heading/link skeleton today, but cannot perceive or operate forms — the single most important interactive element class — nor read paragraph text. Master-table verdict stands at PARTIAL with the gap now concrete: tree-population completeness for interactive + text nodes.

## Symptom index

- symptom: screen reader sees links/headings but no inputs/buttons/text in web content → tree-population gap in layout accessibility walking, NOT role mapping (mapping verified complete in source) and NOT the shell bridge (graft verified working).
- symptom: no feather app visible to AT-SPI clients at all → IsEnabled not set on the session bus; set it per the harness section before concluding anything about registration.
