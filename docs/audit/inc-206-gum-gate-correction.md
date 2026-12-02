# Increment 206 — correction fold-in: inc-190 gate-timing speculation was wrong

## Correction

inc-190 speculated a feather shim gate-timing bug: that the mediaDevices shim
(injected when `navigator.mediaDevices` is absent) might miss a window where the
native implementation exists. Incorrect — simpler and fully consistent explanation:

`mediaDevices` is gated on BOTH SecureContext AND `dom_webrtc_enabled`
(MediaDevices.webidl). feather ships webrtc pref-off (gstreamer backend panic —
datachannel.rs type-registration conflict), so no native implementation EVER
exists at runtime, and the shim's `if (!navigator.mediaDevices)` gate always
applies. There is no timing window because there is no native object to race.

The remaining true statements from inc-190 (unchanged):
- servo-side getUserMedia was spec-violating (resolved zero-track streams instead
  of rejecting) — fixed in #614 with proper NotFoundError rejection.
- The fix is latent until the gstreamer webrtc backend survives create-data-channel;
  end-to-end verification is hardware/backend-blocked, not shim-blocked.

No action items — record correction only.
