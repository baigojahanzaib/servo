# Audit increment 76 — usb/hid/serial empty shells are INTENTIONAL anti-fraud surface, not hostile stubs (corrects Appendix O)

Linux lane, 2026-12-02. Dig into the Appendix O verdict classing navigator.usb/hid/serial as "STUBBED-hostile — should either implement or hide."

## Verdict: INTENTIONAL and correct — no code change warranted; audit verdict corrected

Direct read of `components/script/dom/usb.rs`, `hid.rs`, `serial.rs` shows the shells carry an explicit design comment:

> "Empty device-object surface — Chrome defines navigator.usb on every navigator; its presence is probed by sign-in/anti-fraud scripts. No hardware backend exists, so the object intentionally exposes nothing."

They were added in #251 ("sign-in surface 4") as part of the anti-fraud/bot-fingerprint arc — a deliberate response to a measured real-world behavior: sign-in flows (google-class) probe `navigator.usb`/`hid` **existence** as a humanness signal, and absence of the property contributes to bot classification.

## Why neither Appendix O remedy applies

- **Hide the interfaces**: re-breaks the exact anti-fraud probing the shells exist to satisfy — bot-detection scripts treat missing `navigator.usb` as a headless/automation signal since Chrome ships it on every desktop navigator. This would be a regression against the sign-in surface work.
- **Implement the methods**: WebUSB/WebHID/WebSerial require a hardware-access backend stack (permission prompts, device enumeration, USB/HID/serial I/O) — architectural-scale, and the sites that genuinely use hardware access (firmware updaters, hardware pairing — a tiny niche) are lost either way since no backend exists.

## The honest cost accounting

The tradeoff is real but small: sites that feature-detect `if (navigator.usb)` then immediately call `getDevices()` will throw at call time. That pattern indicates genuine hardware-use intent, and those sites cannot work regardless — no hardware backend exists. Meanwhile the much larger class (sign-in anti-fraud presence probing) passes. The shell is the correct optimization for daily-driver use.

**Corrected verdict class**: `usb`/`hid`/`serial` shift from STUBBED-hostile to **INTENTIONAL-SHELL (correct as-is)**. The accurate absence list from the master inventory is unchanged — these were never daily-driver gaps.

## Symptom index

- symptom: `navigator.usb.getDevices is not a function` → expected; the object is an intentional presence-only shell for anti-fraud compatibility. Genuine hardware-access sites are unsupported by design (no backend); do not "fix" by removing the shells.
