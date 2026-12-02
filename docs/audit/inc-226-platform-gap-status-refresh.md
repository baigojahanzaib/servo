# Increment 226 — platform/shell gap status refresh

The master gap-analysis prose is older than several merged shell increments. Current factual status:

- Password manager: **implemented** in Feather; macOS uses the user keychain when writable, with
  migration and chmod-600 plaintext fallback (feather#750).
- Form autofill: **implemented** in Feather, including macOS keychain-backed profile storage
  (feather#751).
- Phishing/malware protection: **implemented** as a privacy-preserving URLhaus host blocklist with
  interstitials; long-running processes now refresh the list (feather#754).
- Reader mode: **implemented** in Feather.
- Media keys / Now Playing: **implemented on macOS** through MediaPlayer and existing engine media
  actions (feather#753); Linux already has the MPRIS bridge.
- Notification click-to-focus and close reporting: **implemented** for Feather's supported native and
  fallback-toast paths (servo#644/servo#654, feather#747/#749).

This does not close the deeper architectural gaps: persistent service-worker notification actions,
extension APIs, sync, printing, sandboxing/site isolation, spellcheck, real VoiceOver validation, and
select/listbox accessibility restructuring remain open.
