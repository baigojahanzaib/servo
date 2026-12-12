/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{local_name, LocalName, Prefix};
use js::rust::HandleObject;

use crate::dom::bindings::codegen::Bindings::SVGClipPathElementBinding::SVGClipPathElementMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedenumeration::SVGAnimatedEnumeration;

#[dom_struct]
pub(crate) struct SVGClipPathElement {
    svgelement: SVGElement,
}

impl SVGClipPathElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGClipPathElement {
        SVGClipPathElement {
            svgelement: SVGElement::new_inherited(local_name, prefix, document),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGClipPathElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGClipPathElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGClipPathElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGClipPathElementMethods<crate::DomTypeHolder> for SVGClipPathElement {
    /// <https://svgwg.org/svg2-draft/masking.html#InterfaceSVGClipPathElement>
    fn ClipPathUnits(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedEnumeration> {
        self.upcast::<SVGElement>().animated_enumeration(cx, &local_name!("clipPathUnits"), &[(1, "userSpaceOnUse"), (2, "objectBoundingBox")], 1)
    }
}
