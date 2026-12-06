/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::HandleObject;
use script_bindings::codegen::GenericBindings::DocumentBinding::DocumentMethods;
use script_bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use script_bindings::inheritance::Castable;
use script_bindings::num::Finite;
use script_bindings::reflector::reflect_dom_object_with_proto;
use crate::dom::bindings::reflector::DomGlobal;
use script_bindings::root::DomRoot;
use script_bindings::root::Dom;
use script_bindings::str::DOMString;
use script_bindings::cell::DomRefCell;

use crate::dom::animationeffect::AnimationEffect;
use crate::dom::bindings::codegen::Bindings::AnimationBinding::{
    AnimationMethods, AnimationPlayState, AnimationReplaceState,
};
use crate::dom::bindings::root::MutNullableDom;
use crate::dom::css::cssstyledeclaration::CSSStyleDeclaration;
use crate::dom::eventtarget::EventTarget;
use crate::dom::globalscope::GlobalScope;
use crate::dom::types::AnimationTimeline;
use crate::dom::window::Window;

/// <https://drafts.csswg.org/web-animations-1/#animation>
#[dom_struct]
pub(crate) struct Animation {
    event_target: EventTarget,

    /// <https://drafts.csswg.org/web-animations-1/#timeline>
    timeline: MutNullableDom<AnimationTimeline>,

    /// <https://drafts.csswg.org/web-animations-1/#animation-associated-effect>
    associated_effect: MutNullableDom<AnimationEffect>,

    /// The id of this animation, from `KeyframeAnimationOptions`.
    id: std::cell::RefCell<DOMString>,

    /// <https://drafts.csswg.org/web-animations-1/#start-time>
    /// In milliseconds on the timeline's time scale.
    start_time: Cell<Option<f64>>,

    /// <https://drafts.csswg.org/web-animations-1/#hold-time>
    /// In milliseconds. When `Some`, the animation is paused/held at this local time.
    hold_time: Cell<Option<f64>>,

    /// <https://drafts.csswg.org/web-animations-1/#playback-rate>
    playback_rate: Cell<f64>,

    /// Whether a zero playback rate is currently freezing a running animation.
    /// The frozen time is stored in `hold_time`, but this state is running rather
    /// than paused, so it must be distinguished from an explicit pause.
    zero_rate_frozen: Cell<bool>,

    /// Whether a play or pause task is pending resolution at the next animation tick.
    pending: Cell<bool>,

    /// Whether the finished state has been reached and latched.
    finished: Cell<bool>,

    /// <https://drafts.csswg.org/web-animations-1/#replace-state>
    replace_state: Cell<AnimationReplaceState>,

    /// The identity of this animation's compiled stylo entry, assigned at
    /// registration time. Zero when unregistered.
    script_animation_id: Cell<u64>,

    /// The `finished` promise, created eagerly at construction because the
    /// codegen attribute getter receives no JSContext, making lazy creation
    /// impossible; the rooted-clone is the escape hatch (same pattern as the
    /// ServiceWorkerContainer `ready` promise). Resolved when the animation
    /// finishes, rejected when canceled. v1 deviation: a re-played finished
    /// animation keeps its already-resolved promise rather than a fresh one.
    #[no_trace]
    #[ignore_malloc_size_of = "one small promise, bounded by animation lifetime"]
    #[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_interior)]
    finished_promise: DomRefCell<Option<crate::dom::promise::RootedPromise>>,

    /// The `ready` promise. As with `finished`, it is created eagerly because
    /// the codegen getter cannot create JS objects lazily. v1 deviation: the
    /// same promise is retained across subsequent play/pause transitions.
    #[no_trace]
    #[ignore_malloc_size_of = "one small promise, bounded by animation lifetime"]
    #[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_interior)]
    ready_promise: DomRefCell<Option<crate::dom::promise::RootedPromise>>,
}

impl Animation {
    pub(crate) fn new_inherited() -> Self {
        Self {
            event_target: EventTarget::new_inherited(),
            timeline: Default::default(),
            associated_effect: Default::default(),
            id: Default::default(),
            start_time: Cell::new(None),
            hold_time: Cell::new(None),
            playback_rate: Cell::new(1.0),
            zero_rate_frozen: Cell::new(false),
            pending: Cell::new(false),
            finished: Cell::new(false),
            replace_state: Cell::new(AnimationReplaceState::Active),
            script_animation_id: Cell::new(0),
            finished_promise: Default::default(),
            ready_promise: Default::default(),
        }
    }

    fn new_with_proto(
        cx: &mut JSContext,
        global: &GlobalScope,
        proto: Option<HandleObject>,
    ) -> DomRoot<Self> {
        let animation = reflect_dom_object_with_proto(cx, Box::new(Self::new_inherited()), global, proto);
        *animation.finished_promise.borrow_mut() =
            Some(crate::dom::promise::Promise::new(cx, global));
        *animation.ready_promise.borrow_mut() =
            Some(crate::dom::promise::Promise::new(cx, global));
        animation
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Self> {
        Self::new_with_proto(cx, global, None)
    }

    /// <https://drafts.csswg.org/web-animations-1/#animation-set-the-timeline-of-an-animation>
    fn set_the_timeline(&self, timeline: Option<&AnimationTimeline>) {
        // FIXME: Implement this fully
        self.timeline.set(timeline);
    }

    /// <https://drafts.csswg.org/web-animations-1/#animation-set-the-associated-effect-of-an-animation>
    fn set_the_associated_effect(&self, effect: Option<&AnimationEffect>) {
        let same_effect = match (self.associated_effect.get().as_deref(), effect) {
            (Some(old_effect), Some(new_effect)) => std::ptr::eq(old_effect, new_effect),
            (None, None) => true,
            _ => false,
        };
        if same_effect {
            return;
        }
        if let Some(old_effect) = self.associated_effect.get() {
            old_effect.unregister_from_animation_manager(self);
        }
        self.associated_effect.set(effect);

        // A running, paused, or finished animation has a resolved current time and must
        // continue rendering that time through the replacement effect. Idle animations
        // only register when they later play or receive an explicit start time.
        let Some(new_effect) = self.associated_effect.get() else {
            return;
        };
        if self.compute_current_time().is_none() {
            return;
        }
        new_effect.register_with_animation_manager(self);
        if let Some(hold_time) = self.hold_time.get() {
            self.set_compiled_paused_progress(hold_time);
        } else if let (Some(current_time), Some(timeline_time)) =
            (self.compute_current_time(), self.timeline_current_time_ms())
        {
            self.set_compiled_started_at(current_time, timeline_time);
        }
    }

    /// The timeline's current time in milliseconds, or `None` when the timeline is
    /// inactive (no document timeline clock). Servo's document timeline is always active,
    /// so this only yields `None` when no timeline is associated.
    fn timeline_current_time_ms(&self) -> Option<f64> {
        self.timeline
            .get()
            .map(|timeline| timeline.current_time_in_seconds() * 1000.0)
    }

    /// <https://drafts.csswg.org/web-animations-1/#current-time>
    pub(crate) fn current_time_ms(&self) -> Option<f64> {
        self.compute_current_time()
    }

    pub(crate) fn playback_rate_for_timing(&self) -> f64 {
        self.playback_rate.get()
    }

    fn compute_current_time(&self) -> Option<f64> {
        // The current time is calculated from the first matching condition below:
        // 1. If the animation has a hold time, it is the hold time.
        if let Some(hold_time) = self.hold_time.get() {
            return Some(hold_time);
        }
        // 2. Otherwise, it is (timeline time - start time) * playback rate, or zero if
        // either is unresolved.
        let start_time = self.start_time.get()?;
        let timeline_time = self.timeline_current_time_ms()?;
        Some((timeline_time - start_time) * self.playback_rate.get())
    }

    /// The end time of the associated effect in milliseconds: start delay + active
    /// duration + end delay. Zero when there is no effect.
    fn effect_end_time_ms(&self) -> f64 {
        self.associated_effect
            .get()
            .map(|effect| effect.end_time_ms())
            .unwrap_or(0.0)
    }

    /// <https://drafts.csswg.org/web-animations-1/#play-state>
    fn compute_play_state(&self) -> AnimationPlayState {
        // 1. If the animation does not have a pending task and its current time is
        //    unresolved, the play state is idle.
        let current_time = self.compute_current_time();
        if !self.pending.get() && current_time.is_none() {
            return AnimationPlayState::Idle;
        }
        // 2. running if there's a pending play task or the current time is before the end time.
        // 3. paused if there's a pending pause task or a hold time.
        // 4. finished if the current time has reached the end time in the direction of playback.
        if self.finished.get() {
            return AnimationPlayState::Finished;
        }
        if self.hold_time.get().is_some() && !self.pending.get() && !self.zero_rate_frozen.get() {
            return AnimationPlayState::Paused;
        }
        if let Some(current_time) = current_time {
            let playback_rate = self.playback_rate.get();
            if (playback_rate >= 0.0 && current_time >= self.effect_end_time_ms()) ||
                (playback_rate < 0.0 && current_time <= 0.0)
            {
                return AnimationPlayState::Finished;
            }
        }
        AnimationPlayState::Running
    }

    /// Called by the animation manager when the compiled stylo entry for this
    /// animation reaches its end: latch the finished state. The finish event
    /// itself is fired from `send_pending_events` where a JSContext is available.
    pub(crate) fn latch_finished_state(&self) {
        if self.finished.get() {
            return;
        }
        let end_time = self.effect_end_time_ms();
        if self.playback_rate.get() >= 0.0 {
            self.hold_time.set(Some(end_time));
        } else {
            self.hold_time.set(Some(0.0));
        }
        self.start_time.set(None);
        self.zero_rate_frozen.set(false);
        self.finished.set(true);
        self.pending.set(false);
    }

    pub(crate) fn script_animation_id(&self) -> u64 {
        self.script_animation_id.get()
    }

    pub(crate) fn play_state_for_replacement(&self) -> AnimationPlayState {
        self.compute_play_state()
    }

    pub(crate) fn replace_state_for_replacement(&self) -> AnimationReplaceState {
        self.replace_state.get()
    }

    pub(crate) fn mark_replaced_removed(&self) {
        self.replace_state.set(AnimationReplaceState::Removed);
    }

    pub(crate) fn set_script_animation_id(&self, id: u64) {
        self.script_animation_id.set(id);
    }

    /// Find the compiled stylo entry for this animation across all animation
    /// sets and mutate it. Returns true when found.
    fn mutate_stylo_entry(
        &self,
        mutate: impl Fn(&mut style::animation::Animation),
    ) -> bool {
        let Some(effect) = self.associated_effect.get() else {
            return false;
        };
        let window = effect.window();
        let document = window.Document();
        document
            .animation_manager()
            .mutate_script_stylo_entry(self.script_animation_id.get(), mutate)
    }

    fn set_compiled_started_at(&self, current_time_ms: f64, timeline_time_ms: f64) {
        let Some(effect) = self.associated_effect.get() else {
            return;
        };
        // ScriptAnimationInput/compiled stylo entries use the start of the
        // active interval, while Web Animations currentTime includes the
        // before phase. Account for positive start delay before converting the
        // seek back to a timeline time.
        let (start_delay_ms, duration_ms, _, _) = effect.timing_for_sampling();
        let iteration_start = effect.iteration_start_for_sampling();
        let fractional_iteration_start = iteration_start - iteration_start.floor();
        let active_time_ms = current_time_ms - start_delay_ms;
        let iteration_start_offset_ms = fractional_iteration_start * duration_ms;
        let playback_rate = self.playback_rate.get();
        let started_at_ms = if playback_rate < 0.0 && duration_ms > 0.0 {
            // Negative playback is represented by a forward-time animation
            // running in the inverse direction. At the end of an iteration that
            // inverse representation is at progress zero; as script time runs
            // backwards toward the iteration start, inverse progress advances
            // toward one. Use the position within the current iteration; exact
            // multi-iteration end anchoring is a separate follow-up.
            let mut iteration_time_ms = active_time_ms.rem_euclid(duration_ms);
            if active_time_ms > 0.0 && iteration_time_ms == 0.0 {
                iteration_time_ms = duration_ms;
            }
            let inverse_elapsed_ms = duration_ms - iteration_time_ms;
            timeline_time_ms - inverse_elapsed_ms / playback_rate.abs()
        } else {
            timeline_time_ms -
                (active_time_ms - iteration_start_offset_ms) / playback_rate
        };
        let normalized_seek = if playback_rate > 0.0 && duration_ms > 0.0 {
            Some((
                timeline_time_ms / 1000.0,
                iteration_start + active_time_ms / duration_ms,
            ))
        } else {
            None
        };
        let window = effect.window();
        let document = window.Document();
        document.animation_manager().set_script_animation_started_at(
            self.script_animation_id.get(),
            started_at_ms / 1000.0,
            normalized_seek,
        );
    }

    fn set_compiled_paused_progress(&self, hold_time_ms: f64) {
        let Some(effect) = self.associated_effect.get() else {
            return;
        };
        let (start_delay_ms, duration_ms, _, _) = effect.timing_for_sampling();
        let mut progress = if duration_ms > 0.0 {
            (effect.iteration_start_for_sampling() +
                (hold_time_ms - start_delay_ms) / duration_ms)
                .max(0.0)
        } else {
            0.0
        };
        if self.playback_rate.get() < 0.0 && duration_ms > 0.0 {
            // Paused progress is expressed in the compiled inverse-direction
            // timeline. Within each iteration that inverse position advances in
            // the opposite direction from script effect progress.
            let iteration_index = progress.floor();
            let fractional = progress - iteration_index;
            progress = if fractional == 0.0 {
                if progress > 0.0 {
                    progress - 1.0
                } else {
                    1.0
                }
            } else {
                iteration_index + (1.0 - fractional)
            };
        }
        let window = effect.window();
        let document = window.Document();
        document
            .animation_manager()
            .set_script_animation_paused_progress(self.script_animation_id.get(), progress);
    }

    /// <https://drafts.csswg.org/web-animations-1/#playing-an-animation>
    /// Implements the core of `play()` with the auto-rewind flag.
    pub(crate) fn play_animation(&self, auto_rewind: bool) {
        let end_time = self.effect_end_time_ms();
        // Step (auto-rewind): if the current time is unresolved or past the end in the
        // direction of playback, seek to the start of that playback direction.
        let current_time = self.compute_current_time();
        let playback_rate = self.playback_rate.get();
        let needs_rewind = match current_time {
            None => true,
            Some(time) => {
                auto_rewind && ((playback_rate >= 0.0 && time >= end_time) ||
                    (playback_rate < 0.0 && time <= 0.0))
            },
        };
        if needs_rewind {
            self.hold_time.set(Some(if playback_rate < 0.0 {
                end_time
            } else {
                0.0
            }));
        }
        // Resolve the start time from the hold time against the timeline clock.
        // A zero-rate animation has no advancing start-time relationship; keep
        // it frozen but running until a nonzero rate is assigned.
        if self.playback_rate.get() == 0.0 {
            self.zero_rate_frozen.set(self.hold_time.get().is_some());
        } else if let (Some(hold_time), Some(timeline_time)) =
            (self.hold_time.get(), self.timeline_current_time_ms())
        {
            self.zero_rate_frozen.set(false);
            self.start_time
                .set(Some(timeline_time - hold_time / self.playback_rate.get()));
            self.hold_time.set(None);
        }
        self.finished.set(false);
        self.pending.set(false);

        // Register with the document's animation machinery so that ticks advance the
        // timeline, the effect is sampled, and restyle is scheduled.
        if let Some(effect) = self.associated_effect.get() {
            effect.register_with_animation_manager(&self);
            if let (Some(current_time), Some(timeline_time)) =
                (self.compute_current_time(), self.timeline_current_time_ms())
            {
                self.set_compiled_started_at(current_time, timeline_time);
            }
            crate::dom::document::animation_manager::queue_script_ready(&effect, self);
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#pausing-an-animation>
    fn pause_animation(&self) {
        // Pause: snapshot the current time into the hold time.
        if self.hold_time.get().is_none() {
            self.hold_time.set(self.compute_current_time());
        }
        self.zero_rate_frozen.set(false);
        self.start_time.set(None);
        self.pending.set(false);
        // Freeze the compiled stylo entry at its current progress. This must
        // also update a still-pending script input because pause() commonly runs
        // before the first restyle has compiled that input.
        if let Some(hold_time) = self.hold_time.get() {
            self.set_compiled_paused_progress(hold_time);
        }
        if let Some(effect) = self.associated_effect.get() {
            effect.update_animation_manager_registration(&self);
            crate::dom::document::animation_manager::queue_script_ready(&effect, self);
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#canceling-an-animation>
    fn cancel_animation(&self) {
        // The cancel event only fires when the animation was actually in flight
        // (not idle): capture that before clearing the timing state.
        let was_active = self.start_time.get().is_some() || self.hold_time.get().is_some();
        self.start_time.set(None);
        self.hold_time.set(None);
        self.zero_rate_frozen.set(false);
        self.finished.set(false);
        self.pending.set(false);
        if let Some(effect) = self.associated_effect.get() {
            let window = effect.window();
            let document = window.Document();
            document.animation_manager().mutate_script_animation_lifecycle(
                self.script_animation_id.get(),
                |input| input.cancelled = true,
                |entry| entry.state = style::animation::AnimationState::Canceled,
            );
            if was_active {
                // Queue the cancel event; the unregistration is deferred to the
                // event flush so the tick machinery stays armed until delivery.
                crate::dom::document::animation_manager::queue_script_cancel(&effect, self);
            } else {
                effect.unregister_from_animation_manager(&self);
            }
        }
    }

    /// Resolve the finished promise with this animation, if one was created.
    pub(crate) fn resolve_finished_promise(&self, cx: &mut js::context::JSContext) {
        if let Some(promise) = self.finished_promise.borrow().as_ref() {
            promise.resolve_native(cx, self);
        }
    }

    /// Resolve the ready promise with this animation, if one was created.
    pub(crate) fn resolve_ready_promise(&self, cx: &mut js::context::JSContext) {
        if let Some(promise) = self.ready_promise.borrow().as_ref() {
            promise.resolve_native(cx, self);
        }
    }

    /// Reject the finished promise, if one was created. Cancellation rejects
    /// per <https://drafts.csswg.org/web-animations-1/#canceling-an-animation>.
    pub(crate) fn reject_finished_promise(&self, cx: &mut js::context::JSContext) {
        if let Some(promise) = self.finished_promise.borrow().as_ref() {
            promise.reject_error(cx, crate::dom::bindings::error::Error::Abort(None));
            // Cancellation rejections are often intentionally unobserved by
            // authors; Web Animations does not report them as unhandled.
            promise.set_promise_is_handled(cx);
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#finishing-an-animation>
    fn finish_animation(&self, cx: &mut js::context::JSContext) {
        let was_finished = self.finished.get();
        let end_time = self.effect_end_time_ms();
        // Finish: hold at the end time (for forwards playback).
        self.hold_time.set(Some(if self.playback_rate.get() >= 0.0 {
            end_time
        } else {
            0.0
        }));
        self.start_time.set(None);
        self.zero_rate_frozen.set(false);
        self.finished.set(true);
        self.pending.set(false);
        if let Some(hold_time) = self.hold_time.get().filter(|time| time.is_finite()) {
            self.set_compiled_paused_progress(hold_time);
        }
        // Promise resolution is synchronous in `finish()`: resolving with
        // this animation must immediately inspect a script-defined `then`
        // property, even though the finish event itself is dispatched at the
        // next animation-event flush.
        self.resolve_finished_promise(cx);
        if let Some(effect) = self.associated_effect.get() {
            effect.update_animation_manager_registration(&self);
            if !was_finished {
                crate::dom::document::animation_manager::queue_script_finish(&effect, self);
            }
        }
    }
}

impl AnimationMethods<crate::DomTypeHolder> for Animation {
    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-animation>
    fn Constructor(
        cx: &mut JSContext,
        window: &Window,
        _object: Option<HandleObject>,
        effect: Option<&AnimationEffect>,
        timeline: Option<Option<&AnimationTimeline>>,
    ) -> DomRoot<Self> {
        // Step 1. Let animation be a new Animation object.
        let animation = Animation::new(cx, window.upcast());

        // Step 2. Run the procedure to set the timeline of an animation on animation passing timeline
        // as the new timeline; or, if the timeline argument is missing, passing the default document
        // timeline of the Document associated with the Window that is the current global object.
        if let Some(timeline) = timeline.flatten() {
            animation.set_the_timeline(Some(timeline));
        } else {
            let document = window.document_unrooted(cx.no_gc());
            let timeline = document.Timeline();
            animation.set_the_timeline(Some(timeline.upcast()));
        }

        // Step 3. Run the procedure to set the associated effect of an animation on animation passing
        // source as the new effect.
        animation.set_the_associated_effect(effect);

        animation
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-id>
    fn Id(&self) -> DOMString {
        self.id.borrow().clone()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-id>
    fn SetId(&self, id: DOMString) {
        *self.id.borrow_mut() = id;
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-effect>
    fn GetEffect(&self) -> Option<DomRoot<AnimationEffect>> {
        self.associated_effect.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-effect>
    fn SetEffect(&self, effect: Option<&AnimationEffect>) {
        // > Setting this attribute updates the object’s associated effect using
        // > the procedure to set the associated effect of an animation.
        self.set_the_associated_effect(effect);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-animation-effect-timeline-timeline>
    fn GetTimeline(&self) -> Option<DomRoot<AnimationTimeline>> {
        self.timeline.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-animation-effect-timeline-timeline>
    fn SetTimeline(&self, timeline: Option<&AnimationTimeline>) {
        // > Setting this attribute updates the object’s timeline using the procedure
        // > to set the timeline of an animation.
        self.set_the_timeline(timeline);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-starttime>
    fn GetStartTime(&self) -> Option<Finite<f64>> {
        self.start_time.get().and_then(Finite::new)
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-starttime>
    fn SetStartTime(&self, start_time: Option<Finite<f64>>) {
        let timeline_time = self.timeline_current_time_ms();
        match start_time {
            Some(time) => {
                self.start_time.set(Some(*time));
                self.hold_time.set(None);
                self.finished.set(false);
                self.pending.set(false);
                if let Some(effect) = self.associated_effect.get() {
                    effect.register_with_animation_manager(&self);
                }
                if let (Some(current_time), Some(timeline_time)) =
                    (self.compute_current_time(), timeline_time)
                {
                    self.set_compiled_started_at(current_time, timeline_time);
                }
            },
            None => {
                let current_time = self.compute_current_time();
                self.start_time.set(None);
                self.pending.set(false);
                if let Some(current_time) = current_time {
                    self.hold_time.set(Some(current_time));
                    self.set_compiled_paused_progress(current_time);
                }
                if let Some(effect) = self.associated_effect.get() {
                    effect.update_animation_manager_registration(&self);
                }
            },
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-currenttime>
    fn GetCurrentTime(&self) -> script_bindings::error::Fallible<Option<Finite<f64>>> {
        Ok(self.compute_current_time().and_then(Finite::new))
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-currenttime>
    fn SetCurrentTime(&self, current_time: Option<Finite<f64>>) -> script_bindings::error::Fallible<()> {
        // Seek: set the hold time to the given time and recompute the start time.
        let was_idle = self.start_time.get().is_none() && self.hold_time.get().is_none();
        match current_time {
            Some(time) => {
                if was_idle {
                    if let Some(effect) = self.associated_effect.get() {
                        effect.register_with_animation_manager(&self);
                    }
                }
                let was_paused = self.hold_time.get().is_some() && self.start_time.get().is_none();
                if was_idle || was_paused {
                    // Idle and paused animations remain held at the seek position.
                    // The compiled stylo entry is a static snapshot while held, so
                    // update it too; otherwise computed style keeps reflecting the
                    // pre-seek position.
                    self.hold_time.set(Some(*time));
                    self.set_compiled_paused_progress(*time);
                } else {
                    self.hold_time.set(Some(*time));
                    if let Some(timeline_time) = self.timeline_current_time_ms() {
                        let start_time = timeline_time - *time / self.playback_rate.get();
                        self.start_time.set(Some(start_time));
                        self.hold_time.set(None);
                        self.set_compiled_started_at(*time, timeline_time);
                    }
                }
            },
            None => {
                self.start_time.set(None);
                self.hold_time.set(None);
            },
        }
        self.finished.set(false);
        if let Some(effect) = self.associated_effect.get() {
            effect.update_animation_manager_registration(&self);
        }
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playbackrate>
    fn PlaybackRate(&self) -> Finite<f64> {
        Finite::new(self.playback_rate.get()).unwrap()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playbackrate>
    fn SetPlaybackRate(&self, playback_rate: Finite<f64>) {
        let current_time = self.compute_current_time();
        let timeline_time = self.timeline_current_time_ms();
        let was_zero_rate_frozen = self.zero_rate_frozen.get();
        self.playback_rate.set(*playback_rate);

        if *playback_rate == 0.0 {
            // A zero-rate animation freezes in place but is not paused. Store the
            // frozen local time in the hold-time slot, distinguish it with
            // `zero_rate_frozen`, and mirror that static progress into stylo.
            if self.hold_time.get().is_none() {
                if let Some(current_time) = current_time {
                    self.hold_time.set(Some(current_time));
                    self.zero_rate_frozen.set(true);
                    self.set_compiled_paused_progress(current_time);
                }
            }
            return;
        }

        // Nonzero rates are represented in the forward-time compiled animation
        // by scaling its duration and delay; negative rates additionally invert
        // the compiled direction. Preserve the current time first, then
        // propagate that scaling and re-anchor the compiled animation.
        if *playback_rate != 0.0 {
            if was_zero_rate_frozen {
                self.zero_rate_frozen.set(false);
                if let (Some(current_time), Some(timeline_time)) = (current_time, timeline_time) {
                    self.start_time
                        .set(Some(timeline_time - current_time / *playback_rate));
                    self.hold_time.set(None);
                }
            } else if self.hold_time.get().is_none() {
                if let (Some(current_time), Some(timeline_time)) = (current_time, timeline_time) {
                    self.start_time
                        .set(Some(timeline_time - current_time / *playback_rate));
                }
            }
            if let Some(effect) = self.associated_effect.get() {
                crate::dom::document::animation_manager::update_script_animation_timing(&effect);
            }
            if self.hold_time.get().is_none() {
                if let (Some(current_time), Some(timeline_time)) = (current_time, timeline_time) {
                    self.set_compiled_started_at(current_time, timeline_time);
                }
            }
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-replacestate>
    fn ReplaceState(&self) -> AnimationReplaceState {
        self.replace_state.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-reverse>
    fn Reverse(&self) -> script_bindings::error::Fallible<()> {
        // Servo's document timeline is normally active, but retain the spec's
        // inactive-timeline guard for detached/inactive timelines.
        if self.timeline_current_time_ms().is_none() {
            return Err(script_bindings::error::Error::InvalidState(None));
        }

        let reversed_rate = -self.playback_rate.get();
        // Reversing into backwards playback needs a finite effect end when the
        // animation is unresolved or already at/before zero; otherwise there is
        // no finite time from which backwards playback can start.
        if reversed_rate < 0.0 && self.effect_end_time_ms().is_infinite() {
            let current_time = self.compute_current_time();
            if current_time.is_none() || current_time.is_some_and(|time| time <= 0.0) {
                return Err(script_bindings::error::Error::InvalidState(None));
            }
        }

        if let Some(reversed_rate) = Finite::new(reversed_rate) {
            self.SetPlaybackRate(reversed_rate);
            self.play_animation(true);
        }
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-commitstyles>
    fn CommitStyles(&self) {
        let Some(runtime) = js::rust::Runtime::get() else {
            return;
        };
        #[allow(unsafe_code)]
        let mut cx = unsafe { JSContext::from_ptr(runtime) };
        let cx = &mut cx;
        use crate::dom::bindings::codegen::Bindings::CSSStyleDeclarationBinding::CSSStyleDeclarationMethods;
        use crate::dom::bindings::codegen::Bindings::HTMLElementBinding::HTMLElementMethods;
        use crate::dom::bindings::codegen::Bindings::SVGElementBinding::SVGElementMethods;
        use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
        use style_traits::{CssWriter, ToCss};

        let Some(effect) = self.associated_effect.get() else {
            return;
        };
        let Some(keyframe_effect) = effect.downcast::<crate::dom::types::KeyframeEffect>() else {
            return;
        };
        let Some(target) = keyframe_effect.target_element() else {
            return;
        };
        let inline_style = if let Some(html_element) = target.downcast::<crate::dom::types::HTMLElement>() {
            html_element.Style(cx)
        } else if let Some(svg_element) = target.downcast::<crate::dom::types::SVGElement>() {
            svg_element.Style(cx)
        } else {
            return;
        };

        let window = effect.window();
        let computed_style = window.GetComputedStyle(cx, &target, None);
        let keyframes = keyframe_effect.keyframes_for_sampling();
        let mut property_names = Vec::new();
        for keyframe in keyframes.iter() {
            for declaration in keyframe.declarations.iter() {
                let mut property_name = String::new();
                let mut writer = CssWriter::new(&mut property_name);
                if declaration.property_id.to_css(&mut writer).is_err() ||
                    property_names.iter().any(|seen| seen == &property_name)
                {
                    continue;
                }
                property_names.push(property_name.clone());
                let value = computed_style
                    .upcast::<CSSStyleDeclaration>()
                    .GetPropertyValue(cx.no_gc(), property_name.clone().into());
                if value.str().is_empty() {
                    continue;
                }
                let _ = inline_style.upcast::<CSSStyleDeclaration>().SetProperty(
                    cx,
                    property_name.into(),
                    value,
                    DOMString::new(),
                );
            }
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-persist>
    fn Persist(&self) {
        let was_removed = self.replace_state.get() == AnimationReplaceState::Removed;
        self.replace_state.set(AnimationReplaceState::Persisted);
        if was_removed {
            if let Some(effect) = self.associated_effect.get() {
                let window = effect.window();
                let document = window.Document();
                document.animation_manager().mutate_script_animation_lifecycle(
                    self.script_animation_id.get(),
                    |input| input.replaced_removed = false,
                    |entry| entry.replaced_removed = false,
                );
            }
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-updateplaybackrate>
    fn UpdatePlaybackRate(&self, playback_rate: Finite<f64>) {
        // This implementation already preserves the current time when changing
        // positive rates, so the explicit synchronized-rate entry point uses
        // the same propagation path.
        self.SetPlaybackRate(playback_rate);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playstate>
    fn PlayState(&self) -> AnimationPlayState {
        self.compute_play_state()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-pending>
    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-finished>
    fn Finished(&self) -> crate::dom::promise::RootedPromise {
        self.finished_promise
            .borrow()
            .as_ref()
            .expect("finished promise is created at construction")
            .clone()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-ready>
    fn Ready(&self) -> crate::dom::promise::RootedPromise {
        self.ready_promise
            .borrow()
            .as_ref()
            .expect("ready promise is created at construction")
            .clone()
    }

    fn Pending(&self) -> bool {
        self.pending.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-play>
    fn Play(&self) {
        // > Run the procedure to play an animation with the auto-rewind flag set to true.
        self.play_animation(true);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-pause>
    fn Pause(&self) {
        self.pause_animation();
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-cancel>
    fn Cancel(&self) {
        self.cancel_animation();
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-finish>
    fn Finish(&self, cx: &mut js::context::JSContext) {
        self.finish_animation(cx);
    }
    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-onfinish>
    event_handler!(finish, GetOnfinish, SetOnfinish);

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-oncancel>
    event_handler!(cancel, GetOncancel, SetOncancel);
    event_handler!(remove, GetOnremove, SetOnremove);

}
