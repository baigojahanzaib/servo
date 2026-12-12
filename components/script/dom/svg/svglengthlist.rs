/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGLengthListBinding::SVGLengthListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::codegen::Bindings::SVGLengthBinding::SVGLengthMethods;
use crate::dom::svg::svglength::SVGLength;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGLengthList>
///
/// A live list of items. Mutation operations throw an IndexSizeError when the
/// index is out of range, except insertItemBefore which appends past the end.
/// Cross-list reparenting of items is not implemented yet: nothing vends
/// shared list instances, so an item cannot currently be in two lists.
#[dom_struct]
pub(crate) struct SVGLengthList {
    reflector_: Reflector,
    items: DomRefCell<Vec<Dom<SVGLength>>>,
    backing_element: Option<Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
    synced_source: DomRefCell<Option<script_bindings::str::DOMString>>,
}

impl SVGLengthList {
    pub(crate) fn new_inherited() -> SVGLengthList {
        SVGLengthList {
            reflector_: Reflector::new(),
            items: DomRefCell::new(Vec::new()),
            backing_element: None,
            backing_attribute: None,
            synced_source: DomRefCell::new(None),
        }
    }

    /// Create a list backed by an element attribute, per SVG2 reflection of
    /// list-valued content attributes.
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<Self> {
        let list = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(Self {
                reflector_: Reflector::new(),
                items: DomRefCell::new(Vec::new()),
                backing_element: Some(Dom::from_ref(element)),
                backing_attribute: Some(attribute),
                synced_source: DomRefCell::new(None),
            }),
            global,
            None,
        );
        list.sync(cx);
        list
    }

    pub(crate) fn sync(&self, cx: &mut js::context::JSContext) {
        use crate::dom::bindings::reflector::DomGlobal;
        let global = self.global();
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            if let Some(synced) = self.synced_source.borrow().as_ref() {
                if synced.str() == text {
                    return;
                }
            }
            let tokens: Vec<&str> = text
                .split(|c: char| c.is_whitespace() || c == ',')
                .filter(|s| !s.is_empty())
                .collect();
            {
                let mut items = self.items.borrow_mut();
                let overlap = tokens.len().min(items.len());
                let mut valid_overlap = overlap;
                for i in 0..overlap {
                    if items[i]
                        .SetValueAsString(cx, script_bindings::str::DOMString::from(tokens[i]))
                        .is_err()
                    {
                        valid_overlap = i;
                        break;
                    }
                }
                items.truncate(valid_overlap.min(tokens.len()));
                if valid_overlap < overlap {
                    // A token mid-list failed to parse: the list ends there.
                    items.truncate(valid_overlap);
                    *self.synced_source.borrow_mut() = Some(script_bindings::str::DOMString::from(text));
                    return;
                }
            }
            let current = self.items.borrow().len();
            if tokens.len() > current {
                let mut fresh = Vec::new();
                let mut failed = false;
                for token in tokens[current..].iter() {
                    let item = SVGLength::new(cx, &global);
                    if item
                        .SetValueAsString(cx, script_bindings::str::DOMString::from(*token))
                        .is_err()
                    {
                        failed = true;
                        break;
                    }
                    fresh.push(item);
                }
                for item in fresh {
                    self.items.borrow_mut().push(Dom::from_ref(&*item));
                }
                let _ = failed;
            }
            *self.synced_source.borrow_mut() = Some(script_bindings::str::DOMString::from(text));
        }
    }

    /// Serialize the current items and write the attribute back through the
    /// element's own attribute parsing.
    fn write_back(&self, cx: &mut js::context::JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let mut parts = Vec::new();
            for item in self.items.borrow().iter() {
                parts.push(serialize_length(item));
            }
            let serialized = parts.join(" ");
            *self.synced_source.borrow_mut() =
                Some(script_bindings::str::DOMString::from(serialized.clone()));
            let parsed = element.parse_attribute(
                &html5ever::ns!(),
                attribute,
                script_bindings::str::DOMString::from(serialized),
            );
            element.set_attribute(cx, attribute, parsed);
        }
    }

}

impl SVGLengthListMethods<DomTypeHolder> for SVGLengthList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__length>
    fn Length(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__numberOfItems>
    fn NumberOfItems(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__clear>
    fn Clear(&self, cx: &mut js::context::JSContext) {
        self.items.borrow_mut().clear();
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__initialize>
    fn Initialize(&self, cx: &mut js::context::JSContext, new_item: &SVGLength) -> Fallible<DomRoot<SVGLength>> {
        let mut items = self.items.borrow_mut();
        items.clear();
        items.push(Dom::from_ref(new_item));
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__getItem>
    fn GetItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<SVGLength>> {
        self.sync(cx);
        self.items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item))
            .ok_or(Error::IndexSize(None))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__insertItemBefore>
    fn InsertItemBefore(&self, cx: &mut js::context::JSContext, new_item: &SVGLength, index: u32) -> Fallible<DomRoot<SVGLength>> {
        let mut items = self.items.borrow_mut();
        let at = (index as usize).min(items.len());
        items.insert(at, Dom::from_ref(new_item));
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__replaceItem>
    fn ReplaceItem(&self, cx: &mut js::context::JSContext, new_item: &SVGLength, index: u32) -> Fallible<DomRoot<SVGLength>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        items[index as usize] = Dom::from_ref(new_item);
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__removeItem>
    fn RemoveItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<SVGLength>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        let removed = items.remove(index as usize);
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(&*removed))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGLengthList__appendItem>
    fn AppendItem(&self, cx: &mut js::context::JSContext, new_item: &SVGLength) -> Fallible<DomRoot<SVGLength>> {
        self.items.borrow_mut().push(Dom::from_ref(new_item));
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    fn IndexedGetter(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<Option<DomRoot<SVGLength>>> {
        self.sync(cx);
        Ok(self
            .items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item)))
    }

    fn IndexedSetter(&self, cx: &mut js::context::JSContext, index: u32, new_item: &SVGLength) {
        let _ = self.ReplaceItem(cx, new_item, index);
    }
}

/// Parse a whitespace/comma-separated list of lengths per the SVG length
/// grammar. Invalid tokens terminate parsing, matching the attribute's
/// lacuna behavior for trailing garbage.
fn parse_length_list(
    cx: &mut js::context::JSContext,
    global: &crate::dom::globalscope::GlobalScope,
    text: &str,
) -> Vec<DomRoot<SVGLength>> {
    let mut items = Vec::new();
    for token in text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
    {
        let item = SVGLength::new(cx, global);
        if item
            .SetValueAsString(cx, script_bindings::str::DOMString::from(token))
            .is_err()
        {
            break;
        }
        items.push(item);
    }
    items
}

fn serialize_length(item: &SVGLength) -> String {
    item.GetValueAsString().map(|s| s.str().to_string()).unwrap_or_else(|_| String::new())
}
