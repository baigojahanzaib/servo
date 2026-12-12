/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use dom_struct::dom_struct;
use euclid::default::Transform3D;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::num::Finite;
use script_bindings::reflector::{Reflector, reflect_dom_object_with_proto};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::DOMMatrixBinding::DOMMatrix2DInit;
use crate::dom::bindings::codegen::Bindings::SVGTransformBinding::SVGTransformMethods;
use crate::dom::bindings::codegen::DomTypeHolder::DomTypeHolder;
use crate::dom::bindings::inheritance::Castable;

use crate::dom::geometry::dommatrix::DOMMatrix;
use crate::dom::geometry::dommatrixreadonly::{DOMMatrixReadOnly, dommatrix2dinit_to_matrix};
use crate::dom::globalscope::GlobalScope;

// Transform type constants per <https://svgwg.org/svg2-draft/types.html#InterfaceSVGTransform>.
const SVG_TRANSFORM_UNKNOWN: u16 = 0;
const SVG_TRANSFORM_MATRIX: u16 = 1;
const SVG_TRANSFORM_TRANSLATE: u16 = 2;
const SVG_TRANSFORM_SCALE: u16 = 3;
const SVG_TRANSFORM_ROTATE: u16 = 4;
const SVG_TRANSFORM_SKEWX: u16 = 5;
const SVG_TRANSFORM_SKEWY: u16 = 6;

/// <https://svgwg.org/svg2-draft/types.html#InterfaceSVGTransform>
///
/// The transform is backed by its matrix: the `matrix` attribute returns the
/// same object across reads, updated in place by the `set*` methods. Per the
/// current SVG2 draft the legacy `SVGMatrix` type is a window alias of
/// `DOMMatrix` (Servo implements the alias in DOMMatrix), so the backing
/// object here is a DOMMatrix.
#[dom_struct]
pub(crate) struct SVGTransform {
    reflector_: Reflector,
    matrix: Dom<DOMMatrix>,
    type_: DomRefCell<u16>,
    angle: DomRefCell<f32>,
}

impl SVGTransform {
    pub(crate) fn new_inherited(matrix: DomRoot<DOMMatrix>) -> SVGTransform {
        SVGTransform {
            reflector_: Reflector::new(),
            matrix: Dom::from_ref(&*matrix),
            type_: DomRefCell::new(SVG_TRANSFORM_UNKNOWN),
            angle: DomRefCell::new(0.0),
        }
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<SVGTransform> {
        let matrix = DOMMatrix::new(cx, global, true, Transform3D::identity());
        let transform: DomRoot<SVGTransform> = reflect_dom_object_with_proto(
            cx,
            Box::new(SVGTransform::new_inherited(matrix)),
            global,
            None,
        );
        *transform.type_.borrow_mut() = SVG_TRANSFORM_MATRIX;
        transform
    }

    /// Set the backing matrix from a full 3D transform, reading the 2D
    /// coefficients per the DOMMatrix 2D projection.
    pub(crate) fn SetMatrixFromTransform(&self, transform: Transform3D<f64>) {
        self.update(
            SVG_TRANSFORM_MATRIX,
            0.0,
            [
                transform.m11,
                transform.m12,
                transform.m21,
                transform.m22,
                transform.m41,
                transform.m42,
            ],
        );
    }

    pub(crate) fn update(&self, type_: u16, angle: f32, coefficients: [f64; 6]) {
        let [a, b, c, d, e, f] = coefficients;
        self.matrix.upcast::<DOMMatrixReadOnly>().set_matrix(Transform3D::new(
            a, b, 0.0, 0.0, c, d, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, e, f, 0.0, 1.0,
        ));
        *self.type_.borrow_mut() = type_;
        *self.angle.borrow_mut() = angle;
    }
}

impl SVGTransformMethods<DomTypeHolder> for SVGTransform {
    fn Type(&self) -> u16 {
        *self.type_.borrow()
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__matrix>
    fn Matrix(&self) -> DomRoot<DOMMatrix> {
        DomRoot::from_ref(&*self.matrix)
    }

    fn Angle(&self) -> Finite<f32> {
        Finite::new(*self.angle.borrow()).unwrap()
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setMatrix>
    fn SetMatrix(&self, matrix: &DOMMatrix2DInit) {
        if let Ok(transform) = dommatrix2dinit_to_matrix(matrix) {
            self.update(
                SVG_TRANSFORM_MATRIX,
                0.0,
                [
                    transform.m11,
                    transform.m12,
                    transform.m21,
                    transform.m22,
                    transform.m31,
                    transform.m32,
                ],
            );
        }
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setTranslate>
    fn SetTranslate(&self, tx: Finite<f32>, ty: Finite<f32>) {
        self.update(
            SVG_TRANSFORM_TRANSLATE,
            0.0,
            [1.0, 0.0, 0.0, 1.0, *tx as f64, *ty as f64],
        );
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setScale>
    fn SetScale(&self, sx: Finite<f32>, sy: Finite<f32>) {
        self.update(
            SVG_TRANSFORM_SCALE,
            0.0,
            [*sx as f64, 0.0, 0.0, *sy as f64, 0.0, 0.0],
        );
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setRotate>
    fn SetRotate(&self, angle: Finite<f32>, cx: Finite<f32>, cy: Finite<f32>) {
        let radians = (*angle as f64).to_radians();
        let (sin, cos) = radians.sin_cos();
        let (cx, cy) = (*cx as f64, *cy as f64);
        // Rotation about (cx, cy): translate(cx,cy) * rotate * translate(-cx,-cy).
        let e = cx - cos * cx + sin * cy;
        let f = cy - sin * cx - cos * cy;
        self.update(SVG_TRANSFORM_ROTATE, *angle, [cos, sin, -sin, cos, e, f]);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setSkewX>
    fn SetSkewX(&self, angle: Finite<f32>) {
        let tan = (*angle as f64).to_radians().tan();
        self.update(SVG_TRANSFORM_SKEWX, *angle, [1.0, 0.0, tan, 1.0, 0.0, 0.0]);
    }

    /// <https://svgwg.org/svg2-draft/types.html#__svg__SVGTransform__setSkewY>
    fn SetSkewY(&self, angle: Finite<f32>) {
        let tan = (*angle as f64).to_radians().tan();
        self.update(SVG_TRANSFORM_SKEWY, *angle, [1.0, tan, 0.0, 1.0, 0.0, 0.0]);
    }
}
