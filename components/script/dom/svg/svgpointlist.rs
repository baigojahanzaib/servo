/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGPointListBinding::SVGPointListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::codegen::Bindings::DOMPointBinding::DOMPointMethods;
use crate::dom::geometry::dompoint::DOMPoint;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGPointList>
///
/// A live list of items. Mutation operations throw an IndexSizeError when the
/// index is out of range, except insertItemBefore which appends past the end.
/// Cross-list reparenting of items is not implemented yet: nothing vends
/// shared list instances, so an item cannot currently be in two lists.
#[dom_struct]
pub(crate) struct SVGPointList {
    reflector_: Reflector,
    items: DomRefCell<Vec<Dom<DOMPoint>>>,
    backing_element: Option<Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
    /// The attribute string the current items were parsed from or serialized
    /// into; used to avoid re-parsing on every access.
    synced_source: DomRefCell<Option<script_bindings::str::DOMString>>,
}

impl SVGPointList {
    pub(crate) fn new_inherited() -> SVGPointList {
        SVGPointList {
            reflector_: Reflector::new(),
            items: DomRefCell::new(Vec::new()),
            backing_element: None,
            backing_attribute: None,
            synced_source: DomRefCell::new(None),
        }
    }

    /// Create a list backed by an element attribute (the `points` attribute
    /// of polygon/polyline elements).
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGPointList> {
        let list = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGPointList {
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
            let points = parse_point_values(text);
            {
                let mut items = self.items.borrow_mut();
                let overlap = points.len().min(items.len());
                for i in 0..overlap {
                    items[i].SetX(points[i].0);
                    items[i].SetY(points[i].1);
                }
                items.truncate(points.len());
            }
            let current = self.items.borrow().len();
            if points.len() > current {
                for (x, y) in points[current..].iter() {
                    let item = DOMPoint::new(cx, &global, *x, *y, 0.0, 1.0);
                    self.items.borrow_mut().push(Dom::from_ref(&*item));
                }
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
                parts.push(format!("{} {}", item.X(), item.Y()));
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

/// Parse the points grammar: comma-wsp separated coordinate pairs.
fn parse_point_values(text: &str) -> Vec<(f64, f64)> {
    // A comma before the first coordinate is out of grammar and invalidates
    // the entire list; leading whitespace is fine.
    if text.trim_start().starts_with(',') {
        return Vec::new();
    }
    let mut values = Vec::new();
    for token in text
        .split(|c: char| c.is_whitespace() || c == ',')
        .filter(|s| !s.is_empty())
    {
        if let Ok(value) = token.parse::<f64>() {
            values.push(value);
        } else {
            break;
        }
    }
    values
        .chunks_exact(2)
        .map(|pair| (pair[0], pair[1]))
        .collect()
}

impl SVGPointListMethods<DomTypeHolder> for SVGPointList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__length>
    fn Length(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__numberOfItems>
    fn NumberOfItems(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__clear>
    fn Clear(&self, cx: &mut js::context::JSContext) {
        self.items.borrow_mut().clear();
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__initialize>
    fn Initialize(&self, cx: &mut js::context::JSContext, new_item: &DOMPoint) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        {
            let mut items = self.items.borrow_mut();
            items.clear();
            items.push(Dom::from_ref(new_item));
        }
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__getItem>
    fn GetItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        self.items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item))
            .ok_or(Error::IndexSize(None))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__insertItemBefore>
    fn InsertItemBefore(&self, cx: &mut js::context::JSContext, new_item: &DOMPoint, index: u32) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        {
            let mut items = self.items.borrow_mut();
            let at = (index as usize).min(items.len());
            items.insert(at, Dom::from_ref(new_item));
        }
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__replaceItem>
    fn ReplaceItem(&self, cx: &mut js::context::JSContext, new_item: &DOMPoint, index: u32) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        {
            let mut items = self.items.borrow_mut();
            if index as usize >= items.len() {
                return Err(Error::IndexSize(None));
            }
            items[index as usize] = Dom::from_ref(new_item);
        }
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__removeItem>
    fn RemoveItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        let removed = {
            let mut items = self.items.borrow_mut();
            if index as usize >= items.len() {
                return Err(Error::IndexSize(None));
            }
            items.remove(index as usize)
        };
        self.write_back(cx);
        Ok(DomRoot::from_ref(&*removed))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGPointList__appendItem>
    fn AppendItem(&self, cx: &mut js::context::JSContext, new_item: &DOMPoint) -> Fallible<DomRoot<DOMPoint>> {
        self.sync(cx);
        self.items.borrow_mut().push(Dom::from_ref(new_item));
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    fn IndexedGetter(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<Option<DomRoot<DOMPoint>>> {
        self.sync(cx);
        Ok(self
            .items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item)))
    }

    fn IndexedSetter(&self, cx: &mut js::context::JSContext, index: u32, new_item: &DOMPoint) {
        let _ = self.ReplaceItem(cx, new_item, index);
    }
}
