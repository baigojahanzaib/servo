# Increment 207 — remaining ARIA role mappings

Explicit ARIA `application`, `comment`, `form`, `img`, `mark`, `marquee`, and `region` roles now
map to their AccessKit counterparts instead of dropping to generic containers. Generic ARIA-name
serialization already supplies author-provided labels, so roles with author-supplied naming
requirements no longer need to be excluded for that reason.
