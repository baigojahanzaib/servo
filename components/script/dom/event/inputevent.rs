/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use bitflags::bitflags;
use dom_struct::dom_struct;
use embedder_traits::Cursor;
use euclid::Point2D;
use js::context::JSContext;
use js::rust::HandleObject;
use script_bindings::cell::DomRefCell;
use script_bindings::domstring::TracedDOMString;
use script_bindings::reflector::reflect_dom_object_with_proto;
use style::Atom;
use style_traits::CSSPixel;

use crate::dom::abstractrange::AbstractRange;
use crate::dom::bindings::codegen::Bindings::AbstractRangeBinding::AbstractRangeMethods;
use crate::dom::bindings::codegen::Bindings::EventBinding::EventMethods;
use crate::dom::bindings::codegen::Bindings::InputEventBinding::{self, InputEventMethods};
use crate::dom::bindings::codegen::Bindings::NodeBinding::{GetRootNodeOptions, NodeMethods};
use crate::dom::bindings::codegen::Bindings::RangeBinding::RangeMethods;
use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
use crate::dom::bindings::codegen::Bindings::UIEventBinding::UIEvent_Binding::UIEventMethods;
use crate::dom::bindings::error::Fallible;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::datatransfer::DataTransfer;
use crate::dom::event::Event;
use crate::dom::node::Node;
use crate::dom::range::Range;
use crate::dom::selection_range::RootedSelectionBoundary;
use crate::dom::staticrange::StaticRange;
use crate::dom::uievent::UIEvent;
use crate::dom::window::Window;

#[dom_struct]
pub(crate) struct InputEvent {
    uievent: UIEvent,
    data: Option<TracedDOMString>,
    is_composing: bool,
    input_type: TracedDOMString,
    // Keep live ranges internally; each getter produces immutable snapshots of
    // the current boundary points, including DOM mutations during propagation.
    target_ranges: DomRefCell<Vec<Dom<Range>>>,
}

impl InputEvent {
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn new(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
        event_type: Atom,
        flags: InputEventFlags,
        view: Option<&Window>,
        detail: i32,
        data: Option<DOMString>,
        input_type: DOMString,
    ) -> DomRoot<InputEvent> {
        let event = reflect_dom_object_with_proto(
            cx,
            Box::new(InputEvent {
                uievent: UIEvent::new_inherited(),
                data: data.map(|domstring| domstring.traced()),
                is_composing: flags.intersects(InputEventFlags::COMPOSING),
                input_type: input_type.traced(),
                target_ranges: Default::default(),
            }),
            window,
            proto,
        );
        event.uievent.init_event(
            event_type,
            flags.intersects(InputEventFlags::BUBBLES),
            flags.intersects(InputEventFlags::CANCELABLE),
            view,
            detail,
        );
        event
    }

    /// Capture an independent live range, not the selection's mutable Range.
    pub(crate) fn set_target_range(&self, cx: &mut JSContext, range: &Range) {
        let range = range.CloneRange(cx);
        *self.target_ranges.borrow_mut() = vec![Dom::from_ref(&*range)];
    }

    pub(crate) fn clear_target_ranges(&self) {
        self.target_ranges.borrow_mut().clear();
    }
}

impl InputEventMethods<crate::DomTypeHolder> for InputEvent {
    /// <https://w3c.github.io/uievents/#dom-inputevent-inputevent>
    fn Constructor(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
        event_type: DOMString,
        init: &InputEventBinding::InputEventInit,
    ) -> Fallible<DomRoot<InputEvent>> {
        let mut flags = InputEventFlags::empty();
        if init.parent.parent.bubbles {
            flags |= InputEventFlags::BUBBLES;
        }
        if init.parent.parent.cancelable {
            flags |= InputEventFlags::CANCELABLE;
        }
        if init.isComposing {
            flags |= InputEventFlags::COMPOSING;
        }
        let event = InputEvent::new(
            cx,
            window,
            proto,
            event_type.into(),
            flags,
            init.parent.view.as_deref(),
            init.parent.detail,
            init.data.clone(),
            init.inputType.clone(),
        );
        event.upcast::<Event>().set_composed(init.parent.parent.composed);
        let document = window.Document();
        for static_range in &init.targetRanges {
            let range = static_range.upcast::<AbstractRange>();
            // Use the normal live Range boundary setters so invalid offsets
            // propagate DOM exceptions rather than installing invalid points.
            let live_range = Range::new_with_doc(cx, &document, None);
            live_range.SetStart(cx.no_gc(), &range.StartContainer(), range.StartOffset())?;
            live_range.SetEnd(cx.no_gc(), &range.EndContainer(), range.EndOffset())?;
            event.target_ranges.borrow_mut().push(Dom::from_ref(&*live_range));
        }
        Ok(event)
    }

    /// <https://w3c.github.io/uievents/#dom-inputevent-data>
    fn GetData(&self) -> Option<DOMString> {
        self.data.clone().map(|domstring| domstring.root())
    }

    /// <https://w3c.github.io/uievents/#dom-inputevent-iscomposing>
    fn IsComposing(&self) -> bool {
        self.is_composing
    }

    /// <https://w3c.github.io/uievents/#dom-inputevent-inputtype>
    fn InputType(&self) -> DOMString {
        self.input_type.clone().root()
    }

    /// <https://w3c.github.io/input-events/#dom-inputevent-datatransfer>
    fn GetDataTransfer(&self) -> Option<DomRoot<DataTransfer>> {
        // TODO: Populate dataTransfer for contenteditable
        None
    }

    /// <https://w3c.github.io/input-events/#dom-inputevent-gettargetranges>
    fn GetTargetRanges(&self, cx: &mut JSContext) -> Vec<DomRoot<StaticRange>> {
        let event = self.upcast::<Event>();
        // A composed event may be observed outside its original shadow tree.
        // Only expose ranges in the current listener's own DOM tree.
        let listener_root = if event.dispatching() {
            let Some(target) = event.GetCurrentTarget() else {
                return Vec::new();
            };
            if let Some(node) = target.downcast::<Node>() {
                Some(node.GetRootNode(&GetRootNodeOptions::empty()))
            } else if let Some(window) = target.downcast::<Window>() {
                Some(DomRoot::from_ref(window.Document().upcast::<Node>()))
            } else {
                return Vec::new();
            }
        } else {
            None
        };
        // Root the ranges before allocating any new JS objects.
        let ranges: Vec<_> = self.target_ranges.borrow().iter()
            .map(|range| range.as_rooted()).collect();
        if ranges.is_empty() {
            return Vec::new();
        }
        let document = self.global().as_window().Document();
        ranges.into_iter().filter_map(|range| {
            let start = range.start_container();
            let end = range.end_container();
            if let Some(root) = &listener_root {
                let options = GetRootNodeOptions::empty();
                if start.GetRootNode(&options) != *root || end.GetRootNode(&options) != *root {
                    return None;
                }
            }
            Some(StaticRange::new(
                cx, &document, &start, range.start_offset(), &end, range.end_offset(),
            ))
        }).collect()
    }

    /// <https://dom.spec.whatwg.org/#dom-event-istrusted>
    fn IsTrusted(&self) -> bool {
        self.uievent.IsTrusted()
    }
}

bitflags! {
    #[derive(Clone, Copy, Eq, PartialEq)]
    pub struct InputEventFlags: u8 {
        const BUBBLES = 1 << 0;
        const CANCELABLE = 1 << 1;
        const COMPOSING = 1 << 2;
    }
}
/// A [`HitTestResult`] that is the result of doing a hit test based on a less-fine-grained
/// `PaintHitTestResult` against our current layout.
pub(crate) struct HitTestResult {
    pub node: DomRoot<Node>,
    pub dom_position_for_selection: Option<RootedSelectionBoundary>,
    pub cursor: Cursor,
    pub point_in_node: Point2D<f32, CSSPixel>,
    pub point_in_frame: Point2D<f32, CSSPixel>,
    pub point_relative_to_initial_containing_block: Point2D<f32, CSSPixel>,
}
