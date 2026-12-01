/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://fedidcg.github.io/FedCM/#browser-api-identity-credential-interface
[Pref="dom_credential_management_enabled", Exposed=Window, SecureContext]
interface IdentityCredential : Credential {
};
