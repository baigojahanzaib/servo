# Increment 214 — serial/usb/hid are empty-object stubs: feature-detection hazard

## Empirical
`navigator.serial`, `navigator.usb`, `navigator.hid` objects all EXIST — but
every method is undefined: requestPort/getPorts/requestDevice/getDevices, all of
them. Calling any produces TypeError (not a function), not a promise rejection.

## Why this is worse than absent
The standard feature-detection pattern on hardware sites is `'usb' in navigator`
or `if (navigator.serial)`. These stubs PASS that detection and then crash the
app's code path — e.g. WebSerial/WebUSB flashing tools (Arduino/esphome-class)
detect support, call requestPort, and die with an opaque TypeError instead of
showing their unsupported-browser fallback. An ABSENT object produces the correct
fallback UX. The mismatch is in the webidl layer: the interfaces ship (behind
SecureContext) but no methods were ever implemented.

## Recommendation
Either gate the objects behind a pref default-off (honest absence → correct
fallbacks) or implement the methods as honest rejections (NotSupportedError).
The first is a few lines; the backends themselves are upstream-scale/hardware
and correctly out of scope. Small incremental win for hardware-tooling sites,
which are a developer-heavy demographic for this browser.
