/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::rc::Rc;

use dom_struct::dom_struct;
use html5ever::{LocalName, Prefix};
use js::rust::HandleObject;
use stylo_dom::ElementState;

use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::root::DomRoot;
use crate::dom::document::Document;
use crate::dom::node::Node;
use crate::dom::node::virtualmethods::VirtualMethods;
use crate::dom::svg::svgelement::SVGElement;
use crate::dom::svg::svganimatedstring::SVGAnimatedString;
use html5ever::local_name;
use crate::dom::bindings::codegen::Bindings::SVGScriptElementBinding::SVGScriptElementMethods;

#[dom_struct]
pub(crate) struct SVGScriptElement {
    svgelement: SVGElement,
}

impl SVGScriptElement {
    fn new_inherited(
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
    ) -> SVGScriptElement {
        SVGScriptElement {
            svgelement: SVGElement::new_inherited_with_state(
                ElementState::empty(),
                local_name,
                prefix,
                document,
            ),
        }
    }

    pub(crate) fn new(
        cx: &mut js::context::JSContext,
        local_name: LocalName,
        prefix: Option<Prefix>,
        document: &Document,
        proto: Option<HandleObject>,
    ) -> DomRoot<SVGScriptElement> {
        Node::reflect_weak_referenceable_node_with_proto(
            cx,
            Rc::new(SVGScriptElement::new_inherited(local_name, prefix, document)),
            document,
            proto,
        )
    }
}

impl VirtualMethods for SVGScriptElement {
    fn super_type(&self) -> Option<&dyn VirtualMethods> {
        Some(self.upcast::<SVGElement>() as &dyn VirtualMethods)
    }
}

impl SVGScriptElementMethods<crate::DomTypeHolder> for SVGScriptElement {

    /// <https://svgwg.org/svg2-draft/linking.html#InterfaceSVGURIReference>
    fn Href(&self, cx: &mut js::context::JSContext) -> DomRoot<SVGAnimatedString> {
        self.upcast::<SVGElement>()
            .animated_string(cx, &local_name!("href"))
    }
}
