# Audit increment 160 — WebAuthn/passkeys scoping: pure stubs, architectural-tier

## Finding

`CredentialsContainer` is a pure stub: `create()`/`get()`/`store()`/
`preventSilentAccess()` all unconditionally reject with `NotSupportedError`
(credentialscontainer.rs — 141 lines total). The webidl surface exists
(PublicKeyCredential, PasswordCredential, FederatedCredential, OTPCredential,
IdentityCredential) but no implementation exists behind any of it.

## Size estimate — architectural, multi-layer

Real passkey support requires:
1. **WebAuthn request marshalling** — RP options parsing, attestation/assertion
   object construction, CBOR encoding (lane-scale-medium in isolation)
2. **Platform authenticator bridge** — the hard part. Options:
   - *Hardware keys*: CTAP2 over USB HID via libfido2 — OS-permission-heavy,
     hardware-dependent, irrelevant for most users
   - *Software platform authenticator*: implement CTAP2 in-process with
     credential storage in the OS keychain — this is what a password-manager-
     class browser actually wants, but it is a cryptographic subsystem
     (ES256/EdDSA, attestation trust stores, user-verification UX) —
     multi-week arc minimum
3. **Shell UX** — passkey creation/ceremony prompts, per-RP credential
   selection — embedder-cooperative, feather-side work

## Recommendation

**Defer, but note the exception**: WebAuthn matters for daily-driver use
specifically on passkey-only signup flows, which remain rare — every major
site still offers password or OAuth fallback, both of which work in feather
today (password manager shipped feather#706-era). The honest priority call:
this is the largest P2 stub but the least blocking — defer until a concrete
site class requires it OR the password-manager arc naturally extends into
passkey storage (the shell already has credential-storage infrastructure,
making the marginal cost lower later).

**PasswordCredential/`store()`** is a cheaper carve-out if credential-
management interop ever matters: `store()` could round-trip into feather's
existing password store — lane-scale-small — but has near-zero real-world
usage (the API never achieved adoption).
