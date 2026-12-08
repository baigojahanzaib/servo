/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! The set of animations for a document.

#![cfg_attr(crown, allow(crown::jscontext_first_arg))]

use std::cell::Cell;
use std::sync::Arc;
use std::time::Duration;

use cssparser::ToCss;
use embedder_traits::{AnimationState as AnimationsPresentState, UntrustedNodeAddress};
use js::context::NoGC;
use layout_api::AnimatingImages;
use libc::c_void;
use paint_api::display_list::TransformAnimationBinding;
use paint_api::{ImageUpdate, SerializableImageData};
use parking_lot::RwLock;
use pixels::animated_image_upload_window_start;
use rustc_hash::FxHashMap;
use script_bindings::cell::DomRefCell;
use script_bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use script_bindings::domstring::TracedDOMString;
use script_bindings::refcounted::Trusted;
use serde::{Deserialize, Serialize};
use servo_base::id::PipelineId;
use servo_constellation_traits::ScriptToConstellationMessage;
use style::animation::{
    Animation, AnimationSetKey, AnimationState, DocumentAnimationSet, ElementAnimationSet,
    KeyframesIterationState, ScriptAnimationInput, Transition, direction_for_iteration,
};
use style::dom::OpaqueNode;
use style::properties::animated_properties::AnimationValue;
use style::properties::longhands::animation_direction::computed_value::single_value::T as AnimationDirection;
use style::properties::longhands::animation_fill_mode::computed_value::single_value::T as AnimationFillMode;
use style::properties::{LonghandId, OwnedPropertyDeclarationId, PropertyId};
use style::selector_parser::PseudoElement;
use style::shared_lock::Locked;
use style::values::computed::{AnimationComposition, CSSPixelLength, TimingFunction};
use stylo_atoms::Atom;
use timers::TimerId;
use webrender_api::units::LayoutTransform;

use crate::dom::NodeFlags;
use crate::dom::animationevent::AnimationEvent;
use crate::dom::animationplaybackevent::AnimationPlaybackEvent;
use crate::dom::bindings::codegen::Bindings::AnimationBinding::{
    AnimationPlayState, AnimationReplaceState,
};
use crate::dom::bindings::codegen::Bindings::AnimationEventBinding::AnimationEventInit;
use crate::dom::bindings::codegen::Bindings::AnimationPlaybackEventBinding::AnimationPlaybackEventInit;
use crate::dom::bindings::codegen::Bindings::EventBinding::EventInit;
use crate::dom::bindings::codegen::Bindings::TransitionEventBinding::TransitionEventInit;
use crate::dom::bindings::inheritance::Castable;
use crate::dom::bindings::num::Finite;
use crate::dom::bindings::root::{Dom, DomRoot};
use crate::dom::bindings::str::DOMString;
use crate::dom::bindings::trace::NoTrace;
use crate::dom::event::Event;
use crate::dom::node::{Node, NodeDamage, NodeTraits, from_untrusted_node_address};
use crate::dom::transitionevent::TransitionEvent;
use crate::dom::window::Window;
use crate::event_loop::script_thread::with_script_thread;

/// The set of animations for a document.
#[derive(Default, JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub(crate) struct AnimationManager {
    /// The map of nodes to their animation states.
    #[no_trace]
    sets: DocumentAnimationSet,

    /// The set of [`AnimatingImages`] which is used to communicate the addition
    /// and removal of animating images from layout.
    #[no_trace]
    #[conditional_malloc_size_of]
    animating_images: Arc<RwLock<AnimatingImages>>,

    /// Whether or not we have animations that are running.
    has_running_animations: Cell<bool>,

    /// A map of nodes with in-progress CSS transitions or pending events.
    rooted_animation_nodes: DomRefCell<FxHashMap<NoTrace<OpaqueNode>, Dom<Node>>>,

    /// Layout-emitted dynamic transform bindings for narrow transform-only
    /// animations, keyed by the originating opaque DOM node.
    #[no_trace]
    transform_animation_bindings: DomRefCell<FxHashMap<OpaqueNode, TransformAnimationBinding>>,

    /// A map of nodes with in-progress image animations. This is kept outside
    /// of [`Self::animating_images`] as that data structure is shared with layout.
    rooted_image_nodes: DomRefCell<FxHashMap<NoTrace<OpaqueNode>, Dom<Node>>>,

    /// A list of pending animation-related events.
    pending_events: DomRefCell<Vec<TransitionOrAnimationEvent>>,

    /// Web-Animations API (script-driven) animations currently registered for
    /// ticking and sampling. Each entry is the `Animation` playing it and the
    /// effect supplying keyframes and timing.
    pub(crate) script_animations: DomRefCell<Vec<(Dom<crate::dom::types::Animation>, Dom<crate::dom::types::AnimationEffect>)>>,

    /// Script `Animation` objects whose stylo entries finished since the last
    /// event flush; drained in `send_pending_events` where a JSContext exists.
    pending_script_finishes: DomRefCell<Vec<(Dom<crate::dom::types::Animation>, bool, f64)>>,
    /// Finish events whose promises were resolved in an earlier task. Promise
    /// reactions must observe the finished state before the event is dispatched.
    pending_script_finish_events: DomRefCell<Vec<(Dom<crate::dom::types::Animation>, f64)>>,
    /// Remove events for replaced animations, deferred through the same task
    /// flush as finish events so event order matches the spec: finish events
    /// are always dispatched before the remove events scheduled after them.
    pending_script_remove_events: DomRefCell<Vec<(Dom<crate::dom::types::Animation>, f64)>>,
    /// Script `Animation` objects whose ready promises are waiting for the next
    /// animation-event flush, where a JSContext is available.
    pending_script_ready: DomRefCell<Vec<Dom<crate::dom::types::Animation>>>,
    /// Script animations canceled by script: the cancel event is fired at the
    /// animation-event flush, and the unregistration happens there too, so the
    /// tick machinery stays armed until the event is actually delivered.
    pending_script_cancels: DomRefCell<
        Vec<(
            Dom<crate::dom::types::Animation>,
            Dom<crate::dom::types::AnimationEffect>,
            f64,
        )>,
    >,

    /// Whether a task is already queued to flush script animation events.
    script_event_flush_task_pending: Cell<bool>,

    /// The timeline value at the last time all animations were marked dirty.
    /// This is used to prevent marking animations dirty when the timeline
    /// has not changed.
    timeline_value_at_last_dirty: Cell<f64>,

    /// The [`TimerId`] of the currently scheduled animated image update callback.
    #[no_trace]
    image_callback_timer_id: Cell<Option<TimerId>>,
}

impl AnimationManager {
    pub(crate) fn new() -> Self {
        AnimationManager {
            sets: Default::default(),
            animating_images: Default::default(),
            has_running_animations: Cell::new(false),
            rooted_animation_nodes: Default::default(),
            transform_animation_bindings: Default::default(),
            rooted_image_nodes: Default::default(),
            pending_events: Default::default(),
            script_animations: Default::default(),
            pending_script_finishes: Default::default(),
            pending_script_finish_events: Default::default(),
            pending_script_remove_events: Default::default(),
            pending_script_ready: Default::default(),
            pending_script_cancels: Default::default(),
            script_event_flush_task_pending: Cell::new(false),
            timeline_value_at_last_dirty: Cell::new(0.0),
            image_callback_timer_id: Default::default(),
        }
    }

    pub(crate) fn animating_images(&self) -> Arc<RwLock<AnimatingImages>> {
        self.animating_images.clone()
    }

    /// Mutate the compiled stylo entries of a script animation (matched by
    /// its `__script_animation_<id>` name) across all sets. Returns true when
    /// at least one entry was found.
    pub(crate) fn mutate_script_stylo_entry(
        &self,
        script_animation_id: u64,
        mutate: impl Fn(&mut Animation),
    ) -> bool {
        if script_animation_id == 0 {
            return false;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut sets = self.sets.sets.write();
        let mut found = false;
        for (key, set) in sets.iter_mut() {
            let mut mutated_in_set = false;
            for entry in set.animations.iter_mut() {
                if AsRef::<str>::as_ref(&entry.name) == name.as_str() {
                    mutate(entry);
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            if mutated_in_set {
                self.dirty_script_animation_node(key);
            }
        }
        found
    }

    /// Mutate either the pending input or the compiled stylo entry for a
    /// script animation. Lifecycle changes can race compilation: very short
    /// animations can reach their finished wall-clock state before the first
    /// restyle has compiled their input.
    pub(crate) fn mutate_script_animation_lifecycle(
        &self,
        script_animation_id: u64,
        mutate_input: impl Fn(&mut ScriptAnimationInput),
        mutate_entry: impl Fn(&mut Animation),
    ) -> bool {
        if script_animation_id == 0 {
            return false;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut sets = self.sets.sets.write();
        let mut found = false;
        for (key, set) in sets.iter_mut() {
            let mut mutated_in_set = false;
            for input in set.script_inputs.iter_mut() {
                if input.id == script_animation_id {
                    mutate_input(input);
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            for entry in set.animations.iter_mut() {
                if AsRef::<str>::as_ref(&entry.name) == name.as_str() {
                    mutate_entry(entry);
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            if mutated_in_set {
                self.dirty_script_animation_node(key);
            }
        }
        found
    }

    fn fire_script_playback_event(
        window: &Window,
        cx: &mut js::context::JSContext,
        animation: &crate::dom::types::Animation,
        type_: Atom,
        timeline_time_ms: f64,
    ) {
        let init = AnimationPlaybackEventInit {
            parent: EventInit {
                bubbles: false,
                cancelable: false,
                composed: false,
            },
            currentTime: animation.current_time_ms().and_then(Finite::new),
            timelineTime: Finite::new(timeline_time_ms),
        };
        AnimationPlaybackEvent::new(cx, window, type_, &init)
            .upcast::<Event>()
            .fire(cx, animation.upcast());
    }

    fn script_effect_replacement_signature(
        effect: &crate::dom::types::AnimationEffect,
    ) -> Option<(OpaqueNode, Vec<PropertyId>)> {
        use crate::dom::bindings::inheritance::Castable;

        let target = crate::dom::keyframeeffect::script_effect_target(effect)?;
        let keyframe_effect = effect.downcast::<crate::dom::types::KeyframeEffect>()?;
        let mut properties = Vec::new();
        {
            let keyframes = keyframe_effect.keyframes_for_sampling();
            for keyframe in keyframes.iter() {
                for declaration in keyframe.declarations.iter() {
                    if !properties.contains(&declaration.property_id) {
                        properties.push(declaration.property_id.clone());
                    }
                }
            }
        }
        if properties.is_empty() {
            return None;
        }
        Some((target.upcast::<Node>().to_opaque(), properties))
    }

    fn finished_script_effect_is_in_effect(
        animation: &crate::dom::types::Animation,
        effect: &crate::dom::types::AnimationEffect,
    ) -> bool {
        use crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode;

        let (_, _, _, fill_mode) = effect.timing_for_sampling();
        if animation.playback_rate_for_timing() >= 0.0 {
            matches!(fill_mode, FillMode::Forwards | FillMode::Both)
        } else {
            matches!(fill_mode, FillMode::Backwards | FillMode::Both)
        }
    }

    fn is_replaceable_script_animation(
        animation: &crate::dom::types::Animation,
        effect: &crate::dom::types::AnimationEffect,
    ) -> bool {
        animation.play_state_for_replacement() == AnimationPlayState::Finished &&
            animation.replace_state_for_replacement() != AnimationReplaceState::Removed &&
            Self::finished_script_effect_is_in_effect(animation, effect) &&
            Self::script_effect_replacement_signature(effect).is_some()
    }

    /// Remove finished script animations whose target properties are all
    /// covered by higher-composite-order replaceable animations. Matching is
    /// deliberately conservative: only exact property ids on the same target
    /// count as coverage, so shorthand/longhand overlap never causes removal.
    fn remove_replaced_script_animations(
        &self,
        window: &Window,
        cx: &mut js::context::JSContext,
    ) {
        let mut removed_animations = Vec::new();
        {
            let animations = self.script_animations.borrow();
            for (index, (animation, effect)) in animations.iter().enumerate() {
                if animation.replace_state_for_replacement() != AnimationReplaceState::Active ||
                    !Self::is_replaceable_script_animation(animation, effect)
                {
                    continue;
                }
                let Some((target, properties)) = Self::script_effect_replacement_signature(effect)
                else {
                    continue;
                };
                let all_properties_covered = properties.iter().all(|property| {
                    animations.iter().skip(index + 1).any(|(other_animation, other_effect)| {
                        if !Self::is_replaceable_script_animation(other_animation, other_effect) {
                            return false;
                        }
                        let Some((other_target, other_properties)) =
                            Self::script_effect_replacement_signature(other_effect)
                        else {
                            return false;
                        };
                        other_target == target && other_properties.contains(property)
                    })
                });
                if all_properties_covered {
                    removed_animations.push(Dom::from_ref(&**animation));
                }
            }
        }

        let timeline_time_ms = window.Document().current_animation_timeline_value() * 1000.0;
        let mut had_remove_events = false;
        for animation in removed_animations {
            animation.mark_replaced_removed();
            self.mutate_script_animation_lifecycle(
                animation.script_animation_id(),
                |input| input.replaced_removed = true,
                |entry| entry.replaced_removed = true,
            );
            self.pending_script_remove_events
                .safe_borrow_mut(cx.no_gc())
                .push((animation, timeline_time_ms));
            had_remove_events = true;
        }
        if had_remove_events {
            self.schedule_script_event_flush(window);
        }
    }

    /// Split total script progress into the iteration-local representation used by
    /// stylo. Integer non-final boundaries represent the start of the next iteration;
    /// the finite active-interval end represents the end of the final iteration.
    fn split_total_paused_progress(
        iteration_state: &KeyframesIterationState,
        progress: f64,
    ) -> (KeyframesIterationState, f64) {
        let progress = progress.max(0.0);
        let end = match iteration_state {
            KeyframesIterationState::Finite(_, end) => Some(*end),
            KeyframesIterationState::Infinite(_) => None,
        };
        let capped_progress = end.map_or(progress, |end| progress.min(end));
        let mut iteration = capped_progress.floor();
        let mut local_progress = capped_progress - iteration;
        if let Some(end) = end {
            if capped_progress >= end {
                if end <= 0.0 {
                    iteration = 0.0;
                    local_progress = 0.0;
                } else if end.fract() == 0.0 {
                    iteration = end - 1.0;
                    local_progress = 1.0;
                } else {
                    iteration = end.floor();
                    local_progress = end - iteration;
                }
            }
        }
        let iteration_state = match iteration_state {
            KeyframesIterationState::Finite(_, end) => {
                KeyframesIterationState::Finite(iteration, *end)
            },
            KeyframesIterationState::Infinite(_) => KeyframesIterationState::Infinite(iteration),
        };
        (iteration_state, local_progress)
    }

    fn scaled_total_progress_for_duration_change(
        iteration_state: &KeyframesIterationState,
        old_iteration_start: f64,
        old_duration: f64,
        new_iteration_start: f64,
        new_duration: f64,
        local_progress: f64,
    ) -> f64 {
        let current_iteration = match iteration_state {
            KeyframesIterationState::Finite(current, _) |
            KeyframesIterationState::Infinite(current) => *current,
        };
        let time_progress = (current_iteration + local_progress - old_iteration_start).max(0.0) *
            old_duration;
        new_iteration_start + time_progress / new_duration
    }

    /// Set paused progress on either a pending script animation input or its
    /// already-compiled stylo entry, whichever currently exists.
    pub(crate) fn set_script_animation_paused_progress(
        &self,
        script_animation_id: u64,
        progress: f64,
    ) -> bool {
        if script_animation_id == 0 {
            return false;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut sets = self.sets.sets.write();
        let mut found = false;
        for (key, set) in sets.iter_mut() {
            let mut mutated_in_set = false;
            for input in set.script_inputs.iter_mut() {
                if input.id == script_animation_id {
                    let (iteration_state, local_progress) =
                        Self::split_total_paused_progress(&input.iteration_state, progress);
                    input.iteration_state = iteration_state;
                    input.cancelled = false;
                    input.paused_progress = Some(local_progress);
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            for entry in set.animations.iter_mut() {
                if AsRef::<str>::as_ref(&entry.name) == name.as_str() {
                    let (iteration_state, local_progress) =
                        Self::split_total_paused_progress(&entry.iteration_state, progress);
                    entry.iteration_state = iteration_state;
                    entry.state = style::animation::AnimationState::Paused(local_progress);
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            if mutated_in_set {
                self.dirty_script_animation_node(key);
            }
        }
        found
    }

    /// Dirty the node for a script animation mutation synchronously. Paused
    /// animations do not arm the regular animation ticker, but computed style
    /// must still observe a seek before the next frame.
    #[expect(unsafe_code)]
    fn dirty_script_animation_node(&self, key: &AnimationSetKey) {
        let rooted_nodes = self.rooted_animation_nodes.borrow();
        let Some(node) = rooted_nodes.get(&NoTrace(key.node)) else {
            return;
        };
        // SAFETY: this only propagates dirty flags through the DOM and does not
        // allocate or otherwise trigger garbage collection while the token is live.
        let no_gc = unsafe { NoGC::new() };
        node.dirty(&no_gc, NodeDamage::Style);
    }

    /// Set the timeline start time on either a pending script animation input
    /// or its already-compiled stylo entry, whichever currently exists.
    pub(crate) fn set_script_animation_started_at(
        &self,
        script_animation_id: u64,
        started_at: f64,
        normalized_seek: Option<(f64, f64)>,
    ) -> bool {
        if script_animation_id == 0 {
            return false;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut sets = self.sets.sets.write();
        let mut found = false;
        for (key, set) in sets.iter_mut() {
            let mut mutated_in_set = false;
            for input in set.script_inputs.iter_mut() {
                if input.id == script_animation_id {
                    if let Some((timeline_time, total_progress)) = normalized_seek {
                        let (iteration_state, local_progress) =
                            Self::split_total_paused_progress(
                            &input.iteration_state,
                            total_progress,
                        );
                        input.iteration_state = iteration_state;
                        input.started_at = timeline_time - local_progress * input.duration;
                    } else {
                        input.started_at = started_at;
                    }
                    input.cancelled = false;
                    input.paused_progress = None;
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            for entry in set.animations.iter_mut() {
                if AsRef::<str>::as_ref(&entry.name) == name.as_str() {
                    if let Some((timeline_time, total_progress)) = normalized_seek {
                        let (iteration_state, local_progress) =
                            Self::split_total_paused_progress(
                            &entry.iteration_state,
                            total_progress,
                        );
                        entry.iteration_state = iteration_state;
                        entry.started_at = timeline_time - local_progress * entry.duration;
                        entry.current_direction = direction_for_iteration(
                            entry.direction,
                            &entry.iteration_state,
                        );
                    } else {
                        entry.started_at = started_at;
                    }
                    if matches!(
                        entry.state,
                        AnimationState::Paused(_) | AnimationState::Finished | AnimationState::Canceled
                    ) {
                        entry.state = AnimationState::Running;
                    }
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            if mutated_in_set {
                self.dirty_script_animation_node(key);
            }
        }
        found
    }

    /// Update timing properties on either a pending script animation input or
    /// its already-compiled stylo entry, whichever currently exists. Active
    /// interval starts are shifted by the delay delta so changing `delay`
    /// preserves the animation's current local time.
    pub(crate) fn update_script_animation_timing(
        &self,
        script_animation_id: u64,
        duration_seconds: f64,
        delay_seconds: f64,
        iteration_count: f64,
        iteration_start: f64,
        fill_mode: AnimationFillMode,
        direction: AnimationDirection,
        timing_function: TimingFunction,
    ) -> bool {
        if script_animation_id == 0 {
            return false;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut sets = self.sets.sets.write();
        let mut found = false;
        for (key, set) in sets.iter_mut() {
            let mut mutated_in_set = false;
            for input in set.script_inputs.iter_mut() {
                if input.id == script_animation_id {
                    let iteration_delta = iteration_start - input.iteration_start;
                    let integer_delta = iteration_delta.floor();
                    let fractional_delta = iteration_delta - integer_delta;
                    let paused_total_progress = input.paused_progress.map(|local_progress| {
                        Self::scaled_total_progress_for_duration_change(
                            &input.iteration_state,
                            input.iteration_start,
                            input.duration,
                            iteration_start,
                            duration_seconds,
                            local_progress,
                        )
                    });
                    input.started_at += delay_seconds - input.delay -
                        fractional_delta * duration_seconds;
                    input.duration = duration_seconds;
                    input.delay = delay_seconds;
                    let current_iteration = match input.iteration_state {
                        KeyframesIterationState::Finite(current, _) |
                        KeyframesIterationState::Infinite(current) => current,
                    };
                    input.iteration_state = if iteration_count.is_infinite() {
                        KeyframesIterationState::Infinite(
                            current_iteration + integer_delta,
                        )
                    } else {
                        KeyframesIterationState::Finite(
                            current_iteration + integer_delta,
                            iteration_start + iteration_count.max(0.0),
                        )
                    };
                    input.iteration_start = iteration_start;
                    if let Some(total_progress) = paused_total_progress {
                        let (iteration_state, local_progress) = Self::split_total_paused_progress(
                            &input.iteration_state,
                            total_progress,
                        );
                        input.iteration_state = iteration_state;
                        input.paused_progress = Some(local_progress);
                    }
                    input.fill_mode = fill_mode;
                    input.direction = direction;
                    input.timing_function = timing_function.clone();
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            for entry in set.animations.iter_mut() {
                if AsRef::<str>::as_ref(&entry.name) == name.as_str() {
                    let iteration_delta = iteration_start - entry.iteration_start;
                    let integer_delta = iteration_delta.floor();
                    let fractional_delta = iteration_delta - integer_delta;
                    let paused_total_progress = match entry.state {
                        style::animation::AnimationState::Paused(local_progress) => Some(
                            Self::scaled_total_progress_for_duration_change(
                                &entry.iteration_state,
                                entry.iteration_start,
                                entry.duration,
                                iteration_start,
                                duration_seconds,
                                local_progress,
                            ),
                        ),
                        _ => None,
                    };
                    entry.started_at += delay_seconds - entry.delay -
                        fractional_delta * duration_seconds;
                    entry.duration = duration_seconds;
                    entry.delay = delay_seconds;
                    let current_iteration = match entry.iteration_state {
                        KeyframesIterationState::Finite(current, _) |
                        KeyframesIterationState::Infinite(current) => current,
                    };
                    entry.iteration_state = if iteration_count.is_infinite() {
                        KeyframesIterationState::Infinite(
                            current_iteration + integer_delta,
                        )
                    } else {
                        KeyframesIterationState::Finite(
                            current_iteration + integer_delta,
                            iteration_start + iteration_count.max(0.0),
                        )
                    };
                    entry.iteration_start = iteration_start;
                    if let Some(total_progress) = paused_total_progress {
                        let (iteration_state, local_progress) = Self::split_total_paused_progress(
                            &entry.iteration_state,
                            total_progress,
                        );
                        entry.iteration_state = iteration_state;
                        entry.state = style::animation::AnimationState::Paused(local_progress);
                    }
                    entry.fill_mode = fill_mode;
                    entry.direction = direction;
                    entry.current_direction = match direction {
                        AnimationDirection::Reverse | AnimationDirection::AlternateReverse => {
                            AnimationDirection::Reverse
                        },
                        _ => AnimationDirection::Normal,
                    };
                    // The effect easing applies to the overall iteration
                    // progress; per-keyframe easings compiled into the steps
                    // are independent and must not be overwritten here.
                    entry.effect_timing_function = Some(timing_function.clone());
                    set.dirty = true;
                    found = true;
                    mutated_in_set = true;
                }
            }
            if mutated_in_set {
                self.dirty_script_animation_node(key);
            }
        }
        found
    }

    /// Remove any pending input or compiled stylo entry for a script
    /// animation whose keyframes are being replaced. Returns the preserved
    /// timeline start and paused progress needed to recompile the replacement
    /// without changing the animation's current local time.
    fn remove_script_animation_for_keyframe_replacement(
        &self,
        script_animation_id: u64,
    ) -> Option<(f64, Option<f64>, KeyframesIterationState)> {
        if script_animation_id == 0 {
            return None;
        }
        let name = format!("__script_animation_{}", script_animation_id);
        let mut affected_keys = Vec::new();
        let preserved = {
            let mut sets = self.sets.sets.write();
            let mut preserved = None;
            for (key, set) in sets.iter_mut() {
                let mut removed_in_set = false;
                if let Some(index) = set
                    .script_inputs
                    .iter()
                    .position(|input| input.id == script_animation_id)
                {
                    let input = set.script_inputs.remove(index);
                    preserved.get_or_insert((
                        input.started_at,
                        input.paused_progress,
                        input.iteration_state.clone(),
                    ));
                    set.dirty = true;
                    removed_in_set = true;
                }
                if let Some(index) = set
                    .animations
                    .iter()
                    .position(|entry| AsRef::<str>::as_ref(&entry.name) == name.as_str())
                {
                    let entry = set.animations.remove(index);
                    let paused_progress = match entry.state {
                        AnimationState::Paused(progress) => Some(progress),
                        _ => None,
                    };
                    preserved.get_or_insert((
                        entry.started_at,
                        paused_progress,
                        entry.iteration_state.clone(),
                    ));
                    set.dirty = true;
                    removed_in_set = true;
                }
                if removed_in_set {
                    affected_keys.push(key.clone());
                }
            }
            preserved
        };
        // Dirty the elements the removed entries applied to synchronously:
        // they may belong to a different target than the replacement compiles
        // for (for example after `effect.target` changed or was cleared), so
        // without this their last animated style would stick until the next
        // animation frame happened to tick them.
        for key in affected_keys {
            self.dirty_script_animation_node(&key);
        }
        preserved
    }

    pub(crate) fn sets(&self) -> DocumentAnimationSet {
        self.sets.clone()
    }

    pub(crate) fn clear(&self) {
        self.sets.sets.write().clear();
        self.animating_images.write().node_to_state_map.clear();
        self.rooted_animation_nodes.borrow_mut().clear();
        self.rooted_image_nodes.borrow_mut().clear();
        self.pending_events.borrow_mut().clear();
    }

    // Mark all animations dirty, if they haven't been marked dirty since the
    // specified `current_timeline_value`. Returns true if animations were marked
    // dirty or false otherwise.
    pub(crate) fn mark_animating_nodes_as_dirty(
        &self,
        no_gc: &NoGC,
        current_timeline_value: f64,
        window: &Window,
    ) -> bool {
        if current_timeline_value <= self.timeline_value_at_last_dirty.get() {
            return false;
        }
        self.timeline_value_at_last_dirty
            .set(current_timeline_value);

        let sets = self.sets.sets.read();
        let rooted_nodes = self.rooted_animation_nodes.borrow();
        // Only dirty elements whose animations actually need ticking.
        // Finished (including fill-mode: forwards/both) and paused animations
        // hold a static style — re-dirtying their elements every tick forced
        // a full restyle of each such subtree on every animation frame
        // forever, a major restyle-amplifier on animation-heavy pages
        // (measured: styling is 70-80% of saturated layout cost). Sets marked
        // dirty by a lifecycle transition still receive one final restyle so
        // finished non-filling animations stop applying their last keyframe.
        for (key, set) in sets.iter() {
            if !set.needs_animation_ticks() && !set.dirty {
                continue;
            }
            let Some(node) = rooted_nodes.get(&NoTrace(key.node)) else {
                continue;
            };

            let mut handled_by_compositor_binding = false;
            if key.pseudo_element.is_none()
                && set.sole_ticking_transform_animation().is_some()
                && let Some(binding) = self.transform_animation_bindings.borrow().get(&key.node)
            {
                if let Some((property_key, transform)) =
                    Self::sample_transform_animation(set, current_timeline_value, binding)
                {
                    window.paint_api().update_transform_animation(
                        window.webview_id(),
                        window.pipeline_id(),
                        property_key,
                        transform,
                    );
                    handled_by_compositor_binding = true;
                }
            }

            if !handled_by_compositor_binding {
                node.dirty(no_gc, NodeDamage::Style);
            }
        }

        true
    }

    fn sample_transform_animation(
        set: &ElementAnimationSet,
        now: f64,
        binding: &TransformAnimationBinding,
    ) -> Option<(
        webrender_api::PropertyBindingKey<LayoutTransform>,
        LayoutTransform,
    )> {
        let values = set.get_value_map_for_active_animations(now)?;
        let value = values.get(&OwnedPropertyDeclarationId::Longhand(LonghandId::Transform))?;
        let AnimationValue::Transform(transform) = value else {
            return None;
        };
        let reference_box = euclid::default::Rect::new(
            euclid::default::Point2D::new(CSSPixelLength::new(0.0), CSSPixelLength::new(0.0)),
            euclid::default::Size2D::new(
                CSSPixelLength::new(binding.border_size.width),
                CSSPixelLength::new(binding.border_size.height),
            ),
        );
        let (matrix, _) = transform
            .to_transform_3d_matrix(Some(&reference_box))
            .ok()?;
        let transform = LayoutTransform::from_untyped(&matrix);
        let x = binding.transform_origin.x;
        let y = binding.transform_origin.y;
        let pre_translation = LayoutTransform::translation(x, y, 0.0);
        let post_translation = LayoutTransform::translation(-x, -y, 0.0);
        Some((
            binding.key,
            post_translation.then(&transform).then(&pre_translation),
        ))
    }

    pub(crate) fn set_transform_animation_bindings(
        &self,
        bindings: Option<Vec<TransformAnimationBinding>>,
    ) {
        let Some(bindings) = bindings else {
            return;
        };
        *self.transform_animation_bindings.borrow_mut() = bindings
            .into_iter()
            .map(|binding| (binding.node, binding))
            .collect();
    }

    /// Dirty nodes with dynamic transform bindings before a synchronous layout
    /// query. The query must observe the animated value at the query time;
    /// layout cannot derive that value from WebRender's dynamic scene state.
    pub(crate) fn dirty_transform_animation_nodes_for_query(&self, no_gc: &NoGC) {
        let rooted_nodes = self.rooted_animation_nodes.borrow();
        for node in self.transform_animation_bindings.borrow().keys() {
            if let Some(node) = rooted_nodes.get(&NoTrace(*node)) {
                node.dirty(no_gc, NodeDamage::Style);
            }
        }
    }

    pub(crate) fn update_for_new_timeline_value(&self, window: &Window, now: f64) {
        let pipeline_id = window.pipeline_id();
        let mut sets = self.sets.sets.write();

        // Script animations can have empty keyframes and therefore no compiled
        // stylo entry whose completion can be observed. Check their clocks as
        // part of the frame-based animation update so time-driven natural
        // completion is independent of whether layout produced damage.
        for (animation, _effect) in self.script_animations.borrow().iter() {
            animation.queue_async_finish_if_at_boundary(None, false);
        }

        for (key, set) in sets.iter_mut() {
            self.start_pending_animations(key, set, now, pipeline_id);

            // When necessary, iterate our running animations to the next iteration.
            if now > self.timeline_value_at_last_dirty.get() {
                for animation in set.animations.iter_mut() {
                    if animation.iterate_if_necessary(now) {
                        self.add_animation_event(
                            key,
                            animation,
                            TransitionOrAnimationEventType::AnimationIteration,
                            now,
                            pipeline_id,
                        );
                    }
                }
            }

            self.finish_running_animations(key, set, now, pipeline_id);
        }

        // Recompute presence on the frame-based animation update as well as
        // after reflow. Script animations with no animated properties often
        // produce no layout damage, so relying only on the post-reflow update
        // can leave a stale presence latch and prevent a later animation from
        // re-arming the refresh driver.
        let have_running_animations = sets.values().any(|state| state.needs_animation_ticks()) ||
            self.script_animations.borrow().iter().any(|(animation, _)| {
                animation.play_state_for_replacement() == AnimationPlayState::Running &&
                    animation.playback_rate_for_timing() != 0.0
            });
        self.update_running_animations_presence(window, have_running_animations);

        self.unroot_unused_nodes(&sets);
    }

    /// Notify the script-side `Animation` object owning the stylo entry with
    /// the given name that it has finished, so it can latch state and fire the
    /// finish event per the Web Animations specification.
    fn notify_script_animation_finished(&self, name: &Atom) {
        let name_str = AsRef::<str>::as_ref(name);
        let Some(id) = name_str
            .strip_prefix("__script_animation_")
            .and_then(|suffix| suffix.parse::<u64>().ok())
        else {
            return;
        };
        let animations = self.script_animations.borrow();
        for (animation, effect) in animations.iter() {
            if animation.script_animation_id() == id {
                animation.latch_finished_state();
                let mut pending = self.pending_script_finishes.borrow_mut();
                if !pending.iter().any(|(a, _, _)| std::ptr::eq(&**a, &**animation)) {
                    let timeline_time_ms =
                    effect.window().Document().current_animation_timeline_value() * 1000.0;
                    pending.push((Dom::from_ref(&**animation), false, timeline_time_ms));
                }
            }
        }
    }

    /// Cancel animations for the given node, if any exist. Returns the
    /// WebRender key of an animated image whose last animation consumer was
    /// removed.
    pub(crate) fn cancel_animations_for_node(
        &self,
        node: &Node,
    ) -> Option<webrender_api::ImageKey> {
        if !node.get_flag(NodeFlags::HAS_EVER_ANIMATED) {
            return None;
        }

        let opaque_node = node.to_opaque();
        let animation_keys = [
            AnimationSetKey::new_for_non_pseudo(opaque_node),
            AnimationSetKey::new_for_pseudo(opaque_node, PseudoElement::Before),
            AnimationSetKey::new_for_pseudo(opaque_node, PseudoElement::After),
        ];

        let mut animations = self.sets.sets.write();
        for key in animation_keys {
            if let Some(set) = animations.get_mut(&key) {
                set.cancel_all_animations();
            }
        }

        let image_key = self
            .animating_images()
            .write()
            .remove_and_unreferenced_image_key(opaque_node);
        self.rooted_image_nodes
            .borrow_mut()
            .remove(&NoTrace(opaque_node));
        image_key
    }

    /// This does five things:
    ///  - Cancel animations for any nodes that are no longer being rendered or delegating rendering.
    ///  - Process any new animations that were discovered after reflow.
    ///  - Collect pending events for any animations that changed state.
    ///  - Root any nodes with newly animating images
    ///  - Schedule an image update for newly animating images
    pub(crate) fn do_post_reflow_update(&self, window: &Window, now: f64) {
        let mut sets = self.sets.sets.write();
        {
            let rooted_nodes = self.rooted_animation_nodes.borrow();
            for (key, set) in sets.iter_mut() {
                if rooted_nodes.get(&NoTrace(key.node)).is_some_and(|node| {
                    !node.is_being_rendered_or_delegates_rendering(key.pseudo_element)
                }) {
                    set.cancel_all_animations();
                }
            }
        }

        let pipeline_id = window.pipeline_id();
        self.root_newly_animating_dom_nodes(&sets);

        for (key, set) in sets.iter_mut() {
            self.handle_canceled_animations(key, set, now, pipeline_id);
            self.handle_new_animations(key, set, now, pipeline_id);
        }

        // Remove empty states from our collection of states in order to free
        // up space as soon as we are no longer tracking any animations for
        // a node.
        sets.retain(|_, state| !state.is_empty());
        let have_running_animations = sets.values().any(|state| state.needs_animation_ticks()) ||
            self.script_animations.borrow().iter().any(|(animation, _)| {
                animation.play_state_for_replacement() == AnimationPlayState::Running &&
                    animation.playback_rate_for_timing() != 0.0
            });

        self.update_running_animations_presence(window, have_running_animations);

        // Cancel animations for any images that are no longer rendering.
        let mut unreferenced_image_keys = Vec::new();
        self.rooted_image_nodes
            .borrow_mut()
            .retain(|opaque_node, node| {
                if node.is_being_rendered(None) {
                    return true;
                }
                if let Some(image_key) = self
                    .animating_images
                    .write()
                    .remove_and_unreferenced_image_key(opaque_node.0)
                {
                    unreferenced_image_keys.push(image_key);
                }
                false
            });
        for image_key in unreferenced_image_keys {
            window
                .image_cache()
                .release_unreferenced_animated_image(image_key);
        }

        if self.animating_images().write().clear_dirty() {
            self.root_nodes_with_newly_animating_images();
            self.maybe_schedule_image_animation_update(window, now);
        }
    }

    pub(crate) fn update_active_image_animation_frames(&self, window: &Window, now: f64) {
        if self.animating_images.read().is_empty() {
            return;
        }

        // A reinserted image can resume animation without going through the
        // image-cache read path that normally re-uploads evicted keys. Ensure
        // every animated consumer key is resident before sending frame updates:
        // WebRender panics if asked to update a deleted image key.
        let animated_image_keys: Vec<_> = self
            .animating_images
            .read()
            .node_to_state_map
            .values()
            .filter_map(|state| state.image.id)
            .collect();
        window
            .image_cache()
            .reupload_evicted_images(animated_image_keys);

        let mut freed_animation_bytes = 0usize;
        let updates = self
            .animating_images
            .write()
            .node_to_state_map
            .values_mut()
            .filter_map(|state| {
                if !state.update_frame_for_animation_timeline_value(now) {
                    return None;
                }

                let image = &state.image;
                let window_start = animated_image_upload_window_start(state.active_frame);
                if state.uploaded_window_start != Some(window_start) {
                    let (descriptor, data, _) =
                        image.webrender_image_descriptor_and_data_for_frame(state.active_frame);
                    if std::env::var("FEATHER_ANIMWIN_DEBUG").is_ok() {
                        eprintln!(
                            "ANIMWIN upload key={:?} active={} window={} offset={} bytes={}",
                            image.id,
                            state.active_frame,
                            window_start,
                            descriptor.offset,
                            data.len()
                        );
                    }
                    state.uploaded_window_start = Some(window_start);
                    freed_animation_bytes += image.evict_decoded();
                    return Some(ImageUpdate::UpdateAnimatedImage(
                        image.id.unwrap(),
                        descriptor,
                        SerializableImageData::Raw(data),
                    ));
                }

                if let Some(descriptor) =
                    image.webrender_image_descriptor_and_offset_for_frame(state.active_frame)
                {
                    if std::env::var("FEATHER_ANIMWIN_DEBUG").is_ok() {
                        eprintln!(
                            "ANIMWIN frame key={:?} active={} window={} uploaded={:?} offset={}",
                            image.id,
                            state.active_frame,
                            window_start,
                            state.uploaded_window_start,
                            descriptor.offset
                        );
                    }
                    Some(ImageUpdate::UpdateImageForAnimation(
                        image.id.unwrap(),
                        descriptor,
                    ))
                } else {
                    error!("Doing normal image update which will be slow!");
                    None
                }
            })
            .collect();
        window
            .paint_api()
            .update_images(window.webview_id().into(), updates);
        if freed_animation_bytes > 0 {
            servo_allocator::purge_arenas();
        }

        self.maybe_schedule_image_animation_update(window, now);
    }

    fn root_nodes_with_newly_animating_images(&self) {
        let mut rooted_nodes = self.rooted_image_nodes.borrow_mut();
        for opaque_node in self.animating_images.read().node_to_state_map.keys() {
            root_node_and_mark_as_having_animated(&mut rooted_nodes, *opaque_node);
        }
    }

    fn maybe_schedule_image_animation_update(&self, window: &Window, now: f64) {
        with_script_thread(|script_thread| {
            if let Some(current_timer_id) = self.image_callback_timer_id.take() {
                self.image_callback_timer_id.set(None);
                script_thread.cancel_timer(current_timer_id);
            }

            if let Some(duration) = self.duration_to_next_image_animation_frame(now) {
                let trusted_window = Trusted::new(window);
                let timer_id = script_thread.schedule_timer(timers::TimerEventRequest {
                    callback: Box::new(move || {
                        let window = trusted_window.root();
                        window.Document().set_has_pending_animated_image_update();
                    }),
                    duration,
                });
                self.image_callback_timer_id.set(Some(timer_id));
            }
        })
    }

    fn duration_to_next_image_animation_frame(&self, now: f64) -> Option<Duration> {
        self.animating_images
            .read()
            .node_to_state_map
            .values()
            .filter_map(|state| state.duration_to_next_frame(now))
            .min()
    }

    fn schedule_script_event_flush(&self, window: &Window) {
        if self.script_event_flush_task_pending.replace(true) {
            return;
        }
        let trusted_window = Trusted::new(window);
        window
            .task_manager()
            .rendering_task_source()
            .queue(task!(flush_script_animation_events: move |cx| {
                let window = trusted_window.root();
                let document = window.Document();
                let manager = document.animation_manager();
                manager.script_event_flush_task_pending.set(false);
                manager.send_pending_events(&window, cx);
            }));
    }

    fn update_running_animations_presence(&self, window: &Window, new_value: bool) {
        // Canceling or finishing the last running script animation must not
        // disarm the tick machinery before the queued script events are
        // delivered: keep presence armed while either script queue is
        // non-empty. The flush unregisters after firing, which re-evaluates
        // presence and disarms on the following tick.
        let new_value = new_value ||
            !self.pending_script_cancels.borrow().is_empty() ||
            !self.pending_script_finishes.borrow().is_empty() ||
            !self.pending_script_finish_events.borrow().is_empty() ||
            !self.pending_script_remove_events.borrow().is_empty() ||
            !self.pending_script_ready.borrow().is_empty();
        let had_running_animations = self.has_running_animations.get();
        if new_value == had_running_animations {
            return;
        }

        self.has_running_animations.set(new_value);
        self.handle_animation_presence_or_pending_events_change(window);
    }

    fn handle_animation_presence_or_pending_events_change(&self, window: &Window) {
        let has_running_animations = self.has_running_animations.get();
        let has_pending_events = !self.pending_events.borrow().is_empty() ||
            !self.pending_script_cancels.borrow().is_empty() ||
            !self.pending_script_finishes.borrow().is_empty() ||
            !self.pending_script_finish_events.borrow().is_empty() ||
            !self.pending_script_remove_events.borrow().is_empty() ||
            !self.pending_script_ready.borrow().is_empty();

        // Do not send the AnimationCallbacksAbsent state until all pending
        // animation events are delivered.
        let state = match has_running_animations || has_pending_events {
            true => AnimationsPresentState::AnimationsPresent,
            false => AnimationsPresentState::NoAnimationsPresent,
        };
        window.send_to_constellation(ScriptToConstellationMessage::ChangeRunningAnimationsState(
            state,
        ));
    }

    pub(crate) fn running_animation_count(&self) -> usize {
        self.sets
            .sets
            .read()
            .values()
            .map(|state| state.running_animation_and_transition_count())
            .sum()
    }

    /// Whether any script-driven animation still needs frame-based clock
    /// updates. Such animations can have no compiled stylo entry (for example
    /// empty keyframes or no target), so `running_animation_count` alone is not
    /// sufficient to keep fallback rendering opportunities scheduled.
    pub(crate) fn has_running_script_animations(&self) -> bool {
        self.script_animations.borrow().iter().any(|(animation, _)| {
            animation.play_state_for_replacement() == AnimationPlayState::Running &&
                animation.playback_rate_for_timing() != 0.0
        })
    }

    /// Walk through the list of pending animations and start all of the ones that
    /// have left the delay phase.
    fn start_pending_animations(
        &self,
        key: &AnimationSetKey,
        set: &mut ElementAnimationSet,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        for animation in set.animations.iter_mut() {
            if animation.state == AnimationState::Pending && animation.started_at <= now {
                animation.state = AnimationState::Running;
                self.add_animation_event(
                    key,
                    animation,
                    TransitionOrAnimationEventType::AnimationStart,
                    now,
                    pipeline_id,
                );
            }
        }

        for transition in set.transitions.iter_mut() {
            if transition.state == AnimationState::Pending && transition.start_time <= now {
                transition.state = AnimationState::Running;
                self.add_transition_event(
                    key,
                    transition,
                    TransitionOrAnimationEventType::TransitionStart,
                    now,
                    pipeline_id,
                );
            }
        }
    }

    /// Walk through the list of running animations and remove all of the ones that
    /// have ended.
    fn finish_running_animations(
        &self,
        key: &AnimationSetKey,
        set: &mut ElementAnimationSet,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        for animation in set.animations.iter_mut() {
            if animation.state == AnimationState::Running && animation.has_ended(now) {
                animation.state = AnimationState::Finished;
                set.dirty = true;
                if animation.is_script {
                    // Web-Animations API entries do not fire CSS animation events;
                    // notify the owning script Animation object so it can latch
                    // the finished state and fire its own finish event.
                    self.notify_script_animation_finished(&animation.name);
                    continue;
                }
                self.add_animation_event(
                    key,
                    animation,
                    TransitionOrAnimationEventType::AnimationEnd,
                    now,
                    pipeline_id,
                );
            }
        }

        for transition in set.transitions.iter_mut() {
            if transition.state == AnimationState::Running && transition.has_ended(now) {
                transition.state = AnimationState::Finished;
                set.dirty = true;
                self.add_transition_event(
                    key,
                    transition,
                    TransitionOrAnimationEventType::TransitionEnd,
                    now,
                    pipeline_id,
                );
            }
        }
    }

    /// Send events for canceled animations. Currently this only handles canceled
    /// transitions, but eventually this should handle canceled CSS animations as
    /// well.
    fn handle_canceled_animations(
        &self,
        key: &AnimationSetKey,
        set: &mut ElementAnimationSet,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        for transition in &set.transitions {
            if transition.state == AnimationState::Canceled {
                self.add_transition_event(
                    key,
                    transition,
                    TransitionOrAnimationEventType::TransitionCancel,
                    now,
                    pipeline_id,
                );
            }
        }

        for animation in &set.animations {
            if animation.state == AnimationState::Canceled {
                self.add_animation_event(
                    key,
                    animation,
                    TransitionOrAnimationEventType::AnimationCancel,
                    now,
                    pipeline_id,
                );
            }
        }

        set.clear_canceled_animations();
    }

    fn handle_new_animations(
        &self,
        key: &AnimationSetKey,
        set: &mut ElementAnimationSet,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        for animation in set.animations.iter_mut() {
            animation.is_new = false;
        }

        for transition in set.transitions.iter_mut() {
            if transition.is_new {
                self.add_transition_event(
                    key,
                    transition,
                    TransitionOrAnimationEventType::TransitionRun,
                    now,
                    pipeline_id,
                );
                transition.is_new = false;
            }
        }
    }

    /// Ensure that all nodes with new animations are rooted. This should be called
    /// immediately after a restyle, to ensure that these addresses are still valid.
    fn root_newly_animating_dom_nodes(
        &self,
        sets: &style::FxHashMap<AnimationSetKey, ElementAnimationSet>,
    ) {
        let mut rooted_nodes = self.rooted_animation_nodes.borrow_mut();
        for (key, set) in sets.iter() {
            let opaque_node = key.node;
            if rooted_nodes.contains_key(&NoTrace(opaque_node)) {
                continue;
            }

            if set.animations.iter().any(|animation| animation.is_new) ||
                set.transitions.iter().any(|transition| transition.is_new)
            {
                root_node_and_mark_as_having_animated(&mut rooted_nodes, opaque_node);
            }
        }
    }

    // Unroot any nodes that we have rooted but are no longer tracking animations for.
    fn unroot_unused_nodes(&self, sets: &style::FxHashMap<AnimationSetKey, ElementAnimationSet>) {
        let pending_events = self.pending_events.borrow();
        let nodes: style::FxHashSet<OpaqueNode> = sets.keys().map(|key| key.node).collect();
        let pending_nodes: style::FxHashSet<OpaqueNode> =
            pending_events.iter().map(|event| event.node).collect();
        self.rooted_animation_nodes
            .borrow_mut()
            .retain(|node, _| nodes.contains(&node.0) || pending_nodes.contains(&node.0));
    }

    fn add_transition_event(
        &self,
        key: &AnimationSetKey,
        transition: &Transition,
        event_type: TransitionOrAnimationEventType,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        // Calculate the `elapsed-time` property of the event and take the absolute
        // value to prevent -0 values.
        let elapsed_time = match event_type {
            TransitionOrAnimationEventType::TransitionRun |
            TransitionOrAnimationEventType::TransitionStart => transition
                .property_animation
                .duration
                .min((-transition.delay).max(0.)),
            TransitionOrAnimationEventType::TransitionEnd => transition.property_animation.duration,
            TransitionOrAnimationEventType::TransitionCancel => {
                (now - transition.start_time).max(0.)
            },
            _ => unreachable!(),
        }
        .abs();

        self.pending_events
            .borrow_mut()
            .push(TransitionOrAnimationEvent {
                pipeline_id,
                event_type,
                node: key.node,
                pseudo_element: key.pseudo_element,
                property_or_animation_name: transition
                    .property_animation
                    .property_id()
                    .name()
                    .into(),
                elapsed_time,
            });
    }

    fn add_animation_event(
        &self,
        key: &AnimationSetKey,
        animation: &Animation,
        event_type: TransitionOrAnimationEventType,
        now: f64,
        pipeline_id: PipelineId,
    ) {
        let iteration_index = match animation.iteration_state {
            KeyframesIterationState::Finite(current, _) |
            KeyframesIterationState::Infinite(current) => current,
        };

        let active_duration = match animation.iteration_state {
            KeyframesIterationState::Finite(_, max) => max * animation.duration,
            KeyframesIterationState::Infinite(_) => f64::MAX,
        };

        // Calculate the `elapsed-time` property of the event and take the absolute
        // value to prevent -0 values.
        let elapsed_time = match event_type {
            TransitionOrAnimationEventType::AnimationStart => {
                (-animation.delay).max(0.).min(active_duration)
            },
            TransitionOrAnimationEventType::AnimationIteration => {
                iteration_index * animation.duration
            },
            TransitionOrAnimationEventType::AnimationEnd => {
                (iteration_index * animation.duration) + animation.current_iteration_duration()
            },
            TransitionOrAnimationEventType::AnimationCancel => {
                (iteration_index * animation.duration) + (now - animation.started_at).max(0.)
            },
            _ => unreachable!(),
        }
        .abs();

        self.pending_events
            .borrow_mut()
            .push(TransitionOrAnimationEvent {
                pipeline_id,
                event_type,
                node: key.node,
                pseudo_element: key.pseudo_element,
                property_or_animation_name: animation.name.clone(),
                elapsed_time,
            });
    }

    /// An implementation of the final steps of
    /// <https://drafts.csswg.org/web-animations-1/#update-animations-and-send-events>.
    pub(crate) fn send_pending_events(&self, window: &Window, cx: &mut js::context::JSContext) {
        // > 4. Let events to dispatch be a copy of doc’s pending animation event queue.
        // > 5. Clear doc’s pending animation event queue.
        //
        // Take all of the events here, in case sending one of these events
        // triggers adding new events by forcing a layout.
        // 7. Dispatch each of the events in events to dispatch at their corresponding
        // target using the order established in the previous step.
        // Fire queued Web-Animations API finish events on their Animation objects.
        // Run pending play and pause tasks that were scheduled while the
        // animation had no active timeline: they could not complete until a
        // timeline became available. Take a snapshot since completion can
        // mutate the script animation registry.
        let script_pending: Vec<_> = self
            .script_animations
            .borrow()
            .iter()
            .map(|(animation, effect)| (animation.clone(), effect.clone()))
            .collect();
        for (animation, _) in script_pending {
            animation.complete_pending_ready_task_if_possible(cx);
        }

        let script_ready = std::mem::take(&mut *self.pending_script_ready.safe_borrow_mut(cx.no_gc()));
        for animation in script_ready {
            animation.resolve_ready_promise(cx);
        }

        // Dispatch finish events whose promises were resolved in an earlier
        // task. Splitting promise resolution from event dispatch gives promise
        // reactions a microtask checkpoint in which they can install listeners.
        let script_finish_events =
            std::mem::take(&mut *self.pending_script_finish_events.safe_borrow_mut(cx.no_gc()));
        for (animation, timeline_time_ms) in script_finish_events {
            if animation.play_state_for_replacement() == AnimationPlayState::Finished {
                Self::fire_script_playback_event(
                    window,
                    cx,
                    &animation,
                    stylo_atoms::atom!("finish"),
                    timeline_time_ms,
                );
            }
        }

        // Remove events fire after the already-queued finish events: the spec
        // sorts playback events by scheduled event time, and removals are
        // always scheduled after the finishes that triggered them.
        let script_remove_events =
            std::mem::take(&mut *self.pending_script_remove_events.safe_borrow_mut(cx.no_gc()));
        for (animation, timeline_time_ms) in script_remove_events {
            Self::fire_script_playback_event(
                window,
                cx,
                &animation,
                stylo_atoms::atom!("remove"),
                timeline_time_ms,
            );
        }

        let script_finishes = std::mem::take(&mut *self.pending_script_finishes.safe_borrow_mut(cx.no_gc()));
        for (animation, synchronously_notified, timeline_time_ms) in script_finishes {
            // Asynchronous finish notification is canceled if the animation
            // leaves the finished state before the notification flush. A
            // synchronously notified finish() remains queued even across such
            // a later state change; its promise was already resolved inline.
            if !synchronously_notified &&
                animation.play_state_for_replacement() != AnimationPlayState::Finished
            {
                continue;
            }
            animation.latch_finished_state();
            animation.resolve_finished_promise(cx);
            if synchronously_notified {
                Self::fire_script_playback_event(
                    window,
                    cx,
                    &animation,
                    stylo_atoms::atom!("finish"),
                    timeline_time_ms,
                );
            } else {
                self.pending_script_finish_events
                    .safe_borrow_mut(cx.no_gc())
                    .push((animation, timeline_time_ms));
            }
        }
        if !self.pending_script_finish_events.borrow().is_empty() {
            self.schedule_script_event_flush(window);
        }
        self.remove_replaced_script_animations(window, cx);

        let script_cancels = std::mem::take(&mut *self.pending_script_cancels.safe_borrow_mut(cx.no_gc()));
        for (animation, effect, timeline_time_ms) in script_cancels {
            use crate::dom::bindings::inheritance::Castable;
            Self::fire_script_playback_event(
                window,
                cx,
                &animation,
                stylo_atoms::atom!("cancel"),
                timeline_time_ms,
            );
            // Script may have reused the animation after cancel() but before
            // this event flush. That reuse creates a fresh representation, so
            // unregistering here would cancel the reuse rather than the old
            // animation. Only unregister while the animation remains idle.
            if animation.play_state_for_replacement() == AnimationPlayState::Idle {
                unregister_script_animation(&effect, &animation);
            }
        }

        let events = std::mem::take(&mut *self.pending_events.safe_borrow_mut(cx.no_gc()));
        if events.is_empty() {
            return;
        }

        // > 6. Perform a stable sort of the animation events in events to dispatch as follows:
        // >    1. Sort the events by their scheduled event time such that events that were
        // >       scheduled to occur earlier sort before events scheduled to occur later, and
        // >       events whose scheduled event time is unresolved sort before events with a
        // >       resolved scheduled event time.
        // >    2. Within events with equal scheduled event times, sort by their composite
        // >       order.
        //
        // TODO: Sorting of animation events isn't done yet.

        for event in events.into_iter() {
            // We root the node here to ensure that sending this event doesn't
            // unroot it as a side-effect.
            let node = match self
                .rooted_animation_nodes
                .borrow()
                .get(&NoTrace(event.node))
            {
                Some(node) => DomRoot::from_ref(&**node),
                None => {
                    warn!("Tried to send an event for an unrooted node");
                    continue;
                },
            };

            let event_atom = match event.event_type {
                TransitionOrAnimationEventType::AnimationEnd => atom!("animationend"),
                TransitionOrAnimationEventType::AnimationStart => atom!("animationstart"),
                TransitionOrAnimationEventType::AnimationCancel => atom!("animationcancel"),
                TransitionOrAnimationEventType::AnimationIteration => atom!("animationiteration"),
                TransitionOrAnimationEventType::TransitionCancel => atom!("transitioncancel"),
                TransitionOrAnimationEventType::TransitionEnd => atom!("transitionend"),
                TransitionOrAnimationEventType::TransitionRun => atom!("transitionrun"),
                TransitionOrAnimationEventType::TransitionStart => atom!("transitionstart"),
            };
            let parent = EventInit {
                bubbles: true,
                cancelable: false,
                composed: false,
            };

            let property_or_animation_name =
                TracedDOMString::from(event.property_or_animation_name).root();
            let pseudo_element = event
                .pseudo_element
                .map_or_else(DOMString::new, |pseudo_element| {
                    DOMString::from(pseudo_element.to_css_string())
                });
            let elapsed_time = Finite::new(event.elapsed_time as f32).unwrap();
            let window = node.owner_window();

            if event.event_type.is_transition_event() {
                let event_init = TransitionEventInit {
                    parent,
                    propertyName: property_or_animation_name,
                    elapsedTime: elapsed_time,
                    pseudoElement: pseudo_element,
                };
                TransitionEvent::new(cx, &window, event_atom, &event_init)
                    .upcast::<Event>()
                    .fire(cx, node.upcast());
            } else {
                let event_init = AnimationEventInit {
                    parent,
                    animationName: property_or_animation_name,
                    elapsedTime: elapsed_time,
                    pseudoElement: pseudo_element,
                };
                AnimationEvent::new(cx, &window, event_atom, &event_init)
                    .upcast::<Event>()
                    .fire(cx, node.upcast());
            }
        }

        if self.pending_events.borrow().is_empty() {
            self.handle_animation_presence_or_pending_events_change(window);
        }
    }
}

/// The type of transition event to trigger. These are defined by
/// CSS Transitions § 6.1 and CSS Animations § 4.2
#[derive(Clone, Debug, Deserialize, JSTraceable, MallocSizeOf, Serialize)]
pub(crate) enum TransitionOrAnimationEventType {
    /// "The transitionrun event occurs when a transition is created (i.e., when it
    /// is added to the set of running transitions)."
    TransitionRun,
    /// "The transitionstart event occurs when a transition’s delay phase ends."
    TransitionStart,
    /// "The transitionend event occurs at the completion of the transition. In the
    /// case where a transition is removed before completion, such as if the
    /// transition-property is removed, then the event will not fire."
    TransitionEnd,
    /// "The transitioncancel event occurs when a transition is canceled."
    TransitionCancel,
    /// "The animationstart event occurs at the start of the animation. If there is
    /// an animation-delay then this event will fire once the delay period has expired."
    AnimationStart,
    /// "The animationiteration event occurs at the end of each iteration of an
    /// animation, except when an animationend event would fire at the same time."
    AnimationIteration,
    /// "The animationend event occurs when the animation finishes"
    AnimationEnd,
    /// "The animationcancel event occurs when the animation stops running in a way
    /// that does not fire an animationend event..."
    AnimationCancel,
}

impl TransitionOrAnimationEventType {
    /// Whether or not this event is a transition-related event.
    pub(crate) fn is_transition_event(&self) -> bool {
        match *self {
            Self::TransitionRun |
            Self::TransitionEnd |
            Self::TransitionCancel |
            Self::TransitionStart => true,
            Self::AnimationEnd |
            Self::AnimationIteration |
            Self::AnimationStart |
            Self::AnimationCancel => false,
        }
    }
}

#[derive(Deserialize, JSTraceable, MallocSizeOf, Serialize)]
/// A transition or animation event.
pub(crate) struct TransitionOrAnimationEvent {
    /// The pipeline id of the layout task that sent this message.
    #[no_trace]
    pub(crate) pipeline_id: PipelineId,
    /// The type of transition event this should trigger.
    pub(crate) event_type: TransitionOrAnimationEventType,
    /// The address of the node which owns this transition.
    #[no_trace]
    pub(crate) node: OpaqueNode,
    /// The pseudo element for this transition or animation, if applicable.
    #[no_trace]
    pub(crate) pseudo_element: Option<PseudoElement>,
    /// The name of the property that is transitioning (in the case of a transition)
    /// or the name of the animation (in the case of an animation).
    #[no_trace]
    pub(crate) property_or_animation_name: Atom,
    /// The elapsed time property to send with this transition event.
    pub(crate) elapsed_time: f64,
}

/// Inserts [opaque_node] into [rooted_nodes], if it isn't already present. This should be
/// called immediately after a restyle, to ensure that these addresses are still valid.
fn root_node_and_mark_as_having_animated(
    rooted_nodes: &mut FxHashMap<NoTrace<OpaqueNode>, Dom<Node>>,
    opaque_node: OpaqueNode,
) {
    #[expect(unsafe_code)]
    rooted_nodes.entry(NoTrace(opaque_node)).or_insert_with(|| {
        // SAFETY: This should be safe as this method is run directly after layout,
        // which should not remove any nodes.
        let address = UntrustedNodeAddress(opaque_node.0 as *const c_void);
        let node = unsafe { DomRoot::from_ref(&*from_untrusted_node_address(address)) };
        node.set_flag(NodeFlags::HAS_EVER_ANIMATED, true);
        node.as_traced()
    });
}

/// The next identity for a script-driven animation within the process.
static SCRIPT_ANIMATION_ID: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

fn compiled_playback_rate(playback_rate: f64) -> f64 {
    // Nonzero rates can be represented by scaling the forward-time compiled
    // duration. Negative rates additionally invert the compiled direction.
    // Zero rates use a separate frozen-state path, so their compiled scaling is
    // irrelevant.
    if playback_rate.is_finite() && playback_rate != 0.0 {
        playback_rate.abs()
    } else {
        1.0
    }
}

fn compiled_composition(
    composite: crate::dom::bindings::codegen::Bindings::KeyframeEffectBinding::CompositeOperation,
) -> AnimationComposition {
    use crate::dom::bindings::codegen::Bindings::KeyframeEffectBinding::CompositeOperation;
    match composite {
        CompositeOperation::Replace => AnimationComposition::Replace,
        CompositeOperation::Add => AnimationComposition::Add,
        CompositeOperation::Accumulate => AnimationComposition::Accumulate,
    }
}

fn compiled_keyframe_composition(
    composite: script_bindings::codegen::GenericBindings::KeyframeEffectBinding::CompositeOperationOrAuto,
) -> Option<AnimationComposition> {
    use script_bindings::codegen::GenericBindings::KeyframeEffectBinding::CompositeOperationOrAuto;
    match composite {
        CompositeOperationOrAuto::Replace => Some(AnimationComposition::Replace),
        CompositeOperationOrAuto::Add => Some(AnimationComposition::Add),
        CompositeOperationOrAuto::Accumulate => Some(AnimationComposition::Accumulate),
        CompositeOperationOrAuto::Auto => None,
    }
}

fn compiled_direction(
    direction: crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::PlaybackDirection,
    playback_rate: f64,
) -> AnimationDirection {
    use crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::PlaybackDirection;
    let forward = match direction {
        PlaybackDirection::Normal => AnimationDirection::Normal,
        PlaybackDirection::Reverse => AnimationDirection::Reverse,
        PlaybackDirection::Alternate => AnimationDirection::Alternate,
        PlaybackDirection::Alternate_reverse => AnimationDirection::AlternateReverse,
    };
    if playback_rate >= 0.0 {
        return forward;
    }
    match forward {
        AnimationDirection::Normal => AnimationDirection::Reverse,
        AnimationDirection::Reverse => AnimationDirection::Normal,
        AnimationDirection::Alternate => AnimationDirection::AlternateReverse,
        AnimationDirection::AlternateReverse => AnimationDirection::Alternate,
        _ => AnimationDirection::Normal,
    }
}

/// Register a script-driven (Web-Animations API) animation with the document's
/// animation machinery: the keyframes and timing are packaged into a
/// [`ScriptAnimationInput`] inserted into the shared animation set, where the
/// next restyle compiles it into a real stylo animation (see
/// `compile_script_inputs`).
pub(crate) fn register_script_animation(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    register_script_animation_with_timing_override(effect, animation, None, false);
}

#[expect(unsafe_code)]
fn register_script_animation_with_timing_override(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
    timing_override: Option<(f64, Option<f64>, KeyframesIterationState)>,
    force_recompile: bool,
) {
    use crate::dom::bindings::inheritance::Castable;

    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();

    // Track the script-side objects so they stay alive and can be controlled.
    // Replaying an already-registered animation must reuse its pending input or
    // compiled entry; adding a second entry would leave an uncontrolled copy of
    // the same keyframes behind. Keyframe replacement is the exception: it has
    // already removed the old representation and must compile the replacement.
    let already_registered = {
        let mut animations = manager.script_animations.borrow_mut();
        let already_registered = animations
            .iter()
            .any(|(a, _)| std::ptr::eq(&**a, animation));
        if !already_registered {
            animations.push((Dom::from_ref(animation), Dom::from_ref(effect)));
        }
        already_registered
    };
    if already_registered && timing_override.is_none() && !force_recompile {
        return;
    }

    // Even a script animation with no target or no animatable keyframes has a
    // clock that can reach its finished state. Arm the frame machinery before
    // the compilation-only early returns below; `update_for_new_timeline_value`
    // clears this presence again once no script animation is running.
    manager.update_running_animations_presence(window, true);

    let Some(target) = crate::dom::keyframeeffect::script_effect_target(effect) else {
        return;
    };

    // Build the keyframe steps: distribute unspecified offsets evenly across
    // the keyframes per <https://drafts.csswg.org/web-animations-1/#keyframes>.
    let keyframe_effect = effect.downcast::<crate::dom::types::KeyframeEffect>();
    let Some(keyframe_effect) = keyframe_effect else {
        return;
    };

    let shared_lock = document.style_shared_author_lock();
    let mut parsed_steps: Vec<(
        Option<f64>,
        servo_arc::Arc<Locked<style::properties::PropertyDeclarationBlock>>,
        Option<TimingFunction>,
        Option<AnimationComposition>,
    )> = Vec::new();
    {
        let keyframes = keyframe_effect.keyframes_for_sampling();
        let computed_offsets =
            crate::dom::keyframeeffect::compute_missing_keyframe_offsets(&keyframes);
        for (keyframe, computed_offset) in keyframes.iter().zip(computed_offsets.iter()) {
            if keyframe.declarations.is_empty() {
                continue;
            }
            // Merge the per-property blocks into a single declaration block
            // for this keyframe.
            let mut merged = style::properties::PropertyDeclarationBlock::default();
            for declaration in keyframe.declarations.iter() {
                let importance = style::properties::Importance::Normal;
                for decl in declaration.block.normal_declaration_iter() {
                    merged.push(decl.clone(), importance);
                }
            }
            // Per web-animations keyframe processing, a keyframe may specify
            // its own easing function. Stylo's keyframe model carries this as
            // an animation-timing-function declaration inside the keyframe
            // block, so inject one here. The initial "linear" value means no
            // keyframe-specific easing was given; storing it explicitly would
            // incorrectly shadow the effect-level easing.
            let mut keyframe_timing_function = None;
            if keyframe.easing_function.str() != "linear" {
                use cssparser::Parser;
                use style::parser::Parse;
                use style::properties::generated::PropertyDeclaration;
                use style::properties::PropertyId;
                use style::properties::NonCustomPropertyId;
                use style::stylesheets::CssRuleType;
                use style::values::specified::TimingFunction as SpecifiedTimingFunction;
                use style_traits::ParsingMode;

                let easing = keyframe.easing_function.str();
                let urlextradata = document.url().into_url().into();
                let mut parser_context = crate::css::css::parser_context_for_document(
                    &document,
                    CssRuleType::Style,
                    ParsingMode::DEFAULT,
                    &urlextradata,
                );
                let property_id = PropertyId::NonCustom(
                    NonCustomPropertyId::from(style::properties::LonghandId::AnimationTimingFunction),
                );
                let mut declaration = style::properties::SourcePropertyDeclaration::default();
                keyframe_timing_function = {
                    let mut function_parser = Parser::new(&easing);
                    function_parser
                        .parse_entirely(|input| {
                            SpecifiedTimingFunction::parse(&parser_context, input)
                        })
                        .ok()
                        .map(|timing_function| {
                            timing_function.to_computed_value_without_context()
                        })
                };
                let mut parser = Parser::new(&easing);
                if parser
                    .parse_entirely(|input| {
                        PropertyDeclaration::parse_into(
                            &mut declaration,
                            property_id,
                            &mut parser_context,
                            input,
                        )
                    })
                    .is_ok()
                {
                    let importance = style::properties::Importance::Normal;
                    let mut easing_block = style::properties::PropertyDeclarationBlock::new();
                    easing_block.extend(declaration.drain(), importance);
                    for decl in easing_block.normal_declaration_iter() {
                        merged.push(decl.clone(), importance);
                    }
                }
                let _ = &mut parser_context;
            }
            parsed_steps.push((
                *computed_offset,
                servo_arc::Arc::new(shared_lock.wrap(merged)),
                keyframe_timing_function,
                compiled_keyframe_composition(keyframe.composite),
            ));
        }
    }

    if parsed_steps.is_empty() {
        return;
    }

    let steps: Vec<(f64, _, _, _)> = parsed_steps
        .into_iter()
        .map(|(offset, block, timing, composition)| {
            (offset.unwrap_or(0.0), block, timing, composition)
        })
        .collect();

    // Map the effect timing onto the stylo animation timing model.
    let (start_delay_ms, duration_ms, iteration_count, fill_mode) = effect.timing_for_sampling();
    let iteration_start = effect.iteration_start_for_sampling();
    let (direction, easing) = effect.direction_easing_for_sampling();
    let playback_rate = compiled_playback_rate(animation.playback_rate_for_timing());
    let duration_seconds = (duration_ms / 1000.0 / playback_rate).max(0.0001);
    let delay_seconds = start_delay_ms / 1000.0 / playback_rate;
    let initial_iteration = iteration_start.floor();
    let iteration_state = if iteration_count.is_infinite() {
        KeyframesIterationState::Infinite(initial_iteration)
    } else {
        KeyframesIterationState::Finite(
            initial_iteration,
            iteration_start + iteration_count.max(0.0),
        )
    };
    let stylo_fill_mode = match fill_mode {
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::None |
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Auto => {
            AnimationFillMode::None
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Backwards => {
            AnimationFillMode::Backwards
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Forwards => {
            AnimationFillMode::Forwards
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Both => {
            AnimationFillMode::Both
        },
    };

    let id = SCRIPT_ANIMATION_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    animation.set_script_animation_id(id);
    let fractional_iteration_start = iteration_start - iteration_start.floor();
    let started_at = document.current_animation_timeline_value() + delay_seconds -
        fractional_iteration_start * duration_seconds;
    let mut input = ScriptAnimationInput {
        id,
        steps,
        composition: compiled_composition(keyframe_effect.composite_for_sampling()),
        accumulate_iterations: keyframe_effect.accumulates_iterations_for_sampling(),
        duration: duration_seconds,
        delay: delay_seconds,
        iteration_state,
        iteration_start,
        fill_mode: stylo_fill_mode,
        direction: compiled_direction(direction, animation.playback_rate_for_timing()),
        timing_function: easing,
        started_at,
        cancelled: false,
        replaced_removed: false,
        paused_progress: None,
    };
    if let Some((started_at, paused_progress, preserved_iteration_state)) = timing_override {
        input.started_at = started_at;
        input.paused_progress = paused_progress;
        input.iteration_state = preserved_iteration_state;
    }

    // Insert into the shared animation set for the target node, dirty the node
    // so a restyle compiles it, and arm the tick machinery.
    let node = target.upcast::<crate::dom::types::Node>();
    let key = AnimationSetKey::new_for_non_pseudo(node.to_opaque());
    {
        let mut sets = manager.sets.sets.write();
        let set = sets.entry(key).or_default();
        set.script_inputs.push(input);
        set.dirty = true;
    }
    manager
        .sets
        .has_script_inputs
        .store(true, std::sync::atomic::Ordering::Relaxed);
    node.set_flag(crate::dom::node::NodeFlags::HAS_EVER_ANIMATED, true);
    manager
        .rooted_animation_nodes
        .borrow_mut()
        .insert(NoTrace(node.to_opaque()), Dom::from_ref(node));
    // Dirty synchronously as well as arming the tick machinery. Queries such as
    // getComputedStyle can force a style flush before the next animation tick,
    // and keyframe replacement must be visible in that flush.
    // SAFETY: this only propagates dirty flags through the DOM and does not
    // allocate or otherwise trigger garbage collection while the token is live.
    let no_gc = unsafe { NoGC::new() };
    node.dirty(&no_gc, NodeDamage::Style);
    manager.update_running_animations_presence(window, true);
}

/// Replace the keyframes of a registered script animation in either its
/// pending input or its compiled stylo representation. The old representation
/// must be removed before re-registration because stylo intentionally skips a
/// pending input when a compiled entry with the same script animation name
/// already exists.
pub(crate) fn replace_script_animation_keyframes(effect: &crate::dom::types::AnimationEffect) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    let registration = {
        let animations = manager.script_animations.borrow();
        animations
            .iter()
            .find(|(_animation, registered_effect)| std::ptr::eq(&**registered_effect, effect))
            .map(|(animation, _effect)| (animation.as_rooted(), animation.script_animation_id()))
    };
    let Some((animation, script_animation_id)) = registration else {
        return;
    };
    let timing_override =
        manager.remove_script_animation_for_keyframe_replacement(script_animation_id);
    register_script_animation_with_timing_override(effect, &animation, timing_override, true);
}

/// Propagate dynamic timing updates from a script `AnimationEffect` into the
/// pending or compiled stylo representation of its owning animation.
pub(crate) fn update_script_animation_timing(
    effect: &crate::dom::types::AnimationEffect,
    cx: Option<&mut js::context::JSContext>,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    let registration = {
        let animations = manager.script_animations.borrow();
        animations
            .iter()
            .find(|(_animation, registered_effect)| std::ptr::eq(&**registered_effect, effect))
            .map(|(animation, _effect)| {
                (
                    animation.clone(),
                    animation.script_animation_id(),
                    animation.playback_rate_for_timing(),
                )
            })
    };
    let Some((animation, script_animation_id, playback_rate)) = registration else {
        return;
    };

    let (start_delay_ms, duration_ms, iteration_count, fill_mode) = effect.timing_for_sampling();
    let (direction, easing) = effect.direction_easing_for_sampling();
    let fill_mode = match fill_mode {
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::None |
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Auto => {
            AnimationFillMode::None
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Backwards => {
            AnimationFillMode::Backwards
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Forwards => {
            AnimationFillMode::Forwards
        },
        crate::dom::bindings::codegen::Bindings::AnimationEffectBinding::FillMode::Both => {
            AnimationFillMode::Both
        },
    };
    let direction = compiled_direction(direction, playback_rate);
    manager.update_script_animation_timing(
        script_animation_id,
        (duration_ms / 1000.0 / compiled_playback_rate(playback_rate)).max(0.0001),
        start_delay_ms / 1000.0 / compiled_playback_rate(playback_rate),
        iteration_count,
        effect.iteration_start_for_sampling(),
        fill_mode,
        direction,
        easing,
    );
    animation.update_finished_state_after_timing_mutation(cx);
}

/// Update the registration after a pause/finish transition. Registration is
/// retained while paused or fill-holding so the held value keeps sampling;
/// cancel is what unregisters.
pub(crate) fn update_script_animation(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    // Pause: keep registered (the held time still needs applying). Finish:
    // keep registered as well since fill:forwards must keep the end state.
    //
    // If this mutation returned the animation to the running state (for
    // example seeking back out of the finished state), the frame machinery
    // must be armed here. Otherwise whether the clock advances again depends
    // on a race with the pump disarm in the next frame update: with no other
    // animating content, no further frame would ever observe the running
    // state, and the animation could never finish again.
    use crate::dom::bindings::codegen::Bindings::AnimationBinding::AnimationPlayState;
    if animation.play_state_for_replacement() == AnimationPlayState::Running &&
        animation.playback_rate_for_timing() != 0.0
    {
        let window = effect.window();
        window
            .Document()
            .animation_manager()
            .update_running_animations_presence(&window, true);
    }
}

/// Queue a script animation's ready-promise resolution for the next
/// animation-event flush. Servo's play/pause operations complete synchronously,
/// so the flush is the first spec-like asynchronous point at which the promise
/// can be resolved with a JSContext.
pub(crate) fn queue_script_ready(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    let mut pending = manager.pending_script_ready.borrow_mut();
    if !pending.iter().any(|a| std::ptr::eq(&**a, animation)) {
        pending.push(Dom::from_ref(animation));
    }
    drop(pending);
    manager.update_running_animations_presence(window, true);
    manager.schedule_script_event_flush(window);
}

/// Queue a script animation's finish event and promise resolution for the
/// next animation-event flush.
pub(crate) fn queue_script_finish(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
    synchronously_notified: bool,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    let timeline_time_ms = window.Document().current_animation_timeline_value() * 1000.0;
    let mut pending = manager.pending_script_finishes.borrow_mut();
    if let Some((_, synchronous, scheduled_time_ms)) = pending
        .iter_mut()
        .find(|(a, _, _)| std::ptr::eq(&**a, animation))
    {
        *synchronous |= synchronously_notified;
        if synchronously_notified {
            *scheduled_time_ms = timeline_time_ms;
        }
    } else {
        pending.push((Dom::from_ref(animation), synchronously_notified, timeline_time_ms));
    }
    drop(pending);
    manager.update_running_animations_presence(window, true);
    manager.schedule_script_event_flush(window);
}

/// Queue a script animation's cancel event for the next animation-event flush.
/// The unregistration is deferred to the flush (see `send_pending_events`) so
/// the tick machinery stays armed until the cancel event is delivered.
pub(crate) fn queue_script_cancel(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    let mut pending = manager.pending_script_cancels.borrow_mut();
    if !pending.iter().any(|(a, _, _)| std::ptr::eq(&**a, animation)) {
        let timeline_time_ms = window.Document().current_animation_timeline_value() * 1000.0;
        pending.push((Dom::from_ref(animation), Dom::from_ref(effect), timeline_time_ms));
    }
    drop(pending);
    manager.update_running_animations_presence(window, true);
    manager.schedule_script_event_flush(window);
}

/// Stop tracking a canceled script animation immediately while leaving its
/// visual representation cancellation to the normal lifecycle. Reusing the
/// animation before the cancel-event flush must register a fresh input rather
/// than resurrecting a representation that may already have been dropped.
pub(crate) fn untrack_script_animation(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    manager
        .script_animations
        .borrow_mut()
        .retain(|(a, _)| !std::ptr::eq(&**a, animation));
}

pub(crate) fn unregister_script_animation(
    effect: &crate::dom::types::AnimationEffect,
    animation: &crate::dom::types::Animation,
) {
    let window = effect.window();
    let document = window.Document();
    let manager = document.animation_manager();
    manager.remove_script_animation_for_keyframe_replacement(animation.script_animation_id());
    manager
        .script_animations
        .borrow_mut()
        .retain(|(a, _)| !std::ptr::eq(&**a, animation));
    let still_running = manager.running_animation_count() > 0 ||
        !manager.script_animations.borrow().is_empty();
    manager.update_running_animations_presence(window, still_running);
}
