# inc-233 — CSSOM crash-priority correction: counter-style and page are parse-absent

## Verdict

The earlier audit recommendation to prioritize an `@counter-style` CSSOM crash
fix is stale for the current fork. Empirical release-build probing does not
reproduce a crash because Servo's stylo build rejects the rule at parse time:

```text
Invalid rule: '@counter-style probe ', @ rule invalid
```

The same probe for `@page` also parses as invalid:

```text
Invalid rule: '@page ', @ rule invalid
```

Consequently the `StyleCssRule::CounterStyle(_) => unreachable!()` and
`StyleCssRule::Page(_) => unreachable!()` CSSOM construction arms are not
reachable through ordinary stylesheet parsing in this configuration. They are
latent hazards if parsing is enabled later, but not active daily-driver crash
paths today.

## Why the audit aged out

Two things changed or were previously misread:

1. stylo's `counter-style` at-rule parser is behind `cfg!(feature = "gecko")`
   in `vendor/stylo/style/stylesheets/rule_parser.rs`; Servo's build does not
   enable that Gecko-only parse path.
2. the fork now has a `CSSGenericRule` wrapper for wrapper-less stylo rule
   variants, so even rules that do reach `CSSRule::new_specific` are generally
   represented rather than panicking.

## Evidence

Probe harness: `/home/ubuntu/wltest/counterstyle.html` and
`/home/ubuntu/wltest/pagerule.html`, loaded through the release build on Xvfb.
Both browser processes remained alive. Neither page entered its PASS state
because the at-rules were dropped as invalid before CSSOM exposure; this is a
feature-absence result, not a crash result.

## Revised priority implication

Do not spend a lane implementing a dedicated `@counter-style` CSSOM panic fix
as a standalone crash fix. The correct feature work, if desired, is larger:
enable/implement counter-style parsing plus the CSSOM rule interface and list
rendering semantics. `@page` similarly belongs to the print feature arc, not
the crash-fix queue.
