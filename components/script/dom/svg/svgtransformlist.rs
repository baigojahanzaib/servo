/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::Reflector;
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::SVGTransformListBinding::SVGTransformListMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::error::{Error, Fallible};
use euclid::default::Transform3D;

use crate::dom::bindings::codegen::Bindings::SVGTransformBinding::SVGTransformMethods;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::geometry::dommatrixreadonly::DOMMatrixReadOnly;
use crate::dom::bindings::codegen::Bindings::DOMMatrixReadOnlyBinding::DOMMatrixReadOnlyMethods;
use crate::dom::svg::svgtransform::SVGTransform;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGTransformList>
///
/// A live list of items. Mutation operations throw an IndexSizeError when the
/// index is out of range, except insertItemBefore which appends past the end.
/// Cross-list reparenting of items is not implemented yet: nothing vends
/// shared list instances, so an item cannot currently be in two lists.
#[dom_struct]
pub(crate) struct SVGTransformList {
    reflector_: Reflector,
    items: DomRefCell<Vec<Dom<SVGTransform>>>,
    backing_element: Option<Dom<crate::dom::element::Element>>,
    #[no_trace]
    backing_attribute: Option<html5ever::LocalName>,
    /// The attribute string the current items were parsed from or serialized
    /// to; reparsing happens only when the attribute diverges, so item object
    /// identity is stable across reads.
    synced_source: DomRefCell<Option<script_bindings::str::DOMString>>,
}

impl SVGTransformList {
    pub(crate) fn new_inherited() -> SVGTransformList {
        SVGTransformList {
            reflector_: Reflector::new(),
            items: DomRefCell::new(Vec::new()),
            backing_element: None,
            backing_attribute: None,
            synced_source: DomRefCell::new(None),
        }
    }

    /// Create a transform list backed by an element attribute, per SVG2
    /// reflection of the transform presentation attribute.
    pub(crate) fn new_backed(
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
        element: &crate::dom::element::Element,
        attribute: html5ever::LocalName,
    ) -> DomRoot<SVGTransformList> {
        let list = script_bindings::reflector::reflect_dom_object_with_proto(
            cx,
            Box::new(SVGTransformList {
                reflector_: Reflector::new(),
                items: DomRefCell::new(Vec::new()),
                backing_element: Some(script_bindings::root::Dom::from_ref(element)),
                backing_attribute: Some(attribute),
                synced_source: DomRefCell::new(None),
            }),
            global,
            None,
        );
        list.sync_from_attribute(cx, global);
        list
    }

    fn sync(&self, cx: &mut js::context::JSContext) {
        use crate::dom::bindings::reflector::DomGlobal;
        let global = self.global();
        self.sync_from_attribute(cx, &global);
    }

    /// Reparse the backing attribute when it has diverged from the items.
    pub(crate) fn sync_from_attribute(
        &self,
        cx: &mut js::context::JSContext,
        global: &crate::dom::globalscope::GlobalScope,
    ) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let text = element.get_string_attribute(attribute);
            let text: &str = &text.str();
            if let Some(synced) = self.synced_source.borrow().as_ref() {
                if synced.str() == text {
                    return;
                }
            }
            let entries = parse_transform_entries(text);
            {
                let mut items = self.items.borrow_mut();
                let overlap = entries.len().min(items.len());
                for i in 0..overlap {
                    apply_parsed_transform(&items[i], &entries[i]);
                }
                items.truncate(entries.len());
            }
            let current = self.items.borrow().len();
            if entries.len() > current {
                for entry in entries[current..].iter() {
                    let item = SVGTransform::new(cx, global);
                    apply_parsed_transform(&item, entry);
                    self.items
                        .borrow_mut()
                        .push(script_bindings::root::Dom::from_ref(&*item));
                }
            }
            *self.synced_source.borrow_mut() = Some(script_bindings::str::DOMString::from(text));
        }
    }

    fn is_backed(&self) -> bool {
        self.backing_element.is_some()
    }

    /// Serialize the current items per the transform-list grammar and write
    /// the attribute back through the element's own attribute parsing.
    fn write_back(&self, cx: &mut js::context::JSContext) {
        if let (Some(element), Some(attribute)) = (&self.backing_element, &self.backing_attribute) {
            let mut parts = Vec::new();
            for item in self.items.borrow().iter() {
                parts.push(serialize_transform(item));
            }
            let serialized = parts.join(" ");
            *self.synced_source.borrow_mut() = Some(script_bindings::str::DOMString::from(serialized.clone()));
            let parsed = element.parse_attribute(
                &html5ever::ns!(),
                attribute,
                script_bindings::str::DOMString::from(serialized),
            );
            element.set_attribute(cx, attribute, parsed);
        }
    }
}

fn matrix_coefficients(item: &SVGTransform) -> [f64; 6] {
    let matrix = item.Matrix();
    let matrix = matrix.upcast::<DOMMatrixReadOnly>();
    [
        matrix.M11(),
        matrix.M12(),
        matrix.M21(),
        matrix.M22(),
        matrix.M41(),
        matrix.M42(),
    ]
}

/// Serialize one transform per the SVG transform-list grammar. Rotation,
/// skew and matrix-valued items serialize in matrix form: the composed
/// matrix is always semantically correct, while rotation centers are not
/// recoverable from the composed coefficients.
fn serialize_transform(item: &SVGTransform) -> String {
    let [a, b, c, d, e, f] = matrix_coefficients(item);
    match item.Type() {
        2 => format!("translate({} {})", e, f),
        3 => format!("scale({} {})", a, d),
        _ => format!("matrix({} {} {} {} {} {})", a, b, c, d, e, f),
    }
}

/// Parse the SVG transform-list grammar into transform objects. Invalid input
/// yields the empty list, matching the lacuna behavior of the attribute.
struct ParsedTransform {
    name: String,
    args: Vec<f32>,
}

fn parse_transform_entries(text: &str) -> Vec<ParsedTransform> {
    // Transform lists are atomic: any malformed content invalidates the
    // entire attribute value, yielding an empty list.
    let mut entries = Vec::new();
    let bytes = text.as_bytes();
    let mut pos = 0;
    let mut failed = false;
    loop {
        while pos < bytes.len() && ((bytes[pos] as char).is_whitespace()) {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        if bytes[pos] == b',' {
            // A comma is only valid directly before another transform
            // function; anything else is malformed.
            failed = true;
            break;
        }
        let start = pos;
        while pos < bytes.len() && (bytes[pos] as char).is_ascii_alphabetic() {
            pos += 1;
        }
        let name = &text[start..pos];
        while pos < bytes.len() && (bytes[pos] as char).is_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'(' {
            failed = true;
            break;
        }
        pos += 1;
        let args_start = pos;
        while pos < bytes.len() && bytes[pos] != b')' {
            pos += 1;
        }
        if pos >= bytes.len() {
            failed = true;
            break;
        }
        let arg_text = &text[args_start..pos];
        let mut args = Vec::new();
        let mut args_ok = true;
        for token in arg_text
            .split(|ch: char| ch.is_whitespace() || ch == ',')
            .filter(|s| !s.is_empty())
        {
            match token.parse::<f32>() {
                Ok(v) => args.push(v),
                Err(_) => {
                    args_ok = false;
                    break;
                },
            }
        }
        pos += 1;
        if !args_ok {
            failed = true;
            break;
        }
        let valid = match name {
            "matrix" => args.len() == 6,
            "translate" => !args.is_empty() && args.len() <= 2,
            "scale" => !args.is_empty() && args.len() <= 2,
            "rotate" => !args.is_empty() && args.len() <= 3,
            "skewX" | "skewY" => args.len() == 1,
            _ => false,
        };
        if !valid {
            failed = true;
            break;
        }
        entries.push(ParsedTransform {
            name: name.to_string(),
            args,
        });
        // After a transform function, only whitespace, a comma followed by
        // another function, or the end of input may follow.
        let mut lookahead = pos;
        while lookahead < bytes.len() && (bytes[lookahead] as char).is_whitespace() {
            lookahead += 1;
        }
        if lookahead < bytes.len() && bytes[lookahead] == b',' {
            lookahead += 1;
            while lookahead < bytes.len() && (bytes[lookahead] as char).is_whitespace() {
                lookahead += 1;
            }
            if lookahead >= bytes.len() || !(bytes[lookahead] as char).is_ascii_alphabetic() {
                failed = true;
                break;
            }
            pos = lookahead;
        }
    }
    if failed {
        return Vec::new();
    }
    entries
}

fn apply_parsed_transform(item: &SVGTransform, entry: &ParsedTransform) {
    let finite = |v: f32| script_bindings::num::Finite::new(v).unwrap();
    let args = &entry.args;
    match entry.name.as_str() {
        "matrix" => {
            item.update(
                1,
                0.0,
                [
                    args[0] as f64,
                    args[1] as f64,
                    args[2] as f64,
                    args[3] as f64,
                    args[4] as f64,
                    args[5] as f64,
                ],
            );
        },
        "translate" => {
            item.SetTranslate(finite(args[0]), finite(*args.get(1).unwrap_or(&0.0)));
        },
        "scale" => {
            item.SetScale(finite(args[0]), finite(*args.get(1).unwrap_or(&args[0])));
        },
        "rotate" => {
            item.SetRotate(
                finite(args[0]),
                finite(*args.get(1).unwrap_or(&0.0)),
                finite(*args.get(2).unwrap_or(&0.0)),
            );
        },
        "skewX" => {
            item.SetSkewX(finite(args[0]));
        },
        "skewY" => {
            item.SetSkewY(finite(args[0]));
        },
        _ => {},
    }
}

fn parse_transform_list(
    cx: &mut js::context::JSContext,
    global: &crate::dom::globalscope::GlobalScope,
    text: &str,
) -> Vec<DomRoot<SVGTransform>> {
    parse_transform_entries(text)
        .iter()
        .map(|entry| {
            let item = SVGTransform::new(cx, global);
            apply_parsed_transform(&item, entry);
            item
        })
        .collect()
}

impl SVGTransformListMethods<DomTypeHolder> for SVGTransformList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__length>
    fn Length(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__numberOfItems>
    fn NumberOfItems(&self, cx: &mut js::context::JSContext) -> u32 {
        self.sync(cx);
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__clear>
    fn Clear(&self, cx: &mut js::context::JSContext) {
        self.items.borrow_mut().clear();
        self.write_back(cx);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__initialize>
    fn Initialize(&self, cx: &mut js::context::JSContext, new_item: &SVGTransform) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        items.clear();
        items.push(Dom::from_ref(new_item));
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__getItem>
    fn GetItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        self.sync(cx);
        self.items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item))
            .ok_or(Error::IndexSize(None))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__insertItemBefore>
    fn InsertItemBefore(&self, cx: &mut js::context::JSContext, new_item: &SVGTransform, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        let at = (index as usize).min(items.len());
        items.insert(at, Dom::from_ref(new_item));
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__replaceItem>
    fn ReplaceItem(&self, cx: &mut js::context::JSContext, new_item: &SVGTransform, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        items[index as usize] = Dom::from_ref(new_item);
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__removeItem>
    fn RemoveItem(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        let removed = items.remove(index as usize);
        drop(items);
        self.write_back(cx);
        Ok(DomRoot::from_ref(&*removed))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__appendItem>
    fn AppendItem(&self, cx: &mut js::context::JSContext, new_item: &SVGTransform) -> Fallible<DomRoot<SVGTransform>> {
        self.items.borrow_mut().push(Dom::from_ref(new_item));
        self.write_back(cx);
        Ok(DomRoot::from_ref(new_item))
    }

    fn IndexedGetter(&self, cx: &mut js::context::JSContext, index: u32) -> Fallible<Option<DomRoot<SVGTransform>>> {
        self.sync(cx);
        Ok(self
            .items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item)))
    }

    fn IndexedSetter(&self, cx: &mut js::context::JSContext, index: u32, new_item: &SVGTransform) {
        let _ = self.ReplaceItem(cx, new_item, index);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__createSVGTransformFromMatrix>
    fn CreateSVGTransformFromMatrix(
        &self,
        cx: &mut js::context::JSContext,
        matrix: &crate::dom::bindings::codegen::Bindings::DOMMatrixBinding::DOMMatrix2DInit,
    ) -> DomRoot<SVGTransform> {
        let transform = SVGTransform::new(cx, &self.global());
        transform.SetMatrix(matrix);
        transform
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__consolidate>
    fn Consolidate(&self, cx: &mut js::context::JSContext) -> Option<DomRoot<SVGTransform>> {
        // Concatenate all items' matrices into a single matrix transform per
        // SVG2; empty lists consolidate to null.
        if self.items.borrow().is_empty() {
            return None;
        }
        let mut coefficients: Option<Transform3D<f64>> = None;
        for item in self.items.borrow().iter() {
            let matrix = item.Matrix();
            let m = matrix.upcast::<DOMMatrixReadOnly>().matrix();
            coefficients = Some(match coefficients {
                None => *m,
                Some(acc) => acc.then(&m),
            });
        }
        let consolidated = SVGTransform::new(cx, &self.global());
        consolidated.SetMatrixFromTransform(coefficients.unwrap_or_else(Transform3D::identity));
        Some(consolidated)
    }
}
