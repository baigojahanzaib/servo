# Increment 205 — expand and collapse actions

Nodes with `aria-expanded` now expose the state-appropriate AccessKit action: collapsed nodes
support `Expand`, expanded nodes support `Collapse`, and disabled controls support neither. Because
custom disclosure widgets own their state transitions, both actions are delivered to script as the
control's synthetic click activation rather than the engine mutating `aria-expanded` directly. This
mirrors how assistive technology activation reaches web application behavior while preserving the
application as the source of truth for the resulting state.
