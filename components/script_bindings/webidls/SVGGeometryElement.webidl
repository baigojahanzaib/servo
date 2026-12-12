/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// https://svgwg.org/svg2-draft/types.html#InterfaceSVGGeometryElement
[Exposed=Window, Abstract]
interface SVGGeometryElement : SVGGraphicsElement {
  [SameObject] readonly attribute SVGAnimatedNumber pathLength;

  //boolean isPointInFill(optional DOMPointInit point = {});
  //boolean isPointInStroke(optional DOMPointInit point = {});
  float getTotalLength();
  [NewObject] DOMPoint getPointAtLength(float distance);
  SVGPathSegment? getPathSegmentAtLength(float distance);
  sequence<SVGPathSegment> getPathData(optional SVGPathDataSettings settings = {});
  undefined setPathData(sequence<SVGPathSegment> pathData);
};

dictionary SVGPathDataSettings {
  boolean normalize = false;
};

dictionary SVGPathSegment {
  DOMString type = "";
  sequence<unrestricted double> values = [];
};
