/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use dom_struct::dom_struct;
use embedder_traits::MouseButton;
use euclid::Point2D;
use js::context::JSContext;
use js::rust::HandleObject;
use keyboard_types::Modifiers;
use script_bindings::cell::DomRefCell;
use script_bindings::domstring::TracedDOMString;
use script_bindings::reflector::reflect_dom_object_with_proto;
use script_bindings::root::DomSlice;
use script_traits::MouseButtons;
use style::Atom;
use style_traits::CSSPixel;

use crate::dom::bindings::codegen::Bindings::MouseEventBinding::MouseEventMethods;
use crate::dom::bindings::codegen::Bindings::PointerEventBinding::{
    PointerEventInit, PointerEventMethods,
};
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::num::Finite;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::event::{EventBubbles, EventCancelable};
use crate::dom::eventtarget::EventTarget;
use crate::dom::mouseevent::MouseEvent;
use crate::dom::window::Window;

/// <https://w3c.github.io/pointerevents/#dom-pointerevent-pointerid>
#[derive(Clone, Copy, MallocSizeOf, PartialEq)]
pub(crate) enum PointerId {
    NonPointerDevice = -1,
    Mouse,
}

#[dom_struct]
pub(crate) struct PointerEvent {
    mouseevent: MouseEvent,
    pointer_id: Cell<i32>,
    width: Cell<f64>,
    height: Cell<f64>,
    pressure: Cell<f32>,
    tangential_pressure: Cell<f32>,
    tilt_x: Cell<i32>,
    tilt_y: Cell<i32>,
    twist: Cell<i32>,
    altitude_angle: Cell<f64>,
    azimuth_angle: Cell<f64>,
    pointer_type: DomRefCell<TracedDOMString>,
    is_primary: Cell<bool>,
    coalesced_events: DomRefCell<Vec<Dom<PointerEvent>>>,
    predicted_events: DomRefCell<Vec<Dom<PointerEvent>>>,
}

impl PointerEvent {
    fn new_inherited() -> PointerEvent {
        PointerEvent {
            mouseevent: MouseEvent::new_inherited(),
            pointer_id: Cell::new(0),
            width: Cell::new(0.0),
            height: Cell::new(0.0),
            pressure: Cell::new(0.),
            tangential_pressure: Cell::new(0.),
            tilt_x: Cell::new(0),
            tilt_y: Cell::new(0),
            twist: Cell::new(0),
            altitude_angle: Cell::new(0.),
            azimuth_angle: Cell::new(0.),
            pointer_type: DomRefCell::new(DOMString::new().traced()),
            is_primary: Cell::new(false),
            coalesced_events: DomRefCell::new(Vec::new()),
            predicted_events: DomRefCell::new(Vec::new()),
        }
    }

    fn new_uninitialized_with_proto(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
    ) -> DomRoot<PointerEvent> {
        reflect_dom_object_with_proto(cx, Box::new(PointerEvent::new_inherited()), window, proto)
    }

    #[expect(clippy::too_many_arguments)]
    pub(crate) fn new(
        cx: &mut JSContext,
        window: &Window,
        event_type: Atom,
        can_bubble: EventBubbles,
        cancelable: EventCancelable,
        view: Option<&Window>,
        detail: i32,
        screen_point: Point2D<i32, CSSPixel>,
        client_point: Point2D<i32, CSSPixel>,
        page_point: Point2D<i32, CSSPixel>,
        modifiers: Modifiers,
        button: MouseButton,
        buttons: MouseButtons,
        related_target: Option<&EventTarget>,
        point_in_target: Option<Point2D<f32, CSSPixel>>,
        pointer_id: i32,
        width: i32,
        height: i32,
        pressure: f32,
        tangential_pressure: f32,
        tilt_x: i32,
        tilt_y: i32,
        twist: i32,
        altitude_angle: f64,
        azimuth_angle: f64,
        pointer_type: DOMString,
        is_primary: bool,
        coalesced_events: &[&PointerEvent],
        predicted_events: &[&PointerEvent],
    ) -> DomRoot<PointerEvent> {
        Self::new_with_proto(
            cx,
            window,
            None,
            event_type,
            can_bubble,
            cancelable,
            view,
            detail,
            screen_point.to_f64(),
            client_point.to_f64(),
            page_point.to_f64(),
            modifiers,
            button,
            buttons,
            related_target,
            point_in_target,
            pointer_id,
            f64::from(width),
            f64::from(height),
            pressure,
            tangential_pressure,
            tilt_x,
            tilt_y,
            twist,
            altitude_angle,
            azimuth_angle,
            pointer_type,
            is_primary,
            coalesced_events,
            predicted_events,
        )
    }

    #[expect(clippy::too_many_arguments)]
    fn new_with_proto(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
        event_type: Atom,
        can_bubble: EventBubbles,
        cancelable: EventCancelable,
        view: Option<&Window>,
        detail: i32,
        screen_point: Point2D<f64, CSSPixel>,
        client_point: Point2D<f64, CSSPixel>,
        page_point: Point2D<f64, CSSPixel>,
        modifiers: Modifiers,
        button: MouseButton,
        buttons: MouseButtons,
        related_target: Option<&EventTarget>,
        point_in_target: Option<Point2D<f32, CSSPixel>>,
        pointer_id: i32,
        width: f64,
        height: f64,
        pressure: f32,
        tangential_pressure: f32,
        tilt_x: i32,
        tilt_y: i32,
        twist: i32,
        altitude_angle: f64,
        azimuth_angle: f64,
        pointer_type: DOMString,
        is_primary: bool,
        coalesced_events: &[&PointerEvent],
        predicted_events: &[&PointerEvent],
    ) -> DomRoot<PointerEvent> {
        let ev = PointerEvent::new_uninitialized_with_proto(cx, window, proto);
        ev.mouseevent.initialize_mouse_event(
            event_type,
            can_bubble,
            cancelable,
            view,
            detail,
            screen_point,
            client_point,
            page_point,
            modifiers,
            button,
            buttons,
            related_target,
            point_in_target,
        );
        ev.pointer_id.set(pointer_id);
        ev.width.set(width);
        ev.height.set(height);
        ev.pressure.set(pressure);
        ev.tangential_pressure.set(tangential_pressure);
        ev.tilt_x.set(tilt_x);
        ev.tilt_y.set(tilt_y);
        ev.twist.set(twist);
        ev.altitude_angle.set(altitude_angle);
        ev.azimuth_angle.set(azimuth_angle);
        *ev.pointer_type.safe_borrow_mut(cx.no_gc()) = pointer_type.traced();
        ev.is_primary.set(is_primary);
        *ev.coalesced_events.safe_borrow_mut(cx.no_gc()) = coalesced_events
            .iter()
            .map(|&event| Dom::from_ref(event))
            .collect();
        *ev.predicted_events.safe_borrow_mut(cx.no_gc()) = predicted_events
            .iter()
            .map(|&event| Dom::from_ref(event))
            .collect();
        ev
    }
}

/// Resolve the constructor's two optional orientation representations. Only
/// derive one representation when the caller did not supply any of its fields.
fn pointer_orientation(
    tilt_x: Option<i32>,
    tilt_y: Option<i32>,
    altitude: Option<f64>,
    azimuth: Option<f64>,
) -> (i32, i32, f64, f64) {
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    let tilts_given = tilt_x.is_some() || tilt_y.is_some();
    let angles_given = altitude.is_some() || azimuth.is_some();
    let mut x = tilt_x.unwrap_or(0);
    let mut y = tilt_y.unwrap_or(0);
    let mut alt = altitude.unwrap_or(FRAC_PI_2);
    let mut azi = azimuth.unwrap_or(0.0);

    if tilts_given && !angles_given && (-90..=90).contains(&x) && (-90..=90).contains(&y) {
        (alt, azi) = match (x, y) {
            (0, 0) => (FRAC_PI_2, 0.0),
            (0, y) => (
                f64::from(90 - y.abs()).to_radians(),
                if y > 0 { FRAC_PI_2 } else { 3.0 * FRAC_PI_2 },
            ),
            (x, 0) => (
                f64::from(90 - x.abs()).to_radians(),
                if x > 0 { 0.0 } else { PI },
            ),
            (x, y) if x.abs() == 90 || y.abs() == 90 => (0.0, 0.0),
            (x, y) => {
                let tx = f64::from(x).to_radians().tan();
                let ty = f64::from(y).to_radians().tan();
                let angle = ty.atan2(tx);
                (
                    tx.hypot(ty).recip().atan(),
                    if angle < 0.0 { angle + TAU } else { angle },
                )
            },
        };
    } else if !tilts_given && angles_given && (0.0..=FRAC_PI_2).contains(&alt) && (0.0..=TAU).contains(&azi) {
        (x, y) = if alt == 0.0 {
            if azi == 0.0 || azi == TAU {
                (90, 0)
            } else if azi == FRAC_PI_2 {
                (0, 90)
            } else if azi == PI {
                (-90, 0)
            } else if azi == 3.0 * FRAC_PI_2 {
                (0, -90)
            } else if azi < FRAC_PI_2 {
                (90, 90)
            } else if azi < PI {
                (-90, 90)
            } else if azi < 3.0 * FRAC_PI_2 {
                (-90, -90)
            } else {
                (90, -90)
            }
        } else {
            let tan_alt = alt.tan();
            let round_tilt = |component: f64| {
                ((component / tan_alt).atan().to_degrees() + 0.5).floor() as i32
            };
            (round_tilt(azi.cos()), round_tilt(azi.sin()))
        };
    }
    (x, y, alt, azi)
}

impl PointerEventMethods<crate::DomTypeHolder> for PointerEvent {
    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-constructor>
    fn Constructor(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
        event_type: DOMString,
        init: &PointerEventInit,
    ) -> DomRoot<PointerEvent> {
        let bubbles = EventBubbles::from(init.parent.parent.parent.parent.bubbles);
        let cancelable = EventCancelable::from(init.parent.parent.parent.parent.cancelable);
        let scroll_offset = window.scroll_offset(cx);
        let page_point = Point2D::new(
            f64::from(scroll_offset.x) + *init.parent.clientX,
            f64::from(scroll_offset.y) + *init.parent.clientY,
        );
        let (tilt_x, tilt_y, altitude, azimuth) = pointer_orientation(
            init.tiltX,
            init.tiltY,
            init.altitudeAngle.map(|value| *value),
            init.azimuthAngle.map(|value| *value),
        );
        let event = PointerEvent::new_with_proto(
            cx,
            window,
            proto,
            event_type.into(),
            bubbles,
            cancelable,
            init.parent.parent.parent.view.as_deref(),
            init.parent.parent.parent.detail,
            Point2D::new(*init.parent.screenX, *init.parent.screenY),
            Point2D::new(*init.parent.clientX, *init.parent.clientY),
            page_point,
            init.parent.parent.modifiers(),
            init.parent.button.into(),
            MouseButtons::from_bits_retain(init.parent.buttons),
            init.parent.relatedTarget.as_deref(),
            None,
            init.pointerId,
            *init.width,
            *init.height,
            *init.pressure,
            *init.tangentialPressure,
            tilt_x,
            tilt_y,
            init.twist,
            altitude,
            azimuth,
            init.pointerType.clone(),
            init.isPrimary,
            init.coalescedEvents.as_ref_slice(),
            init.predictedEvents.as_ref_slice(),
        );
        event
            .upcast::<MouseEvent>()
            .set_movement_point(Point2D::new(*init.parent.movementX, *init.parent.movementY));
        event
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-pointerid>
    fn PointerId(&self) -> i32 {
        self.pointer_id.get()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-width>
    fn Width(&self) -> Finite<f64> {
        Finite::wrap(self.width.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-height>
    fn Height(&self) -> Finite<f64> {
        Finite::wrap(self.height.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-pressure>
    fn Pressure(&self) -> Finite<f32> {
        Finite::wrap(self.pressure.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-tangentialpressure>
    fn TangentialPressure(&self) -> Finite<f32> {
        Finite::wrap(self.tangential_pressure.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-tiltx>
    fn TiltX(&self) -> i32 {
        self.tilt_x.get()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-tilty>
    fn TiltY(&self) -> i32 {
        self.tilt_y.get()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-twist>
    fn Twist(&self) -> i32 {
        self.twist.get()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-altitudeangle>
    fn AltitudeAngle(&self) -> Finite<f64> {
        Finite::wrap(self.altitude_angle.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-azimuthangle>
    fn AzimuthAngle(&self) -> Finite<f64> {
        Finite::wrap(self.azimuth_angle.get())
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-pointertype>
    fn PointerType(&self) -> DOMString {
        self.pointer_type.borrow().clone().root()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-isprimary>
    fn IsPrimary(&self) -> bool {
        self.is_primary.get()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-getcoalescedevents>
    fn GetCoalescedEvents(&self) -> Vec<DomRoot<PointerEvent>> {
        self.coalesced_events
            .borrow()
            .iter()
            .map(|event| event.as_rooted())
            .collect()
    }

    /// <https://w3c.github.io/pointerevents/#dom-pointerevent-getpredictedevents>
    fn GetPredictedEvents(&self) -> Vec<DomRoot<PointerEvent>> {
        self.predicted_events
            .borrow()
            .iter()
            .map(|event| event.as_rooted())
            .collect()
    }

    /// <https://dom.spec.whatwg.org/#dom-event-istrusted>
    fn IsTrusted(&self) -> bool {
        self.mouseevent.IsTrusted()
    }
}

#[cfg(test)]
mod orientation_tests {
    use std::f64::consts::{FRAC_PI_2, FRAC_PI_4, PI, TAU};

    use super::pointer_orientation;

    #[test]
    fn omitted_orientation_is_upright() {
        assert_eq!(pointer_orientation(None, None, None, None), (0, 0, FRAC_PI_2, 0.0));
    }

    #[test]
    fn tilt_only_uses_axis_or_quadrant() {
        assert_eq!(pointer_orientation(Some(-45), None, None, None), (-45, 0, FRAC_PI_4, PI));
        assert_eq!(pointer_orientation(None, Some(-90), None, None), (0, -90, 0.0, 3.0 * FRAC_PI_2));
        assert_eq!(pointer_orientation(Some(90), Some(-90), None, None), (90, -90, 0.0, 0.0));
        let (_, _, altitude, azimuth) = pointer_orientation(Some(45), Some(-45), None, None);
        assert!((altitude - 1.0_f64.hypot(1.0).recip().atan()).abs() < 1e-12);
        assert!((azimuth - (TAU - FRAC_PI_4)).abs() < 1e-12);
    }

    #[test]
    fn spherical_orientation_derives_tilt_only_if_no_tilt_was_supplied() {
        assert_eq!(pointer_orientation(None, None, Some(0.0), Some(3.0 * FRAC_PI_2)), (0, -90, 0.0, 3.0 * FRAC_PI_2));
        assert_eq!(pointer_orientation(None, None, Some(0.0), Some(5.0 * FRAC_PI_4)), (-90, -90, 0.0, 5.0 * FRAC_PI_4));
        assert_eq!(pointer_orientation(None, None, Some(FRAC_PI_4), None), (45, 0, FRAC_PI_4, 0.0));
        assert_eq!(pointer_orientation(None, None, None, Some(FRAC_PI_4)), (0, 0, FRAC_PI_2, FRAC_PI_4));
        assert_eq!(pointer_orientation(Some(45), None, None, Some(FRAC_PI_4)), (45, 0, FRAC_PI_2, FRAC_PI_4));
    }

    #[test]
    fn out_of_range_supplied_values_are_retained_without_derivation() {
        assert_eq!(pointer_orientation(Some(i32::MIN), None, None, None), (i32::MIN, 0, FRAC_PI_2, 0.0));
        assert_eq!(pointer_orientation(None, None, Some(-1.0), None), (0, 0, -1.0, 0.0));
    }
}
