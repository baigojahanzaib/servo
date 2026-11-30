/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://w3c.github.io/web-locks/

enum LockMode { "exclusive", "shared" };

dictionary LockOptions {
  LockMode mode = "exclusive";
  boolean ifAvailable = false;
  boolean steal = false;
  AbortSignal signal;
};

dictionary LockInfo {
  DOMString name;
  LockMode mode;
  DOMString clientId;
};

dictionary LockManagerSnapshot {
  sequence<LockInfo> held;
  sequence<LockInfo> pending;
};

callback LockGrantedCallback = Promise<any> (Lock? lock);

[Exposed=(Window,Worker), Pref="dom_weblocks_enabled"]
interface Lock {
  readonly attribute DOMString name;
  readonly attribute LockMode mode;
};

[Exposed=(Window,Worker), Pref="dom_weblocks_enabled"]
interface LockManager {
  [Throws] Promise<any> request(DOMString name, LockGrantedCallback callback);
  [Throws] Promise<any> request(DOMString name, optional LockOptions options, LockGrantedCallback callback);
  [Throws] Promise<LockManagerSnapshot> query();
};

partial interface Navigator {
  [SameObject] readonly attribute LockManager locks;
};

partial interface WorkerNavigator {
  [SameObject] readonly attribute LockManager locks;
};
