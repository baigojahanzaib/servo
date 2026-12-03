# Increment 254: accessibility activation pointer sequence

## Question

After trusted accessibility clicks were implemented, should Servo also synthesize `mousedown`/`mouseup` around the `click`?

## Browser evidence

The probe select listened for `mousedown`, `mouseup`, and `click`, writing each event's trustedness into visible text.

Chrome direct `AXPress` on the closed select produced:

```text
none mousedown:true mouseup:true click:true
```

Safari direct `AXPress` opened its native menu while the visible log remained:

```text
none
```

Thus there is no cross-browser invariant that assistive-technology activation must expose a full pointer sequence before picker opening.

## Verdict

No engine change now. AccessKit defines `Action::Click` as the equivalent of a single click or tap, not a physical mouse press/release sequence. A trusted `click` is the portable activation semantic and is sufficient for activation behavior such as the select picker.

Synthesizing `mousedown`/`mouseup` without the real input pipeline risks incorrect focus, drag, cancellation, hit-test, and `preventDefault` behavior. Revisit only if a real site compatibility failure depends on those lower-level events.
