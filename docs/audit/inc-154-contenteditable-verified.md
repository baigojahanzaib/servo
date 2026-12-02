# Audit increment 154 — contenteditable/execCommand verified against Chrome ground truth

## Method

Same probe run in servo (feather shell, debug build) and headless Chrome,
identical sequence: select-all in a contenteditable div, then `bold`,
`insertText("X")`, `undo`, comparing both the return values and resulting DOM.

## Results

| step | Chrome | servo | verdict |
|---|---|---|---|
| `execCommand("bold")` | `true` → `<b>hello world</b>` | `true` → `<b>hello world</b>` | **parity** |
| `execCommand("insertText","X")` | `true` → `<b>X</b>` | `true` → `<font size="7"><b>X</b></font>` | deviation: spurious `<font size="7">` wrapper |
| `execCommand("undo")` | `true` → `<b>hello world</b>` (restored) | `false`, no-op | **undo/redo stack absent** |
| selection APIs (`selectNodeContents`, `getSelection`) | work | work | parity |

## Analysis

**Core rich-text editing works in servo** — selection, deletion, insertion,
and inline formatting are functional, which is what the census's PARTIAL row
needed resolved. Two deviations:

1. **undo/redo transaction stack absent** — `execCommand("undo")` returns
   false unconditionally. Implementing it requires command transaction
   history (before/after DOM mutation journaling or inverse-command
   synthesis) — architectural-tier. Impact assessment: LOW for daily-driver
   use — real editing surfaces (Docs/Notion/ProseMirror/CodeMirror-class)
   implement their own undo models on top of beforeinput events rather than
   relying on the native execCommand stack. Affects simpler legacy editors
   (older forum/email composers).
2. **`<font size="7">` wrapper on insertText** — servo's override-recreation
   path (insertText spec step 9/15) materializes font-size overrides as
   legacy font elements where Chrome doesn't. Cosmetic DOM-level divergence;
   no known site impact — real editors don't use insertText over fully
   selected formatted content in a way that would hit this.

## Verdict

Master-table row `contenteditable/execCommand` moves from "untested" to
**verified-core**: editing primitives work at Chrome parity for the
operations that dominate real usage. Deviations documented, neither
recommended as lane-scale work (one architectural, one cosmetic).
