/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
// https://svgwg.org/svg2-draft/filters.html
[Exposed=Window]
interface SVGFilterElement : SVGElement {
  const unsigned short SVG_FILTER_UNIT_UNKNOWN = 0;
  const unsigned short SVG_FILTER_UNIT_USERSPACEONUSE = 1;
  const unsigned short SVG_FILTER_UNIT_OBJECTBOUNDINGBOX = 2;
  const unsigned short SVG_UNIT_TYPE_UNKNOWN = 0;
  const unsigned short SVG_UNIT_TYPE_USERSPACEONUSE = 1;
  const unsigned short SVG_UNIT_TYPE_OBJECTBOUNDINGBOX = 2;
  [SameObject] readonly attribute SVGAnimatedLength x;
  [SameObject] readonly attribute SVGAnimatedLength y;
  [SameObject] readonly attribute SVGAnimatedLength width;
  [SameObject] readonly attribute SVGAnimatedLength height;
  [SameObject] readonly attribute SVGAnimatedEnumeration filterUnits;
  [SameObject] readonly attribute SVGAnimatedEnumeration primitiveUnits;
};
