/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;
use script_bindings::str::DOMString;

use crate::dom::bindings::codegen::Bindings::SVGStringListBinding::SVGStringListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};


/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGStringList>
///
/// A live list of items. Mutation operations throw an IndexSizeError when the
/// index is out of range, except insertItemBefore which appends past the end.
/// Cross-list reparenting of items is not implemented yet: nothing vends
/// shared list instances, so an item cannot currently be in two lists.
#[dom_struct]
pub(crate) struct SVGStringList {
    reflector_: Reflector,
    items: DomRefCell<Vec<DOMString>>,
}

impl SVGStringList {
    pub(crate) fn new_inherited() -> SVGStringList {
        SVGStringList {
            reflector_: Reflector::new(),
            items: DomRefCell::new(Vec::new()),
        }
    }
}

impl SVGStringListMethods<DomTypeHolder> for SVGStringList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__length>
    fn Length(&self) -> u32 {
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__numberOfItems>
    fn NumberOfItems(&self) -> u32 {
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__clear>
    fn Clear(&self) {
        self.items.borrow_mut().clear();
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__initialize>
    fn Initialize(&self, new_item: DOMString) -> Fallible<DOMString> {
        let mut items = self.items.borrow_mut();
        items.clear();
        items.push(new_item.clone());
        drop(items);
        Ok(new_item)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__getItem>
    fn GetItem(&self, index: u32) -> Fallible<DOMString> {
        self.items
            .borrow()
            .get(index as usize)
            .map(|item| item.clone())
            .ok_or(Error::IndexSize(None))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__insertItemBefore>
    fn InsertItemBefore(&self, new_item: DOMString, index: u32) -> Fallible<DOMString> {
        let mut items = self.items.borrow_mut();
        let at = (index as usize).min(items.len());
        items.insert(at, new_item.clone());
        drop(items);
        Ok(new_item)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__replaceItem>
    fn ReplaceItem(&self, new_item: DOMString, index: u32) -> Fallible<DOMString> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        items[index as usize] = new_item.clone();
        drop(items);
        Ok(new_item)
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__removeItem>
    fn RemoveItem(&self, index: u32) -> Fallible<DOMString> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        Ok(items.remove(index as usize))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGStringList__appendItem>
    fn AppendItem(&self, new_item: DOMString) -> Fallible<DOMString> {
        self.items.borrow_mut().push(new_item.clone());
        Ok(new_item)
    }

    fn IndexedGetter(&self, index: u32) -> Fallible<Option<DOMString>> {
        Ok(self.items.borrow().get(index as usize).map(|item| item.clone()))
    }

    fn IndexedSetter(&self, index: u32, new_item: DOMString) {
        let _ = self.ReplaceItem(new_item, index);
    }
}
