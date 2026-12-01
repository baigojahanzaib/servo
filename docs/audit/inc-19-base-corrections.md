# Increment 19 — empirical corrections to base tables

Reader note for docs/completeness-audit.md: increments 15-18 (appendices L-correction/N/O/P therein) are empirical corrections — where they contradict the base tables, the appendices win. Key net correction: USB/HID/Serial/WakeLock/Share interfaces EXIST (shells or real); the true absence list is narrower (FS Access, Navigation API, WebCodecs, WebTransport, pointer lock, speech, MIDI, bluetooth, Push, Payment).

Base-table row corrections (measured):
- USB/HID/Serial/NFC: ~~ABSENT~~ → **STUBBED-hostile** — interface objects exist but methods missing entirely (empty WebIDL shells); feature detection passes then throws at call time
- PushManager: ABSENT — confirmed at runtime
- PaymentRequest: ABSENT — confirmed at runtime
