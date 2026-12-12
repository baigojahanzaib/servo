/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};
use stylo_dom::ElementState;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::document::Document;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svggraphicselement::SVGGraphicsElement;
use crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGGeometryElementMethods;
use crate::dom::svg::svganimatednumber::SVGAnimatedNumber;
use crate::dom::svg::svgelement::SVGElement;
use html5ever::local_name;
use crate::dom::bindings::root::DomRoot;

#[dom_struct]
pub(crate) struct SVGGeometryElement {
    svggraphicselement: SVGGraphicsElement,
}

impl SVGGeometryElement {
    pub(crate) fn new_inherited(
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGGeometryElement {
        SVGGeometryElement::new_inherited_with_state(
            ElementState::empty(),
            tag_name,
            prefix,
            document,
        )
    }

    pub(crate) fn new_inherited_with_state(
        state: ElementState,
        tag_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGGeometryElement {
        SVGGeometryElement {
            svggraphicselement: SVGGraphicsElement::new_inherited_with_state(
                state, tag_name, prefix, document,
            ),
        }
    }
}

impl VirtualMethods for SVGGeometryElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGGraphicsElement>() as &dyn VirtualMethods)
    }
}

impl SVGGeometryElementMethods<crate::DomTypeHolder> for SVGGeometryElement {
    /// <https://svgwg.org/svg2-draft/>
    fn PathLength(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedNumber> {
        self.upcast::<SVGElement>().animated_number(cx, &local_name!("pathLength"), 0.0)
    }

    /// <https://svgwg.org/specs/paths/#InterfaceSVGPathData>
    fn GetPathData(
        &self,
        cx: &mut js::context::JSContext,
        settings: &crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathDataSettings,
    ) -> Vec<crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathSegment> {
        use crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathSegment;
        use crate::dom::bindings::str::DOMString;
        use crate::dom::svg::pathdata;
        let element = self.upcast::<crate::dom::element::Element>();
        let text = element.get_string_attribute(&local_name!("d"));
        let text: &str = &text.str();
        let (segments, _complete) = pathdata::parse_path_data(text);
        let segments = if settings.normalize {
            pathdata::normalize_segments(&segments)
        } else {
            segments
        };
        let _ = cx;
        segments
            .into_iter()
            .map(|segment| SVGPathSegment {
                type_: DOMString::from(segment.command.to_string()),
                values: segment.values,
            })
            .collect()
    }

    /// <https://svgwg.org/specs/paths/#InterfaceSVGPathData>
    fn SetPathData(
        &self,
        cx: &mut js::context::JSContext,
        path_data: Vec<crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathSegment>,
    ) {
        use crate::dom::bindings::str::DOMString;
        use crate::dom::svg::pathdata;
        let mut valid = Vec::new();
        for segment in &path_data {
            let text: &str = &segment.type_.str();
            let raw: Vec<f64> = segment.values.clone();
            let first_moveto = valid.is_empty() && matches!(text, "M" | "m");
            if valid.is_empty() && !first_moveto {
                break;
            }
            match pathdata::validate_segment(text, &raw) {
                Some(parsed) => valid.push(parsed),
                None => break,
            }
        }
        let element = self.upcast::<crate::dom::element::Element>();
        if valid.is_empty() {
            element.remove_attribute(cx, &html5ever::ns!(), &local_name!("d"));
            return;
        }
        let serialized = pathdata::serialize_path_data(&valid);
        let parsed = element.parse_attribute(
            &html5ever::ns!(),
            &local_name!("d"),
            DOMString::from(serialized),
        );
        element.set_attribute(cx, &local_name!("d"), parsed);
    }
    /// <https://svgwg.org/specs/paths/>
    fn GetTotalLength(&self) -> script_bindings::num::Finite<f32> {
        use script_bindings::num::Finite;
        use crate::dom::svg::pathdata;
        let element = self.upcast::<crate::dom::element::Element>();
        let text = element.get_string_attribute(&local_name!("d"));
        let text: &str = &text.str();
        let (segments, _complete) = pathdata::parse_path_data(text);
        Finite::new(pathdata::evaluate_path(&segments).total_length as f32).unwrap()
    }

    /// <https://svgwg.org/specs/paths/>
    fn GetPointAtLength(
        &self,
        cx: &mut js::context::JSContext,
        distance: script_bindings::num::Finite<f32>,
    ) -> DomRoot<crate::dom::geometry::dompoint::DOMPoint> {
        use crate::dom::svg::pathdata;
        let element = self.upcast::<crate::dom::element::Element>();
        let text = element.get_string_attribute(&local_name!("d"));
        let text: &str = &text.str();
        let (segments, _complete) = pathdata::parse_path_data(text);
        let evaluated = pathdata::evaluate_path(&segments);
        let (x, y) = pathdata::point_at_length(&evaluated, *distance as f64);
        use crate::dom::node::node::NodeTraits;
        let node: &crate::dom::node::Node = element.upcast();
        let window = node.owner_window();
        crate::dom::geometry::dompoint::DOMPoint::new(cx, window.upcast(), x, y, 0.0, 1.0)
    }

    /// <https://svgwg.org/specs/paths/>
    fn GetPathSegmentAtLength(
        &self,
        distance: script_bindings::num::Finite<f32>,
    ) -> Option<crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathSegment> {
        use crate::dom::bindings::codegen::Bindings::SVGGeometryElementBinding::SVGPathSegment;
        use crate::dom::bindings::str::DOMString;
        use crate::dom::svg::pathdata;
        let element = self.upcast::<crate::dom::element::Element>();
        let text = element.get_string_attribute(&local_name!("d"));
        let text: &str = &text.str();
        let (segments, _complete) = pathdata::parse_path_data(text);
        let evaluated = pathdata::evaluate_path(&segments);
        let index = pathdata::segment_index_at_length(&evaluated, *distance as f64)?;
        let segment = &segments[index];
        Some(SVGPathSegment {
            type_: DOMString::from(segment.command.to_string()),
            values: segment.values.clone(),
        })
    }

}
