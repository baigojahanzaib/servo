/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://wicg.github.io/ua-client-hints/#navigatoruadata

dictionary NavigatorUABrandVersion {
  DOMString brand = "";
  DOMString version = "";
};

dictionary UADataValues {
  DOMString architecture = "";
  DOMString bitness = "";
  sequence<NavigatorUABrandVersion> brands = [];
  boolean mobile = false;
  DOMString model = "";
  DOMString platform = "";
  DOMString platformVersion = "";
  DOMString uaFullVersion = "";
  boolean wow64 = false;
};

[Exposed=(Window,Worker)]
interface NavigatorUAData {
  // Spec: readonly attribute FrozenArray<NavigatorUABrandVersion> brands;
  // FrozenArray is not supported by the bindings generator; the object is a
  // frozen JS array cached per instance instead.
  readonly attribute any brands;
  readonly attribute boolean mobile;
  readonly attribute DOMString platform;
  Promise<UADataValues> getHighEntropyValues(sequence<DOMString> hints);
};

partial interface Navigator {
  [SameObject] readonly attribute NavigatorUAData userAgentData;
};

partial interface WorkerNavigator {
  [SameObject] readonly attribute NavigatorUAData userAgentData;
};
