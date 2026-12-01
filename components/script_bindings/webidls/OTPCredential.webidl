/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://wicg.github.io/web-otp/#OTPCredential
[Pref="dom_credential_management_enabled", Exposed=Window, SecureContext]
interface OTPCredential : Credential {
};
