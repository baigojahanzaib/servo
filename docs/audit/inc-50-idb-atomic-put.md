# Audit increment 50 — IndexedDB put atomicity defect + repair (windows lane)

## Finding (empirical, reproducible)

`put_item` in the sqlite backend wrote the object row first and index entries
after. When a unique-index constraint fired mid-write, the error propagated but
the already-written rows were never rolled back — the violating record persisted
in the database. Whether the failure was externally visible depended on the
nondeterministic ordering in which indexes were processed (a violating put whose
non-unique index entries were written before the violation left the record
visible in those indexes; otherwise it left only invisible garbage).

Reproduction: the inc-49 verification page (`idx.html`) fails
`getall_order`/`getallkeys` ~40% of runs when the database carries a polluted
record from a prior load, because the violating record (id 9, the unique-email
duplicate) appears in `by_age` reads. Loop-verified 5 runs: 3 PASS / 2 FAIL
pre-fix, with the FAIL shape exactly matching partial-write pollution.

## Amplifying harness factor

The verification page reloads in the same profile in some probe configurations
(feather session-restore/start-URL interaction — the previously cataloged shell
defect), which is what made the polluted state visible to assertions that in
program order run before the violating write. The engine defect is real
regardless: partial writes persist in the database file.

## Repair

Unique constraints are now pre-checked before any write in `put_item`
(servo commit in the atomic-put PR). A conflicting entry belonging to the same
record (overwrite re-put with unchanged unique keys) is correctly excluded.
Implementation note: the first-pass pre-check was positioned after the
object-row write and still leaked the row — caught by extending
`test_index_maintenance` with atomicity assertions (object row absent, unique
index count unchanged). Final position: before any write in `put_item`.

Harness correction: initial end-to-end verification was invalidated by a shell
defect — session-restore reopens stale tabs alongside the probe start URL, so
two concurrent copies of the test page race against the same database (and the
shared-profile database accumulates pollution across runs). Deterministic
backend unit tests are the correct atomicity verification; the e2e harness now
deletes session.json before boot.

## Architectural gap documented (not fixed — out of lane scale)

The sqlite backend has no transaction machinery at all: every operation commits
immediately and independently, so aborting a multi-operation IndexedDB
transaction never rolls back its earlier writes. This violates IDB transaction
atomicity broadly (not just unique violations) and predates the index work.
A proper repair means either sqlite-level savepoint scaffolding keyed by
transaction id, or buffering writes per transaction until commit — a
cross-cutting storage-architecture project. Filed here as a documented known
limitation; the single-put atomicity fix above closes the dominant observable
case since most real-world constraint violations come from single puts.

## Symptom-index entries

- symptom: unique constraint violation seen but record still readable → suspect
  put_item write-ordering / missing rollback (FIXED for single puts; multi-op
  transactions still unprotected)
- symptom: IDB reads returning records that should have been aborted → suspect
  the no-transaction-machinery architectural gap in the sqlite backend
- negative result: index-entry write order nondeterminism is not itself a
  correctness defect once atomicity is enforced — it only amplified visibility
