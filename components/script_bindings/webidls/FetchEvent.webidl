/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/ServiceWorker/#fetch-event-section

[Exposed=ServiceWorker,
 Pref="dom_serviceworker_enabled"]
interface FetchEvent : ExtendableEvent {
  [Throws] constructor(DOMString type, optional FetchEventInit eventInitDict = {});
  [SameObject] readonly attribute Request request;
  readonly attribute DOMString clientId;
  readonly attribute DOMString resultingClientId;
  readonly attribute boolean isReload;
  // Promise-typed argument not expressible in current codegen; see
  // ExtendableEvent.waitUntil for the same pattern.
  [Throws] undefined respondWith(/*Promise<Response>*/ any r);
};

dictionary FetchEventInit : ExtendableEventInit {
  required Request request;
  DOMString clientId = "";
  DOMString resultingClientId = "";
  boolean isReload = false;
};
