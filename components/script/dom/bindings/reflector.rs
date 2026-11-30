/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use script_bindings::reflector::DomGlobalGeneric;
use script_bindings::root::DomRoot;

use crate::DomTypeHolder;
use crate::dom::types::GlobalScope;

pub(crate) trait DomGlobal {
    /// Returns the [relevant global] in the same realm as the callee object.
    /// Will enter the realm of the global to ensure the global is only
    /// accessed from the correct realm.
    ///
    /// [relevant global]: https://html.spec.whatwg.org/multipage/#concept-relevant-global
    fn global(&self) -> DomRoot<GlobalScope>;
}

impl<T: DomGlobalGeneric<DomTypeHolder>> DomGlobal for T {
    #[expect(unsafe_code)]
    fn global(&self) -> DomRoot<GlobalScope> {
        if self.reflector().get_jsobject().is_null() {
            let proto_id = self.reflector().proto_id();
            use crate::dom::node::Node;
            use script_bindings::conversions::IDLInterface;
            use script_bindings::inheritance::Castable;
            assert!(
                proto_id >= Node::PROTO_FIRST && proto_id <= Node::PROTO_LAST,
                "DomGlobal::global() called on unwrapped non-Node (proto_id={proto_id})"
            );
            let node = unsafe { &*(self.reflector() as *const _ as *const Node) };
            return DomRoot::from_ref(node.owner_doc().window().upcast::<GlobalScope>());
        }
        <Self as DomGlobalGeneric<DomTypeHolder>>::global_from_reflector(self)
    }
}
