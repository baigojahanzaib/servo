# inc-493: stylo patching mechanics (vendored stylo)

## Critical discovery: stylo is vendored, not a live git dependency

`Cargo.toml` lists stylo crates as pinned git dependencies
(`github.com/servo/stylo`, rev `37a10b5fff`), **but a `[patch]` section
overrides all of them with in-tree copies under `vendor/stylo/`**:

```toml
[patch."https://github.com/servo/stylo"]
selectors = { path = "vendor/stylo/selectors" }
servo_arc = { path = "vendor/stylo/servo_arc" }
stylo = { path = "vendor/stylo/style" }
stylo_atoms = { path = "vendor/stylo/stylo_atoms" }
stylo_dom = { path = "vendor/stylo/stylo_dom" }
stylo_malloc_size_of = { path = "vendor/stylo/malloc_size_of" }
stylo_static_prefs = { path = "vendor/stylo/stylo_static_prefs" }
stylo_traits = { path = "vendor/stylo/style_traits" }
```

The git rev in the dependency spec is inert — the vendored copy is the only
source that compiles. The vendor copy already carries fleet modifications
(e.g. `atom!("finish")`/`atom!("remove")` for the animation work, which
upstream stylo does not have).

## Mechanics of a stylo change (trivial)

1. Edit the vendored source under `vendor/stylo/` directly.
2. Rebuild — stylo crates and everything downstream recompile
   (~20-30 min for `cargo build --release -p servoshell`).
3. Commit as part of the servo PR. No fork, no repin, no cross-repo dance.

## The baigojahanzaib/stylo fork

A fork exists (`github.com/baigojahanzaib/stylo`, branch `feather-engine`,
rev `1e586efb5e065a98d2cf3061da5600ddf36305c8` carrying the position-visibility
grammar patch) from the brief period when the git pin was believed live. It is
now unnecessary for patching, but keep it as a reference vehicle: if upstream
servo ever switches back to consuming stylo by git rev, the fork is the
carry-forward path. Do not invest in it otherwise.

## Rules

- Never open upstream PRs (one-directional porting).
- Every stylo patch needs a servo-side WPT validation story in its PR.
- Record patches in this file.

## Patch log

| patch | vendored location | validation |
|---|---|---|
| position-visibility keyword grammar: `anchors-valid`/`anchors-visible` → spec `anchor-valid`/`anchor-visible` (bitflags constants renamed `ANCHOR_VALID`/`ANCHOR_VISIBLE`, longhands.toml initial value constant renamed) | `vendor/stylo/style/values/specified/position.rs` (~line 835), `vendor/stylo/style/properties/longhands.toml` (~line 1767) | css/css-anchor-position anchor-visible family — non-vacuous engagement |
