/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/webauthn/#iface-pkcredential
// Surface-parity subset: the interface and its static probes must exist —
// Google's sign-in page calls these when deciding whether to offer passkey
// sign-in, and their absence is an obvious non-Chrome fingerprint.
[Pref="dom_credential_management_enabled", Exposed=Window, SecureContext]
interface PublicKeyCredential : Credential {
  static Promise<boolean> isUserVerifyingPlatformAuthenticatorAvailable();
};
