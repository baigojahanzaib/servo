# Audit increment 215 — increment-number collision survey + convention fix-forward

## Finding

`docs/audit/inc-NN-*.md` numbers are allocated independently by each lane and
collisions are extensive: 11+ colliding numbers in the 100-110 band alone
(e.g. inc-105 exists three times), plus fresh collisions at 177/179 as recently
as this week. The numbers are load-bearing: increments cross-reference each
other by number ("corrects inc-186", "folds inc-190"), so ambiguous numbers
corrupt the correction chain — a reader cannot tell which inc-105 a correction
refers to.

## Why not renumber in place

Merged increments are cited in merged PR bodies across both repos. Renaming
the files would strand every existing reference. History is append-only; the
damage is cosmetic-now but correctness-relevant for future corrections.

## Proposed convention (cheap, no history rewrite)

1. **Lane prefix on new increments**: `inc-216-linux-*.md` /
   `inc-216-mac-*.md` style names, or simply lane-specific number ranges
   (linux 200+, mac 300+, etc). Either kills future collisions.
2. **Next-number sentinel**: a single file `docs/audit/NEXT` containing one
   integer; each lane increments it in the same PR that adds its increment.
   Merge-time conflict on NEXT is then a *feature* — it forces renumbering
   before landing rather than silent collision after.
3. Corrections referencing pre-convention colliding numbers should name the
   file, not the bare number.

## Recommendation

Adopt (2) — the sentinel costs one line per PR and converts the failure mode
from silent corruption into a visible merge conflict.
