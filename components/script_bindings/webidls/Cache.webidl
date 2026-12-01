/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/ServiceWorker/#cache
[Pref="dom_serviceworker_enabled", SecureContext, Exposed=(Window,Worker)]
interface Cache {
  // [NewObject] Promise<FrozenArray<Request>> keys(optional RequestInfo request, optional CacheQueryOptions options = {});
  // Workaround until FrozenArray get implemented.
  [NewObject] Promise<sequence<Request>> keys(optional RequestInfo request, optional CacheQueryOptions options = {});
  [NewObject] Promise<any> match(optional RequestInfo request, optional CacheQueryOptions options = {});
  [NewObject] Promise<undefined> put(optional RequestInfo request, optional Response response);
  [NewObject] Promise<boolean> delete(optional RequestInfo request, optional CacheQueryOptions options = {});
  [NewObject] Promise<undefined> add(optional RequestInfo request);
  [NewObject] Promise<undefined> addAll(optional sequence<RequestInfo> requests);
};

dictionary CacheQueryOptions {
  boolean ignoreSearch = false;
  boolean ignoreMethod = false;
  boolean ignoreVary = false;
};
