# Audit increment 106 — a11y coverage REFINED: engine tree verified complete; real gap is role-mapping breadth, not population (corrects inc-105)

Linux lane, 2026-12-02. Engine-side ground truth via `FEATHER_DIAGNOSTICS=accessibility-tree` (new shell env passthrough, feather devin/diagnostics-env-passthrough) + accesskit_consumer filter source read.

## Correction 1 — the engine tree is COMPLETE

The layout-thread accessibility tree print on the probe page shows everything inc-105 reported missing: `TextInput`/`CheckBox`/`Button` with correct labels ("FormSubmitText"), form children, list items, text runs WITH actual text content ("Standalone paragraph text."), correct bounds on every node. Tree construction is not the gap — servo's engine-side a11y tree is remarkably complete.

## Correction 2 — form controls DO reach AT-SPI on current engine

Re-running the pyatspi walk against a current-engine build: `entry` ×2, `check box`, `push button : SubmitButton` all present in the web area. inc-105's "form controls absent" was measured on the release binary (built Dec 1 23:53, engine frozen at build time) — the current feather-engine exposes them. **Lesson banked: a11y verification must state engine revision; the release binary skews behind feather-engine within hours during active arcs.**

## Correction 3 — GenericContainer/TextRun exclusion is accesskit BY DESIGN, not a bug

`accesskit_consumer::common_filter` explicitly returns `ExcludeNode` for `Role::GenericContainer` and `Role::TextRun` — generic containers are layout noise for ATs (children still surface, reparented), and text runs are folded into parent names/text interfaces rather than exposed as objects. This matches big-4 AT behavior. Consequently several inc-105 "gaps" dissolve:

- form/label/div nodes absent → correct by design (children still exposed)
- paragraph having no child objects → correct by design; static text reaches screen readers through the AT-SPI **Text interface** on the parent, not child nodes (text-interface content verification remains open, but absence of child objects is not evidence of absence)

## The REAL remaining gap: ARIA host-role mapping breadth

Elements that should carry semantic roles but currently map to GenericContainer in `role_from_dom_node`: `<ul>`/`<ol>` (should be List), `<li>` (ListItem), `<img>` (Image — its alt text is therefore invisible to ATs), `<form>` (Form landmark), `<label>` association (`labelledby` wiring — input labels like "FormFieldLabel" don't reach their inputs). Because the filter correctly drops GenericContainers, these structural semantics vanish: **a screen reader user perceives a flat soup of headings/links/inputs with no list structure, no images, no form boundaries, and unlabeled inputs.**

Also still open: shell chrome nodes surface as AT-SPI `unknown` role (egui-side role assignment), and text-interface content verification.

## Revised verdict

Master-table a11y row stays PARTIAL but the precise gap is now: (1) role-mapping breadth for list/image/form structural elements — small, lane-scale additions to `role_from_dom_node` + label association wiring; (2) text-interface verification; (3) egui chrome roles. NOT tree population, NOT the bridge, NOT transport — all three verified working.

## Symptom index update

- symptom: screen reader shows links/headings/inputs but no lists/images/form structure → missing ARIA host-role mappings in `role_from_dom_node` (layout/accessibility_node.rs) — the elements ARE in the tree as GenericContainer and accesskit correctly drops that role.
- symptom: verification shows fewer nodes than expected → check whether the missing nodes are GenericContainer/TextRun before concluding anything; accesskit excludes both by design.
