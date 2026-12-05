# Audit increment 335 — burst methodology verdicts: servo immunity significant, mp containment-not-prevention

2026-12-05 21:40 UTC. Author: windows child session (heap-corruption dig).

## Methodology advance: burst harness

Corruption pressure is maximal in rapid create/destroy cycles (the ignition
discovery). `gh6bat.py` runs interleaved bursts: 10 rapid 6s cycles per variant,
rotating ctl (single-process feather) / mp (multiprocess feather) / servo
(servoshell), all loading https://github.com. Detection: corruption-coded exits
(0xC0000374/0xC0000005) plus capture-file growth (vectored handler installed in
both main and content processes).

## Verdicts at 150 cycles per variant

| variant | rc-corrupt | capture events | reading |
|---|---|---|---|
| ctl | 8/150 (~5.3%) | matching | base rate |
| mp | 0/150 | 2 bursts with growth (bursts 3+5) | containment works; content corrupts |
| servo | 0/150 | n/a | qualitatively immune |

1. **servo immunity is statistically decisive.** If servoshell corrupted at
   ctl's rate, P(0/150) < 0.001. Servoshell does not merely corrupt less — it
   does not corrupt at all under identical maximal pressure. The corruption is
   feather-specific in kind, not degree. The quantitative-amplification theory
   (latent servo race feather merely hits more often) is now heavily disfavored.

2. **mp is containment, not prevention.** mp-mode content processes DO corrupt —
   capture growth with 0xc0000374 confirmed inside content processes — but the
   main process has zero corruption exits in 150 cycles. The browser never dies;
   the corruption cost is a tab. Earlier mp-immunity observations were artifacts
   of low-pressure 18s-round methodology in cold eras.

3. **Corruption venue is content-process scope.** mp content corruption proves
   no main-process-native offender (compositor/net/GL-main) is required. The
   content scope (mozjs script + layout + media + embedding glue) suffices.
   The strong FFI-boundary inference is refuted in its main-process form.

4. **Signature invariant.** 634 capture occurrences of 0xc0000374 all fault at
   the same RtlReAllocateHeap chunk-header decode (rip tail 0x…3619). One
   offender class throughout the entire dig.

## Validation artifact resolution (banked390)

The 8-9s rc=0xC0000421 deaths observed under heap-validation flags are
validation-induced artifacts: with GlobalFlag 0x0, 8/8 rounds alive in both
bare and ctl; with validation on, every round dies at ~9s. Feather-specific
(servoshell tolerates validation). Validation permanently off for feather;
all validation-era bare death data discarded.

## Open items

- mp content-corruption rate quantification needs more capture events (2 so
  far, clustered early — recurrence in hot waves pending).
- Root cause: black-box surface exhausted. Remaining delta between feather
  content embedding and servoshell is the embedding glue + binary linkage.
  White-box dump forensics is the only forward path for root cause.
