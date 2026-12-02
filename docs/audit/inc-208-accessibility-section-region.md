# Increment 208 — named sections as regions

`<section>` now serializes as AccessKit `Region` when it has a nonempty author-provided
`aria-label` or `aria-labelledby`; unnamed sections remain generic containers. This implements the
host-language distinction that makes only named sections landmarks while avoiding landmark noise
from anonymous sections. Attribute mutations re-evaluate the role dynamically.
