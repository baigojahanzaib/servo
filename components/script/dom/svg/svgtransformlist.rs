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
}

impl SVGTransformList {
    pub(crate) fn new_inherited() -> SVGTransformList {
        SVGTransformList {
            reflector_: Reflector::new(),
            items: DomRefCell::new(Vec::new()),
        }
    }
}

impl SVGTransformListMethods<DomTypeHolder> for SVGTransformList {
    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__length>
    fn Length(&self) -> u32 {
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__numberOfItems>
    fn NumberOfItems(&self) -> u32 {
        self.items.borrow().len() as u32
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__clear>
    fn Clear(&self) {
        self.items.borrow_mut().clear();
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__initialize>
    fn Initialize(&self, new_item: &SVGTransform) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        items.clear();
        items.push(Dom::from_ref(new_item));
        drop(items);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__getItem>
    fn GetItem(&self, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        self.items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item))
            .ok_or(Error::IndexSize(None))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__insertItemBefore>
    fn InsertItemBefore(&self, new_item: &SVGTransform, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        let at = (index as usize).min(items.len());
        items.insert(at, Dom::from_ref(new_item));
        drop(items);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__replaceItem>
    fn ReplaceItem(&self, new_item: &SVGTransform, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        items[index as usize] = Dom::from_ref(new_item);
        drop(items);
        Ok(DomRoot::from_ref(new_item))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__removeItem>
    fn RemoveItem(&self, index: u32) -> Fallible<DomRoot<SVGTransform>> {
        let mut items = self.items.borrow_mut();
        if index as usize >= items.len() {
            return Err(Error::IndexSize(None));
        }
        let removed = items.remove(index as usize);
        Ok(DomRoot::from_ref(&*removed))
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransformList__appendItem>
    fn AppendItem(&self, new_item: &SVGTransform) -> Fallible<DomRoot<SVGTransform>> {
        self.items.borrow_mut().push(Dom::from_ref(new_item));
        Ok(DomRoot::from_ref(new_item))
    }

    fn IndexedGetter(&self, index: u32) -> Fallible<Option<DomRoot<SVGTransform>>> {
        Ok(self
            .items
            .borrow()
            .get(index as usize)
            .map(|item| DomRoot::from_ref(&**item)))
    }

    fn IndexedSetter(&self, index: u32, new_item: &SVGTransform) {
        let _ = self.ReplaceItem(new_item, index);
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
