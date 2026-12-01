/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// Internal servo fallback interface for CSS rule types that are parsed by
// stylo but have no dedicated CSSOM wrapper yet (counter-style, position-try,
// view-transition, ...). Exposing a faithful generic rule (correct type and
// cssText) is strictly better than panicking the script thread when a page
// iterates cssRules. Not part of any standard.
[Exposed=Window]
interface CSSGenericRule : CSSRule {
};
