# Increment 198 — bg-clip:text verified broken: solid block, glyphs invisible

## Parity probe (real display, release, chrome reference)

`background: linear-gradient(...) + background-clip: text + color: transparent`:

- **Chrome**: gradient visible inside glyph shapes — correct
- **Feather**: the background renders as a SOLID RECTANGLE covering the whole
  heading box; the text itself is invisible (color:transparent with no
  glyph-clip compositing). Confirms the audit's PARTIAL note empirically —
  worse than "solid block artifact" for legibility: content vanishes entirely
  where authors use the pattern without a fallback color.

## Impact

Used for display typography on marketing/landing pages (instagram tagline —
the original audit observation — plus gradient-headline design fashion
broadly). Sites using it render key headings invisible or as color bars.
Visible defect class on real sites; P2 stands, arguably low-end P1 for
content-invisibility.

## Sizing note

Proper implementation needs glyph-mask compositing: rasterize the text run as
a mask, composite the element's background through it. In servo/webrender
terms this is a new display-list item or a mask+backdrop composite pair —
graphics-pipeline work, multi-day, not lane-scale. Document + defer unless a
scoreboard-critical site depends on it.

Cheap partial mitigation candidate (NOT implemented, noted for completeness):
when background-clip:text is present with color:transparent, ignoring the
clip and painting text with the background's first/avg color would keep
content legible. Deliberately non-spec; only worth it if invisibility proves
common in the wild.
