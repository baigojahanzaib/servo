# Increment 210 — media and embedded SVG roles

Native `<audio>`, `<video>`, and outer `<svg>` elements now serialize as AccessKit `Audio`,
`Video`, and `SvgRoot` rather than generic containers. This preserves the semantic difference
between media players and vector-image documents for platform accessibility clients while leaving
media-control internals and deeper SVG structure as separate architecture work.
