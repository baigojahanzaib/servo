# Increment 213 — canvas role

Native `<canvas>` now serializes as AccessKit `Canvas` rather than a generic container. This
preserves the distinction between script-rendered bitmap content and ordinary layout containers;
the canvas's author-provided ARIA name is supplied by existing generic name serialization.
