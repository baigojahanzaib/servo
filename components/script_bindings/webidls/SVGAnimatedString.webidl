/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://svgwg.org/svg2-draft/types.html#InterfaceSVGAnimatedString
// Surface-parity implementation — Google's sign-in scripts reference
// SVGAnimatedString (uncaught "SVGAnimatedString is not defined" observed on
// accounts.google.com). Elements don't yet vend live instances.
[Exposed=Window]
interface SVGAnimatedString {
  attribute DOMString baseVal;
  readonly attribute DOMString animVal;
};
