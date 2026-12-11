/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::Cell;

use dom_struct::dom_struct;
use js::context::JSContext;
use js::rust::HandleObject;
use script_bindings::codegen::GenericBindings::DocumentBinding::DocumentMethods;
use script_bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use script_bindings::inheritance::Castable;
use crate::dom::bindings::codegen::Bindings::NodeBinding::NodeMethods;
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
use crate::realms::enter_auto_realm;
use crate::runtime::job_queue::MicrotaskRunnable;

#[derive(Clone, Copy, Debug, Eq, JSTraceable, MallocSizeOf, PartialEq)]
enum PendingAnimationTask {
    None,
    Play,
    Pause,
}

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

    /// A playback rate waiting to be applied when a pending play task runs.
    pending_playback_rate: Cell<Option<f64>>,

    /// Whether a zero playback rate is currently freezing a running animation.
    /// The frozen time is stored in `hold_time`, but this state is running rather
    /// than paused, so it must be distinguished from an explicit pause.
    zero_rate_frozen: Cell<bool>,

    /// Whether a play or pause task is pending resolution, and which kind it is.
    pending_task: Cell<PendingAnimationTask>,

    /// Generation used to ignore ready-task microtasks superseded before they ran.
    ready_task_generation: Cell<u64>,

    /// Whether the finished state has been reached and latched.
    finished: Cell<bool>,

    /// The current time captured by the previous finished-state update.
    previous_current_time: Cell<Option<f64>>,

    /// <https://drafts.csswg.org/web-animations-1/#replace-state>
    replace_state: Cell<AnimationReplaceState>,

    /// The identity of this animation's compiled stylo entry, assigned at
    /// registration time. Zero when unregistered.
    script_animation_id: Cell<u64>,

    /// The `finished` promise, created eagerly at construction so object
    /// identity is stable before first access; the rooted-clone is the escape
    /// hatch (same pattern as the ServiceWorkerContainer `ready` promise).
    /// Resolved when the animation finishes, rejected when canceled, and
    /// replaced when the animation leaves the finished state.
    #[no_trace]
    #[ignore_malloc_size_of = "one small promise, bounded by animation lifetime"]
    #[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_interior)]
    finished_promise: DomRefCell<Option<crate::dom::promise::RootedPromise>>,

    /// Whether resolution of the current finished promise has been initiated.
    /// A promise resolved with a thenable can remain pending while adoption is
    /// in progress, but a later cancellation must still not reject it.
    finished_promise_resolution_initiated: Cell<bool>,

    /// Whether a play or pause state transition is awaiting ready notification.
    /// This is tracked separately from promise settlement because resolving a
    /// promise with a thenable can leave it pending after the task conceptually
    /// completed.
    ready_task_pending: Cell<bool>,

    /// The `ready` promise. As with `finished`, it is created eagerly so
    /// object identity is stable before first access. It is replaced when a
    /// non-redundant play or pause transition starts.
    #[no_trace]
    #[ignore_malloc_size_of = "one small promise, bounded by animation lifetime"]
    #[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_interior)]
    ready_promise: DomRefCell<Option<crate::dom::promise::RootedPromise>>,
}

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct FinishNotificationMicrotask {
    animation: Dom<Animation>,
}

impl MicrotaskRunnable for FinishNotificationMicrotask {
    fn handler(&self, cx: &mut JSContext) {
        let mut realm = enter_auto_realm(cx, &*self.animation);
        let cx = &mut realm;
        if self.animation.play_state_for_replacement() == AnimationPlayState::Finished {
            self.animation.resolve_finished_promise(cx);
        }
    }
}

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct ReadyNotificationMicrotask {
    animation: Dom<Animation>,
    generation: u64,
}

impl MicrotaskRunnable for ReadyNotificationMicrotask {
    fn handler(&self, cx: &mut JSContext) {
        let mut realm = enter_auto_realm(cx, &*self.animation);
        let cx = &mut realm;
        self.animation
            .complete_ready_task(cx, self.generation);
    }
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
            pending_playback_rate: Cell::new(None),
            zero_rate_frozen: Cell::new(false),
            pending_task: Cell::new(PendingAnimationTask::None),
            ready_task_generation: Cell::new(0),
            finished: Cell::new(false),
            previous_current_time: Cell::new(None),
            replace_state: Cell::new(AnimationReplaceState::Active),
            script_animation_id: Cell::new(0),
            finished_promise: Default::default(),
            finished_promise_resolution_initiated: Cell::new(false),
            ready_task_pending: Cell::new(false),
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
        *animation.ready_promise.borrow_mut() = Some(crate::dom::promise::Promise::new_resolved(
            cx,
            global,
            &*animation,
        ));
        animation
    }

    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Self> {
        Self::new_with_proto(cx, global, None)
    }

    /// <https://drafts.csswg.org/web-animations-1/#animation-set-the-timeline-of-an-animation>
    /// <https://drafts.csswg.org/web-animations-1/#setting-the-timeline>
    fn set_the_timeline(&self, timeline: Option<&AnimationTimeline>) {
        // > If new timeline is the same object as old timeline, abort this
        // > procedure.
        let same_timeline = match (self.timeline.get().as_deref(), timeline) {
            (Some(old_timeline), Some(new_timeline)) => {
                std::ptr::eq(old_timeline, new_timeline)
            },
            (None, None) => true,
            _ => false,
        };
        if same_timeline {
            return;
        }
        // > Let the timeline of animation be new timeline.
        self.timeline.set(timeline);
        // > If the start time of animation is resolved, make animation's hold
        // > time unresolved.
        if self.start_time.get().is_some() {
            self.hold_time.set(None);
        }
        // Re-register with the animation manager so pending play or pause
        // tasks can complete now that a timeline is available.
        if let Some(effect) = self.associated_effect.get() {
            effect.register_with_animation_manager(&self);
        }
        // > Run the procedure to update an animation's finished state for
        // > animation with the did seek flag set to false, and the
        // > synchronously notify flag set to false.
        self.update_finished_state_after_timing_mutation(None);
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
        // Step 5 of <https://drafts.csswg.org/web-animations-1/#set-the-associated-effect>:
        // an effect can only be associated with one animation at a time, so adopting
        // an effect that belongs to another animation first resets that animation's
        // associated effect. Observable in `web-animations/interfaces/Animation/constructor.html`:
        // the first animation loses its effect and, with the effect end time now zero,
        // immediately reports the finished play state.
        if let Some(new_effect) = effect {
            if let Some(previous_animation) = new_effect.associated_animation() {
                if !std::ptr::eq(&*previous_animation, self) {
                    previous_animation.set_the_associated_effect(None);
                }
            }
        }
        if let Some(old_effect) = self.associated_effect.get() {
            old_effect.unregister_from_animation_manager(self);
            old_effect.clear_associated_animation(self);
        }
        self.associated_effect.set(effect);
        if let Some(new_effect) = effect {
            new_effect.set_associated_animation(self);
        }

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

    fn compute_current_time_from_start(&self) -> Option<f64> {
        let start_time = self.start_time.get()?;
        let timeline_time = self.timeline_current_time_ms()?;
        let current_time = (timeline_time - start_time) * self.playback_rate.get();
        // Time values are mathematical rather than IEEE-signed values; exposing
        // negative zero violates the zero-boundary behavior script observes.
        Some(if current_time == 0.0 { 0.0 } else { current_time })
    }

    fn compute_current_time(&self) -> Option<f64> {
        // The current time is calculated from the first matching condition below:
        // 1. If the animation has a hold time, it is the hold time.
        if let Some(hold_time) = self.hold_time.get() {
            return Some(if hold_time == 0.0 { 0.0 } else { hold_time });
        }
        // 2. Otherwise, it is (timeline time - start time) * playback rate, or zero if
        // either is unresolved.
        self.compute_current_time_from_start()
    }

    /// The end time of the associated effect in milliseconds: start delay + active
    /// duration + end delay. Zero when there is no effect.
    fn effect_end_time_ms(&self) -> f64 {
        self.associated_effect
            .get()
            .map(|effect| effect.end_time_ms())
            .unwrap_or(0.0)
    }

    fn effective_playback_rate(&self) -> f64 {
        self.pending_playback_rate
            .get()
            .unwrap_or_else(|| self.playback_rate.get())
    }

    fn apply_pending_playback_rate(&self) -> bool {
        let Some(rate) = self.pending_playback_rate.get() else {
            return false;
        };
        self.playback_rate.set(rate);
        self.pending_playback_rate.set(None);
        true
    }

    /// <https://drafts.csswg.org/web-animations-1/#play-state>
    /// <https://drafts.csswg.org/web-animations-1/#play-states>
    fn compute_play_state(&self) -> AnimationPlayState {
        let current_time = self.compute_current_time();
        // > The current time of animation is unresolved, and the start time of
        // > animation is unresolved, and animation does not have either a
        // > pending play task or a pending pause task → idle
        if current_time.is_none() &&
            self.start_time.get().is_none() &&
            self.pending_task.get() == PendingAnimationTask::None
        {
            return AnimationPlayState::Idle;
        }
        // > animation has a pending pause task, or both the start time of
        // > animation is unresolved and it does not have a pending play task
        // > → paused. The paused play state effectively "wins" over the
        // > finished play state.
        if self.pending_task.get() == PendingAnimationTask::Pause ||
            (self.start_time.get().is_none() &&
                self.pending_task.get() != PendingAnimationTask::Play)
        {
            return AnimationPlayState::Paused;
        }
        // > current time is resolved and either of the following conditions
        // > are true: effective playback rate > 0 and current time ≥ associated
        // > effect end; or effective playback rate < 0 and current time ≤ 0
        // > → finished
        if let Some(current_time) = current_time {
            let playback_rate = self.effective_playback_rate();
            if (playback_rate > 0.0 && current_time >= self.effect_end_time_ms()) ||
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
        if self.hold_time.get().is_none() {
            let end_time = self.effect_end_time_ms();
            if self.playback_rate.get() >= 0.0 {
                self.hold_time.set(Some(end_time));
            } else {
                self.hold_time.set(Some(0.0));
            }
        }
        // The finished state only sets the hold time; the start time stays
        // resolved (<https://drafts.csswg.org/web-animations-1/#updating-the-finished-state>).
        // Keeping it resolved is observable: seeking back from the finished state
        // updates the start time rather than the hold time, so the animation
        // resumes running and can finish again.
        self.zero_rate_frozen.set(false);
        self.finished.set(true);
        self.cancel_pending_ready_task();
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

    fn replace_ready_promise(&self, cx: &mut js::context::JSContext) {
        *self.ready_promise.borrow_mut() =
            Some(crate::dom::promise::Promise::new(cx, &self.global()));
    }

    fn queue_ready_notification_microtask(&self, cx: &mut js::context::JSContext, generation: u64) {
        self.global().enqueue_microtask(
            cx,
            Box::new(ReadyNotificationMicrotask {
                animation: Dom::from_ref(self),
                generation,
            }),
        );
    }

    fn cancel_pending_ready_task(&self) -> bool {
        let was_pending = self.pending_task.get() != PendingAnimationTask::None;
        if was_pending {
            self.ready_task_generation
                .set(self.ready_task_generation.get().wrapping_add(1));
        }
        self.pending_task.set(PendingAnimationTask::None);
        self.ready_task_pending.set(false);
        was_pending
    }

    fn schedule_ready_task(
        &self,
        cx: &mut js::context::JSContext,
        task: PendingAnimationTask,
        had_pending_task: bool,
    ) {
        if !had_pending_task {
            self.replace_ready_promise(cx);
        }
        self.pending_task.set(task);
        self.ready_task_pending.set(true);
        let generation = self.ready_task_generation.get().wrapping_add(1);
        self.ready_task_generation.set(generation);
        // A pending play or pause task only runs once the animation is associated
        // with an active timeline. Servo's document timeline is always active; a
        // null timeline therefore leaves the task pending indefinitely.
        if self.timeline_current_time_ms().is_some() {
            self.queue_ready_notification_microtask(cx, generation);
        }
    }

    /// Complete a pending play or pause task during the per-frame update
    /// animations and send events pass, once an active timeline is available.
    /// Tasks scheduled while no timeline was associated cannot queue their
    /// ready-notification microtask, so the frame pass completes them instead.
    pub(crate) fn complete_pending_ready_task_if_possible(
        &self,
        cx: &mut js::context::JSContext,
    ) {
        if self.pending_task.get() != PendingAnimationTask::None &&
            self.timeline_current_time_ms().is_some()
        {
            let generation = self.ready_task_generation.get();
            self.complete_ready_task(cx, generation);
        }
    }

    fn complete_ready_task(&self, cx: &mut js::context::JSContext, generation: u64) {
        if generation != self.ready_task_generation.get() ||
            self.pending_task.get() == PendingAnimationTask::None
        {
            return;
        }
        let Some(ready_time) = self.timeline_current_time_ms() else {
            return;
        };
        let task = self.pending_task.get();
        let mut applied_pending_playback_rate = false;
        match task {
            PendingAnimationTask::Play => {
                if let Some(hold_time) = self.hold_time.get() {
                    applied_pending_playback_rate |= self.apply_pending_playback_rate();
                    let playback_rate = self.playback_rate.get();
                    let new_start_time = if playback_rate == 0.0 {
                        ready_time
                    } else {
                        ready_time - hold_time / playback_rate
                    };
                    self.start_time.set(Some(new_start_time));
                    if playback_rate != 0.0 {
                        self.hold_time.set(None);
                    }
                } else if self.start_time.get().is_some() &&
                    self.pending_playback_rate.get().is_some()
                {
                    let start_time = self.start_time.get().expect("checked above");
                    let current_time_to_match =
                        (ready_time - start_time) * self.playback_rate.get();
                    applied_pending_playback_rate |= self.apply_pending_playback_rate();
                    let playback_rate = self.playback_rate.get();
                    if playback_rate == 0.0 {
                        self.hold_time.set(Some(current_time_to_match));
                    }
                    let new_start_time = if playback_rate == 0.0 {
                        ready_time
                    } else {
                        ready_time - current_time_to_match / playback_rate
                    };
                    self.start_time.set(Some(new_start_time));
                }
                self.zero_rate_frozen
                    .set(self.playback_rate.get() == 0.0 && self.hold_time.get().is_some());
                if self.hold_time.get().is_none() {
                    if let (Some(current_time), Some(timeline_time)) =
                        (self.compute_current_time(), self.timeline_current_time_ms())
                    {
                        self.set_compiled_started_at(current_time, timeline_time);
                    }
                } else if let Some(hold_time) = self.hold_time.get() {
                    self.set_compiled_paused_progress(hold_time);
                }
            },
            PendingAnimationTask::Pause => {
                if self.hold_time.get().is_none() {
                    if let Some(start_time) = self.start_time.get() {
                        self.hold_time
                            .set(Some((ready_time - start_time) * self.playback_rate.get()));
                    }
                }
                applied_pending_playback_rate |= self.apply_pending_playback_rate();
                self.start_time.set(None);
                self.zero_rate_frozen.set(false);
                if let Some(hold_time) = self.hold_time.get() {
                    self.set_compiled_paused_progress(hold_time);
                }
            },
            PendingAnimationTask::None => unreachable!(),
        }
        if applied_pending_playback_rate {
            if let Some(effect) = self.associated_effect.get() {
                crate::dom::document::animation_manager::update_script_animation_timing(
                    &effect,
                    Some(cx),
                );
            }
        }
        self.pending_task.set(PendingAnimationTask::None);
        self.ready_task_pending.set(false);
        self.resolve_ready_promise(cx);
        self.queue_async_finish_if_at_boundary(Some(cx), false);
    }

    /// <https://drafts.csswg.org/web-animations-1/#playing-an-animation>
    /// Implements the core of `play()` with the auto-rewind flag.
    pub(crate) fn play_animation(
        &self,
        cx: &mut js::context::JSContext,
        auto_rewind: bool,
    ) -> script_bindings::error::Fallible<()> {
        let end_time = self.effect_end_time_ms();
        let current_time = self.compute_current_time();
        let playback_rate = self.effective_playback_rate();
        let mut seek_time = None;
        if auto_rewind {
            let needs_rewind = match current_time {
                None => true,
                Some(time) if playback_rate >= 0.0 => time < 0.0 || time >= end_time,
                Some(time) => time <= 0.0 || time > end_time,
            };
            if needs_rewind {
                if playback_rate < 0.0 {
                    if end_time.is_infinite() {
                        return Err(script_bindings::error::Error::InvalidState(None));
                    }
                    seek_time = Some(end_time);
                } else {
                    seek_time = Some(0.0);
                }
            }
        }
        if seek_time.is_none() && self.start_time.get().is_none() && current_time.is_none() {
            seek_time = Some(0.0);
        }

        // A redundant play leaves both the animation state and the current ready
        // promise untouched. Playing while a pause is pending is not redundant:
        // it aborts that pause and reuses the same pending ready promise.
        let aborted_pause = self.pending_task.get() == PendingAnimationTask::Pause;
        if self.hold_time.get().is_none() &&
            seek_time.is_none() &&
            !aborted_pause &&
            self.pending_playback_rate.get().is_none()
        {
            return Ok(());
        }

        if let Some(seek_time) = seek_time {
            self.hold_time.set(Some(seek_time));
            self.start_time.set(None);
        }
        let had_pending_task = self.pending_task.get() != PendingAnimationTask::None;
        self.finished.set(false);
        self.schedule_ready_task(cx, PendingAnimationTask::Play, had_pending_task);

        // Register with the document's animation machinery so that ticks advance
        // once the pending play task resolves. Until then the held starting time
        // is mirrored as a static compiled progress snapshot.
        if let Some(effect) = self.associated_effect.get() {
            effect.register_with_animation_manager(&self);
        }
        if let Some(hold_time) = self.hold_time.get() {
            self.set_compiled_paused_progress(hold_time);
        }
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#pausing-an-animation>
    fn pause_animation(
        &self,
        cx: &mut js::context::JSContext,
    ) -> script_bindings::error::Fallible<()> {
        if self.pending_task.get() == PendingAnimationTask::Pause ||
            self.compute_play_state() == AnimationPlayState::Paused
        {
            return Ok(());
        }

        let mut seek_time = None;
        if self.compute_current_time().is_none() {
            if self.effective_playback_rate() >= 0.0 {
                seek_time = Some(0.0);
            } else {
                let end_time = self.effect_end_time_ms();
                if end_time.is_infinite() {
                    return Err(script_bindings::error::Error::InvalidState(None));
                }
                seek_time = Some(end_time);
            }
        }
        if let Some(seek_time) = seek_time {
            self.hold_time.set(Some(seek_time));
            self.start_time.set(None);
        }

        let had_pending_task = self.pending_task.get() != PendingAnimationTask::None;
        self.finished.set(false);
        self.zero_rate_frozen.set(false);
        self.schedule_ready_task(cx, PendingAnimationTask::Pause, had_pending_task);
        if let Some(effect) = self.associated_effect.get() {
            if self.script_animation_id.get() == 0 {
                effect.register_with_animation_manager(&self);
            } else {
                effect.update_animation_manager_registration(&self);
            }
        }
        if let Some(hold_time) = self.hold_time.get() {
            self.set_compiled_paused_progress(hold_time);
        }
        Ok(())
    }

    fn replace_finished_promise(&self, cx: &mut js::context::JSContext) {
        self.finished_promise_resolution_initiated.set(false);
        *self.finished_promise.borrow_mut() =
            Some(crate::dom::promise::Promise::new(cx, &self.global()));
    }

    /// Reset a pending play or pause task during cancellation. Promise
    /// settlement cannot be used as the task state: resolving with a thenable
    /// can leave the promise pending after the task conceptually completed.
    fn reset_pending_ready_promise(&self, cx: &mut js::context::JSContext, had_pending_task: bool) {
        if !had_pending_task {
            return;
        }
        if let Some(promise) = self.ready_promise.borrow().as_ref() {
            promise.reject_error(cx, crate::dom::bindings::error::Error::Abort(None));
            promise.set_promise_is_handled(cx);
        }
        let promise = crate::dom::promise::Promise::new(cx, &self.global());
        promise.resolve_native(cx, self);
        *self.ready_promise.borrow_mut() = Some(promise);
    }

    /// Update hold and start times using the state-maintenance portion of
    /// <https://drafts.csswg.org/web-animations-1/#updating-the-finished-state>.
    fn update_finished_state_timing(&self, did_seek: bool) {
        let unconstrained_current_time = if did_seek {
            self.compute_current_time()
        } else {
            self.compute_current_time_from_start()
        };
        let timeline_time = self.timeline_current_time_ms();
        if let Some(unconstrained_current_time) = unconstrained_current_time {
            if self.start_time.get().is_some() &&
                self.pending_task.get() == PendingAnimationTask::None
            {
                let playback_rate = self.playback_rate.get();
                let end_time = self.effect_end_time_ms();
                if playback_rate > 0.0 && unconstrained_current_time >= end_time {
                    let hold_time = if did_seek {
                        unconstrained_current_time
                    } else {
                        self.previous_current_time
                            .get()
                            .map_or(end_time, |previous| previous.max(end_time))
                    };
                    self.hold_time.set(Some(hold_time));
                } else if playback_rate < 0.0 && unconstrained_current_time <= 0.0 {
                    let hold_time = if did_seek {
                        unconstrained_current_time
                    } else {
                        self.previous_current_time
                            .get()
                            .map_or(0.0, |previous| previous.min(0.0))
                    };
                    self.hold_time.set(Some(hold_time));
                } else if playback_rate != 0.0 && timeline_time.is_some() {
                    if did_seek {
                        if let (Some(hold_time), Some(timeline_time)) =
                            (self.hold_time.get(), timeline_time)
                        {
                            self.start_time
                                .set(Some(timeline_time - hold_time / playback_rate));
                        }
                    }
                    self.hold_time.set(None);
                }
            }
        }
        self.previous_current_time.set(self.compute_current_time());
    }

    /// Update the finished latch and notification state after timing
    /// properties or playback direction mutate the boundary being approached.
    pub(crate) fn update_finished_state_after_timing_mutation(
        &self,
        cx: Option<&mut js::context::JSContext>,
    ) {
        if self.finished.get() {
            let Some(current_time) = self.compute_current_time() else {
                self.finished.set(false);
                return;
            };
            let end_time = self.effect_end_time_ms();
            let still_finished = if self.playback_rate.get() > 0.0 {
                current_time >= end_time
            } else if self.playback_rate.get() < 0.0 {
                current_time <= 0.0
            } else {
                false
            };
            if !still_finished {
                self.finished.set(false);
            }
        }
        self.queue_async_finish_if_at_boundary(cx, false);
    }

    /// Queue asynchronous finish notification when a mutation has left a
    /// running animation at its natural boundary. Paused and zero-rate
    /// animations must not finish merely because their local time is at the
    /// boundary.
    pub(crate) fn queue_async_finish_if_at_boundary(
        &self,
        cx: Option<&mut js::context::JSContext>,
        did_seek: bool,
    ) {
        self.update_finished_state_timing(did_seek);
        if self.finished.get() ||
            self.pending_task.get() == PendingAnimationTask::Pause ||
            self.playback_rate.get() == 0.0 ||
            self.start_time.get().is_none()
        {
            return;
        }
        let Some(current_time) = self.compute_current_time() else {
            return;
        };
        let end_time = self.effect_end_time_ms();
        let at_boundary = if self.playback_rate.get() > 0.0 {
            current_time >= end_time
        } else {
            current_time <= 0.0
        };
        if !at_boundary {
            return;
        }
        if let Some(cx) = cx {
            self.global().enqueue_microtask(
                cx,
                Box::new(FinishNotificationMicrotask {
                    animation: Dom::from_ref(self),
                }),
            );
        }
        if let Some(effect) = self.associated_effect.get() {
            crate::dom::document::animation_manager::queue_script_finish(&effect, self, false);
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#canceling-an-animation>
    fn cancel_animation(&self, cx: &mut js::context::JSContext) {
        // Cancellation promise notification is synchronous, while the cancel
        // event itself is delivered at the animation-event flush.
        let was_active = self.compute_play_state() != AnimationPlayState::Idle;
        self.start_time.set(None);
        self.hold_time.set(None);
        self.zero_rate_frozen.set(false);
        self.finished.set(false);
        let had_pending_ready_task = self.cancel_pending_ready_task();
        if had_pending_ready_task {
            self.apply_pending_playback_rate();
        }
        if was_active {
            self.reset_pending_ready_promise(cx, had_pending_ready_task);
            if !self.finished_promise_resolution_initiated.get() {
                self.reject_finished_promise(cx);
            }
            self.replace_finished_promise(cx);
        }
        if let Some(effect) = self.associated_effect.get() {
            let window = effect.window();
            let document = window.Document();
            document.animation_manager().mutate_script_animation_lifecycle(
                self.script_animation_id.get(),
                |input| input.cancelled = true,
                |entry| entry.state = style::animation::AnimationState::Canceled,
            );
            if was_active {
                // Queue the cancel event; the representation cleanup is deferred
                // to the event flush, but untrack the script objects now so a
                // reuse before that flush creates a fresh animation input.
                crate::dom::document::animation_manager::untrack_script_animation(&effect, self);
                crate::dom::document::animation_manager::queue_script_cancel(&effect, self);
            } else {
                effect.unregister_from_animation_manager(&self);
            }
        }
    }

    /// Resolve the finished promise with this animation, if one was created.
    pub(crate) fn resolve_finished_promise(&self, cx: &mut js::context::JSContext) {
        self.finished_promise_resolution_initiated.set(true);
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

    /// <https://drafts.csswg.org/web-animations-1/#animation-silently-set-the-current-time>
    fn silently_set_current_time(&self, seek_time: f64) {
        let timeline_time = self.timeline_current_time_ms();
        if self.hold_time.get().is_some() ||
            self.start_time.get().is_none() ||
            timeline_time.is_none() ||
            self.playback_rate.get() == 0.0
        {
            self.hold_time.set(Some(seek_time));
        } else {
            let timeline_time = timeline_time.expect("checked above");
            self.start_time
                .set(Some(timeline_time - seek_time / self.playback_rate.get()));
        }
        if timeline_time.is_none() {
            self.start_time.set(None);
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#finishing-an-animation>
    fn finish_animation(
        &self,
        cx: &mut js::context::JSContext,
    ) -> script_bindings::error::Fallible<()> {
        let was_finished = self.finished.get();
        let end_time = self.effect_end_time_ms();
        let effective_playback_rate = self.effective_playback_rate();
        if effective_playback_rate == 0.0 ||
            (effective_playback_rate > 0.0 && end_time.is_infinite())
        {
            return Err(script_bindings::error::Error::InvalidState(None));
        }

        let applied_pending_playback_rate = self.apply_pending_playback_rate();
        let playback_rate = self.playback_rate.get();
        let limit = if playback_rate > 0.0 { end_time } else { 0.0 };
        self.silently_set_current_time(limit);
        if self.start_time.get().is_none() {
            if let Some(timeline_time) = self.timeline_current_time_ms() {
                self.start_time
                    .set(Some(timeline_time - limit / playback_rate));
            }
        }

        let pending_task = self.pending_task.get();
        if pending_task != PendingAnimationTask::None && self.start_time.get().is_some() {
            if pending_task == PendingAnimationTask::Pause {
                self.hold_time.set(None);
            }
            self.cancel_pending_ready_task();
        }
        self.zero_rate_frozen.set(false);
        self.finished.set(true);

        if applied_pending_playback_rate {
            if let Some(effect) = self.associated_effect.get() {
                crate::dom::document::animation_manager::update_script_animation_timing(
                    &effect,
                    Some(cx),
                );
            }
        }
        // The finished state is represented in the compiled animation with the
        // exact paused progress at the finish limit rather than a re-anchored
        // start time: reconstructing the start time round-trips through
        // floating-point inversion, so the boundary check in sampling could
        // fail by epsilon and a finished fill:none effect would keep applying
        // its end keyframe.
        let finished_hold_time = self
            .hold_time
            .get()
            .filter(|time| time.is_finite())
            .or(if limit.is_finite() { Some(limit) } else { None });
        if let Some(hold_time) = finished_hold_time {
            self.set_compiled_paused_progress(hold_time);
        } else if let (Some(current_time), Some(timeline_time)) =
            (self.compute_current_time(), self.timeline_current_time_ms())
        {
            self.set_compiled_started_at(current_time, timeline_time);
        }
        // Ready notification precedes finished notification even when both
        // become settled by the synchronous finish() operation.
        self.resolve_ready_promise(cx);
        // Promise resolution is synchronous in `finish()`: resolving with
        // this animation must immediately inspect a script-defined `then`
        // property, even though the finish event itself is dispatched at the
        // next animation-event flush.
        self.resolve_finished_promise(cx);
        if let Some(effect) = self.associated_effect.get() {
            effect.update_animation_manager_registration(&self);
            if !was_finished {
                crate::dom::document::animation_manager::queue_script_finish(&effect, self, true);
            }
        }
        Ok(())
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
        match timeline {
            Some(timeline) => animation.set_the_timeline(timeline),
            None => {
                let document = window.document_unrooted(cx.no_gc());
                let timeline = document.Timeline();
                animation.set_the_timeline(Some(timeline.upcast()));
            },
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
        let applied_pending_playback_rate = self.apply_pending_playback_rate();
        match start_time {
            Some(time) => {
                self.start_time.set(Some(*time));
                self.hold_time.set(None);
                self.finished.set(false);
                self.cancel_pending_ready_task();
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
                self.cancel_pending_ready_task();
                if let Some(current_time) = current_time {
                    self.hold_time.set(Some(current_time));
                    self.set_compiled_paused_progress(current_time);
                }
                if let Some(effect) = self.associated_effect.get() {
                    effect.update_animation_manager_registration(&self);
                }
            },
        }
        if applied_pending_playback_rate {
            if let Some(effect) = self.associated_effect.get() {
                crate::dom::document::animation_manager::update_script_animation_timing(
                    &effect,
                    None,
                );
            }
        }
        self.queue_async_finish_if_at_boundary(None, true);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-currenttime>
    fn GetCurrentTime(&self) -> script_bindings::error::Fallible<Option<Finite<f64>>> {
        Ok(self.compute_current_time().and_then(Finite::new))
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-currenttime>
    fn SetCurrentTime(
        &self,
        cx: &mut js::context::JSContext,
        current_time: Option<Finite<f64>>,
    ) -> script_bindings::error::Fallible<()> {
        // Seek: set the hold time to the given time and recompute the start time.
        let was_idle = self.start_time.get().is_none() && self.hold_time.get().is_none();
        let was_finished = self.finished.get();
        match current_time {
            Some(time) => {
                if self.pending_task.get() == PendingAnimationTask::Pause {
                    // <https://drafts.csswg.org/web-animations-2/#setting-the-current-time-of-an-animation>
                    // Seeking with a pending pause task synchronously completes the
                    // pause operation: hold at the seek time, apply any pending
                    // playback rate, unresolved the start time, and cancel the
                    // pending task.
                    self.hold_time.set(Some(*time));
                    let applied_pending_playback_rate = self.apply_pending_playback_rate();
                    self.start_time.set(None);
                    self.zero_rate_frozen.set(false);
                    self.pending_task.set(PendingAnimationTask::None);
                    self.ready_task_pending.set(false);
                    self.set_compiled_paused_progress(*time);
                    if applied_pending_playback_rate {
                        if let Some(effect) = self.associated_effect.get() {
                            crate::dom::document::animation_manager::update_script_animation_timing(
                                &effect,
                                Some(cx),
                            );
                        }
                    }
                    self.resolve_ready_promise(cx);
                } else {
                    // A seek commits any pending playback rate first: the recomputed
                    // start time must use the rate playback will actually continue with
                    // (<https://drafts.csswg.org/web-animations-1/#seeking>, and the
                    // pausing-animation case in setting-the-current-time-of-an-animation.html).
                    self.apply_pending_playback_rate();
                    if was_idle {
                        if let Some(effect) = self.associated_effect.get() {
                            effect.register_with_animation_manager(&self);
                        }
                    }
                    let was_paused = self.hold_time.get().is_some() && self.start_time.get().is_none();
                    if was_idle || was_paused || self.playback_rate.get() == 0.0 {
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
                }
            },
            None => {
                // <https://drafts.csswg.org/web-animations-2/#setting-the-current-time-of-an-animation>
                // Setting the current time to an unresolved time value throws when the
                // current time is resolved; when it is already unresolved the assignment
                // is a no-op.
                if self.compute_current_time().is_some() {
                    return Err(script_bindings::error::Error::Type(
                        c"Cannot set the current time of an animation with a resolved current time to null".to_owned(),
                    ));
                }
                self.start_time.set(None);
                self.hold_time.set(None);
            },
        }
        let still_finished = was_finished && {
            match current_time.map(|time| *time) {
                Some(time) if self.playback_rate.get() > 0.0 => time >= self.effect_end_time_ms(),
                Some(time) if self.playback_rate.get() < 0.0 => time <= 0.0,
                _ => false,
            }
        };
        self.finished.set(still_finished);
        if let Some(effect) = self.associated_effect.get() {
            effect.update_animation_manager_registration(&self);
        }
        self.queue_async_finish_if_at_boundary(Some(cx), true);
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playbackrate>
    fn PlaybackRate(&self) -> Finite<f64> {
        Finite::new(self.playback_rate.get()).unwrap()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playbackrate>
    fn SetPlaybackRate(&self, cx: &mut js::context::JSContext, playback_rate: Finite<f64>) {
        let current_time = self.compute_current_time();
        let timeline_time = self.timeline_current_time_ms();
        let was_zero_rate_frozen = self.zero_rate_frozen.get();
        self.pending_playback_rate.set(None);
        self.playback_rate.set(*playback_rate);

        // A finished animation leaves the finished state when the direction of
        // playback no longer points at the boundary it is resting on. Preserve
        // its local time and re-anchor it so playback continues seamlessly.
        if self.finished.get() {
            let end_time = self.effect_end_time_ms();
            let leaves_finished = match current_time {
                Some(_) if *playback_rate == 0.0 => true,
                Some(time) if *playback_rate > 0.0 => time < end_time,
                Some(time) => time > 0.0,
                None => false,
            };
            if leaves_finished {
                self.finished.set(false);
                if *playback_rate != 0.0 {
                    if let (Some(time), Some(timeline_time)) = (current_time, timeline_time) {
                        self.start_time
                            .set(Some(timeline_time - time / *playback_rate));
                        self.hold_time.set(None);
                    }
                }
            }
        }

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
            } else if self.hold_time.get().is_none() || self.start_time.get().is_some() {
                // Re-anchor so the current time is preserved across the rate change.
                // Besides running animations (no hold time) this must cover the
                // boundary-held state a seek into the finished state produces before
                // the finished latch runs: there the hold time is resolved while the
                // start time still is too, and skipping the re-anchor would leave the
                // animation anchored to its pre-flip start time — with the rate
                // inverted, the current time then jumps to the opposite boundary
                // instead of continuing seamlessly. Paused animations (hold time
                // resolved, start time unresolved) are correctly excluded.
                if let (Some(current_time), Some(timeline_time)) = (current_time, timeline_time) {
                    self.start_time
                        .set(Some(timeline_time - current_time / *playback_rate));
                    self.hold_time.set(None);
                }
            }
            if let Some(effect) = self.associated_effect.get() {
                crate::dom::document::animation_manager::update_script_animation_timing(&effect, Some(cx));
            }
            if self.hold_time.get().is_none() {
                if let (Some(current_time), Some(timeline_time)) = (current_time, timeline_time) {
                    self.set_compiled_started_at(current_time, timeline_time);
                }
            }
        }
        self.queue_async_finish_if_at_boundary(Some(cx), false);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-replacestate>
    fn ReplaceState(&self) -> AnimationReplaceState {
        self.replace_state.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-reverse>
    fn Reverse(&self, cx: &mut js::context::JSContext) -> script_bindings::error::Fallible<()> {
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

        // <https://drafts.csswg.org/web-animations-1/#reverse-an-animation>
        // Reversing sets the *pending* playback rate to the additive inverse of the
        // effective playback rate and then plays; the inversion only becomes visible
        // in the playbackRate attribute once the pending play task completes. The
        // inverse of zero is negative zero in IEEE arithmetic, but the attribute
        // must read back as positive zero.
        let original_pending_playback_rate = self.pending_playback_rate.get();
        let mut reversed_rate = -self.effective_playback_rate();
        if reversed_rate == 0.0 {
            reversed_rate = 0.0;
        }
        self.pending_playback_rate.set(Some(reversed_rate));
        if let Err(error) = self.play_animation(cx, true) {
            self.pending_playback_rate.set(original_pending_playback_rate);
            return Err(error);
        }
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-commitstyles>
    fn CommitStyles(&self) -> script_bindings::error::Fallible<()> {
        let Some(runtime) = js::rust::Runtime::get() else {
            return Ok(());
        };
        #[allow(unsafe_code)]
        let mut cx = unsafe { JSContext::from_ptr(runtime) };
        let cx = &mut cx;
        use crate::dom::bindings::codegen::Bindings::CSSStyleDeclarationBinding::CSSStyleDeclarationMethods;
        use crate::dom::bindings::codegen::Bindings::CSSStylePropertiesBinding::CSSStylePropertiesMethods;
        use crate::dom::bindings::codegen::Bindings::HTMLElementBinding::HTMLElementMethods;
        use crate::dom::bindings::codegen::Bindings::SVGElementBinding::SVGElementMethods;
        use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
        use style_traits::{CssWriter, ToCss};

        let Some(effect) = self.associated_effect.get() else {
            return Ok(());
        };
        let Some(keyframe_effect) = effect.downcast::<crate::dom::types::KeyframeEffect>() else {
            return Ok(());
        };
        // > If the effect target is a pseudo-element, or the effect target is
        // > not an element that supports the style attribute, throw a
        // > NoModificationAllowedError. The pseudo-element condition is checked
        // > first per spec ordering.
        if keyframe_effect.target_pseudo_element().is_some() {
            return Err(script_bindings::error::Error::NoModificationAllowed(None));
        }
        let Some(target) = keyframe_effect.target_element() else {
            return Ok(());
        };
        let inline_style = if let Some(html_element) = target.downcast::<crate::dom::types::HTMLElement>() {
            html_element.Style(cx)
        } else if let Some(svg_element) = target.downcast::<crate::dom::types::SVGElement>() {
            svg_element.Style(cx)
        } else {
            return Err(script_bindings::error::Error::NoModificationAllowed(None));
        };
        let window = effect.window();

        // > If the effect target is not rendered, throw an InvalidStateError.
        // > Elements not in the document or in a display:none subtree are not
        // > rendered. Display values are read through the computed style object
        // > so resolving them flushes pending style work first.
        fn display_is_none(
            cx: &mut JSContext,
            window: &crate::dom::window::Window,
            element: &crate::dom::types::Element,
        ) -> bool {
            window
                .GetComputedStyle(cx, element, None)
                .Display(cx)
                .str() ==
                "none"
        }
        let target_node = target.upcast::<crate::dom::types::Node>();
        let mut not_rendered = !target_node.is_connected();
        if !not_rendered {
            let mut current = target_node.GetParentNode();
            if let Some(element) = target_node.downcast::<crate::dom::types::Element>() {
                if display_is_none(cx, &window, element) {
                    not_rendered = true;
                }
            }
            while let Some(node) = current {
                if let Some(element) = node.downcast::<crate::dom::types::Element>() {
                    if display_is_none(cx, &window, element) {
                        not_rendered = true;
                        break;
                    }
                }
                current = node.GetParentNode();
            }
        }
        if not_rendered {
            return Err(script_bindings::error::Error::InvalidState(None));
        }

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
                    .GetPropertyValue(cx, property_name.clone().into());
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
        Ok(())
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
    fn UpdatePlaybackRate(&self, cx: &mut js::context::JSContext, playback_rate: Finite<f64>) {
        let previous_play_state = self.compute_play_state();
        self.pending_playback_rate.set(Some(*playback_rate));

        if matches!(
            self.pending_task.get(),
            PendingAnimationTask::Play | PendingAnimationTask::Pause
        ) {
            return;
        }

        // Idle, paused, and finished animations can apply the new rate without
        // synchronizing with compositor playback. `SetPlaybackRate` preserves
        // the same current time and performs the compiled-timing propagation.
        if matches!(
            previous_play_state,
            AnimationPlayState::Idle | AnimationPlayState::Paused | AnimationPlayState::Finished
        ) || self.compute_current_time().is_none()
        {
            self.SetPlaybackRate(cx, playback_rate);
            return;
        }

        // A running animation stays at its old compiled rate until the next
        // ready task. That task applies the pending rate while preserving the
        // current time, making the transition seamless.
        self.play_animation(cx, false)
            .expect("updatePlaybackRate does not auto-rewind");
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-playstate>
    fn PlayState(&self) -> AnimationPlayState {
        self.compute_play_state()
    }

    /// <https://drafts.csswg.org/web-animations-2/#the-overall-progress-of-an-animation>
    fn GetOverallProgress(&self) -> Option<Finite<f64>> {
        if self.associated_effect.get().is_none() {
            return None;
        }
        let current_time = self.compute_current_time()?;
        let end_time = self.effect_end_time_ms();
        let progress = if end_time == 0.0 {
            if current_time < 0.0 {
                0.0
            } else {
                1.0
            }
        } else if end_time.is_infinite() {
            0.0
        } else {
            (current_time / end_time).clamp(0.0, 1.0)
        };
        Some(Finite::new(progress).unwrap())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-pending>
    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-finished>
    fn Finished(&self, cx: &mut js::context::JSContext) -> crate::dom::promise::RootedPromise {
        let needs_replacement = {
            let promise = self.finished_promise.borrow();
            let promise = promise
                .as_ref()
                .expect("finished promise is created at construction");
            !promise.is_pending() && self.compute_play_state() != AnimationPlayState::Finished
        };
        if needs_replacement {
            self.replace_finished_promise(cx);
        }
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
        self.pending_task.get() != PendingAnimationTask::None
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-play>
    fn Play(&self, cx: &mut js::context::JSContext) -> script_bindings::error::Fallible<()> {
        // > Run the procedure to play an animation with the auto-rewind flag set to true.
        self.play_animation(cx, true)
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-pause>
    fn Pause(&self, cx: &mut js::context::JSContext) -> script_bindings::error::Fallible<()> {
        self.pause_animation(cx)
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-cancel>
    fn Cancel(&self, cx: &mut js::context::JSContext) {
        self.cancel_animation(cx);
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-finish>
    fn Finish(&self, cx: &mut js::context::JSContext) -> script_bindings::error::Fallible<()> {
        self.finish_animation(cx)
    }
    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-onfinish>
    event_handler!(finish, GetOnfinish, SetOnfinish);

    /// <https://drafts.csswg.org/web-animations-1/#dom-animation-oncancel>
    event_handler!(cancel, GetOncancel, SetOncancel);
    event_handler!(remove, GetOnremove, SetOnremove);

}
