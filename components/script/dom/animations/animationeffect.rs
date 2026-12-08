/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use cssparser::Parser;
use dom_struct::dom_struct;
use script_bindings::cell::DomRefCell;
use script_bindings::codegen::GenericBindings::AnimationEffectBinding::{
    AnimationEffectMethods, ComputedEffectTiming, EffectTiming, FillMode, OptionalEffectTiming,
    PlaybackDirection,
};
use script_bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use script_bindings::error::{Error, Fallible};
use script_bindings::num::Finite;
use script_bindings::reflector::Reflector;
use script_bindings::dom::MutNullableDom;
use script_bindings::root::{Dom, DomRoot};
use script_bindings::str::DOMString;
use style::parser::Parse;
use style::stylesheets::CssRuleType;
use style::values::generics::easing::{BeforeFlag, TimingKeyword};
use style::values::specified::TimingFunction;
use style_traits::{ParsingMode, ToCss};

use crate::css::css::parser_context_for_document;
use crate::dom::Window;
use crate::dom::bindings::codegen::UnionTypes::UnrestrictedDoubleOrString;

/// <https://drafts.csswg.org/web-animations-1/#animationeffect>
#[dom_struct]
pub(crate) struct AnimationEffect {
    reflector: Reflector,

    /// The window that this `AnimationEffect` was constructed in.
    window: Dom<Window>,

    specified_timing_properties: DomRefCell<SpecifiedTimingProperties>,

    /// The animation this effect is currently associated with. An effect can
    /// only be the associated effect of a single animation at a time
    /// (<https://drafts.csswg.org/web-animations-1/#set-the-associated-effect>).
    associated_animation: MutNullableDom<crate::dom::types::Animation>,
}

#[derive(Clone, JSTraceable, MallocSizeOf)]
struct SpecifiedTimingProperties {
    /// <https://drafts.csswg.org/web-animations-1/#start-delay>
    start_delay: Finite<f64>,

    /// <https://drafts.csswg.org/web-animations-1/#end-delay>
    end_delay: Finite<f64>,

    /// <https://drafts.csswg.org/web-animations-1/#fill-mode>
    fill_mode: FillMode,

    /// <https://drafts.csswg.org/web-animations-1/#iteration-count>
    iteration_count: f64,

    /// <https://drafts.csswg.org/web-animations-1/#iteration-start>
    iteration_start: Finite<f64>,

    /// <https://drafts.csswg.org/web-animations-1/#iteration-duration>
    iteration_duration: IterationDurationOrAuto,

    /// <https://drafts.csswg.org/web-animations-1/#playback-direction>
    playback_direction: PlaybackDirection,

    /// <https://drafts.csswg.org/css-easing-2/#easing-function>
    #[no_trace]
    easing_function: TimingFunction,
}

impl AnimationEffect {
    pub(crate) fn new_inherited(window: &Window) -> Self {
        Self {
            reflector: Reflector::new(),
            window: Dom::from_ref(window),

            // The default values of the timing properties specified here don't matter.
            // There is no way to construct a AnimationEffect without subsequently initializing them,
            // even if they're not passed to the constructor.
            specified_timing_properties: DomRefCell::new(SpecifiedTimingProperties {
                start_delay: Default::default(),
                end_delay: Default::default(),
                fill_mode: FillMode::Auto,
                iteration_count: 1.0,
                iteration_start: Default::default(),
                iteration_duration: IterationDurationOrAuto::Auto,
                playback_direction: PlaybackDirection::Normal,
                easing_function: TimingFunction::Keyword(TimingKeyword::Linear),
            }),
            associated_animation: Default::default(),
        }
    }

    /// The animation currently associated with this effect, if any.
    pub(crate) fn associated_animation(&self) -> Option<DomRoot<crate::dom::types::Animation>> {
        self.associated_animation.get()
    }

    /// Record that this effect is now associated with the given animation.
    pub(crate) fn set_associated_animation(&self, animation: &crate::dom::types::Animation) {
        self.associated_animation.set(Some(animation));
    }

    /// Clear this effect's association if it currently points to the given animation.
    pub(crate) fn clear_associated_animation(&self, animation: &crate::dom::types::Animation) {
        if let Some(current) = self.associated_animation.get() {
            if std::ptr::eq(&*current, animation) {
                self.associated_animation.set(None);
            }
        }
    }

    pub(crate) fn window(&self) -> &Window {
        &self.window
    }

    /// Copy the specified timing properties from another effect. Used by the
    /// `KeyframeEffect` copy constructor.
    pub(crate) fn copy_timing_properties_from(&self, source: &AnimationEffect) {
        *self.specified_timing_properties.borrow_mut() =
            source.specified_timing_properties.borrow().clone();
    }

    /// <https://drafts.csswg.org/web-animations-1/#end-time>
    /// The end time of this effect in milliseconds: start delay + active duration + end delay.
    pub(crate) fn end_time_ms(&self) -> f64 {
        let timing = self.specified_timing_properties.borrow();
        let iteration_duration = timing.iteration_duration.computed_value();
        let iteration_count = timing.iteration_count.max(0.0);
        let active_duration = if iteration_duration == 0.0 || iteration_count == 0.0 {
            0.0
        } else {
            iteration_duration * iteration_count
        };
        ((*timing.start_delay) + active_duration + (*timing.end_delay)).max(0.0)
    }

    /// The specified timing properties, for sampling: (start_delay, duration per iteration,
    /// iteration_count, fill_mode) in milliseconds / unitless.
    pub(crate) fn timing_for_sampling(&self) -> (f64, f64, f64, FillMode) {
        let timing = self.specified_timing_properties.borrow();
        (
            *timing.start_delay,
            timing.iteration_duration.computed_value(),
            timing.iteration_count,
            timing.fill_mode,
        )
    }

    /// The specified iteration start, in iterations.
    pub(crate) fn iteration_start_for_sampling(&self) -> f64 {
        *self.specified_timing_properties.borrow().iteration_start
    }

    /// Direction and easing for sampling — the easing is converted to its computed
    /// form here, which is context-free for timing functions.
    pub(crate) fn direction_easing_for_sampling(
        &self,
    ) -> (PlaybackDirection, style::values::computed::TimingFunction) {
        let timing = self.specified_timing_properties.borrow();
        (
            timing.playback_direction,
            timing.easing_function.to_computed_value_without_context(),
        )
    }

    /// Register the owning animation with the document's animation machinery so ticks,
    /// sampling, and restyle scheduling happen while it is playing.
    pub(crate) fn register_with_animation_manager(&self, animation: &crate::dom::types::Animation) {
        crate::dom::document::animation_manager::register_script_animation(self, animation);
    }

    /// Update the registration after a pause/finish state change.
    pub(crate) fn update_animation_manager_registration(&self, animation: &crate::dom::types::Animation) {
        crate::dom::document::animation_manager::update_script_animation(self, animation);
    }

    /// Remove the owning animation from the document's animation machinery.
    pub(crate) fn unregister_from_animation_manager(&self, animation: &crate::dom::types::Animation) {
        crate::dom::document::animation_manager::unregister_script_animation(self, animation);
    }

    /// <https://drafts.csswg.org/web-animations-1/#update-the-timing-properties-of-an-animation-effect>
    pub(crate) fn update_the_timing_properties(
        &self,
        input: &OptionalEffectTiming,
    ) -> Fallible<()> {
        // Step 1. If the iterationStart member of input exists and is less than zero,
        // throw a TypeError and abort this procedure.
        if input
            .iterationStart
            .is_some_and(|iteration_start| *iteration_start < 0.0)
        {
            return Err(Error::Type(
                c"Negative values for iterationStart are not allowed".to_owned(),
            ));
        }

        // Step 2. If the iterations member of input exists, and is less than zero or is the value NaN,
        // throw a TypeError and abort this procedure.
        if input
            .iterations
            .is_some_and(|iterations| iterations < 0.0 || iterations.is_nan())
        {
            return Err(Error::Type(
                c"\"iterations\" must be a positive number".to_owned(),
            ));
        }

        // Step 3. If the duration member of input exists, and is less than zero, is the value NaN,
        // or is a string other than the lowercase auto, throw a TypeError and abort this procedure.
        let Ok(duration) = input
            .duration
            .as_ref()
            .map(|duration| match duration {
                UnrestrictedDoubleOrString::UnrestrictedDouble(double) => {
                    if *double < 0.0 || double.is_nan() {
                        Err(())
                    } else {
                        Ok(IterationDurationOrAuto::Duration(*double))
                    }
                },
                UnrestrictedDoubleOrString::String(string) => {
                    if string == "auto" {
                        Ok(IterationDurationOrAuto::Auto)
                    } else {
                        Err(())
                    }
                },
            })
            .transpose()
        else {
            return Err(Error::Type(
                c"\"duration\" must be a positive number".to_owned(),
            ));
        };

        // Step 4. If the easing member of input exists but cannot be parsed using the <easing-function> production [CSS-EASING-1],
        // throw a TypeError and abort this procedure.
        let Ok(easing) = input
            .easing
            .as_ref()
            .map(|easing| {
                let easing = easing.str();
                let mut parser = Parser::new(&easing);

                // None of these values should matter
                let document = self.window.Document();
                let urlextradata = document.url().into_url().into();
                let parser_context = parser_context_for_document(
                    &document,
                    CssRuleType::Style,
                    ParsingMode::DEFAULT,
                    &urlextradata,
                );
                parser
                    .parse_entirely(|input| TimingFunction::parse(&parser_context, input))
                    .map_err(|_| ())
            })
            .transpose()
        else {
            return Err(Error::Type(
                c"\"easing\" is not a valid timing function".to_owned(),
            ));
        };

        // Step 5. Assign each member that exists in input to the corresponding timing property of effect as follows:
        // delay → start delay
        let mut specified_timing_properties = self.specified_timing_properties.borrow_mut();
        if let Some(start_delay) = input.delay {
            specified_timing_properties.start_delay = start_delay;
        }

        // endDelay → end delay
        if let Some(end_delay) = input.endDelay {
            specified_timing_properties.end_delay = end_delay;
        }

        // fill → fill mode
        if let Some(fill) = input.fill {
            specified_timing_properties.fill_mode = fill;
        }

        // iterationStart → iteration start
        if let Some(iteration_start) = input.iterationStart {
            specified_timing_properties.iteration_start = iteration_start;
        }

        // iterations → iteration count
        if let Some(iterations) = input.iterations {
            specified_timing_properties.iteration_count = iterations;
        }

        // duration → iteration duration
        if let Some(duration) = duration {
            specified_timing_properties.iteration_duration = duration;
        }

        // direction → playback direction
        if let Some(direction) = input.direction {
            specified_timing_properties.playback_direction = direction;
        }

        // easing → easing function
        if let Some(easing) = easing {
            specified_timing_properties.easing_function = easing;
        }
        Ok(())
    }
}

impl AnimationEffectMethods<crate::DomTypeHolder> for AnimationEffect {
    /// <https://drafts.csswg.org/web-animations-1/#dom-animationeffect-gettiming>
    fn GetTiming(&self) -> EffectTiming {
        // > Returns the specified timing properties for this animation effect.
        let specified_timing_properties = self.specified_timing_properties.borrow();
        EffectTiming {
            delay: specified_timing_properties.start_delay,
            direction: specified_timing_properties.playback_direction,
            duration: specified_timing_properties.iteration_duration.into(),
            easing: specified_timing_properties
                .easing_function
                .to_css_string()
                .into(),
            endDelay: specified_timing_properties.end_delay,
            fill: specified_timing_properties.fill_mode,
            iterationStart: specified_timing_properties.iteration_start,
            iterations: specified_timing_properties.iteration_count,
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animationeffect-getcomputedtiming>
    fn GetComputedTiming(&self) -> ComputedEffectTiming {
        // > Returns the calculated timing properties for this animation effect.
        let specified_timing_properties = self.specified_timing_properties.borrow();

        // > while getTiming() can return the string auto, getComputedTiming() must return a number
        // > corresponding to the calculated value of the iteration duration as defined in the description
        // > of the duration member of the EffectTiming interface.
        // > In this level of the specification, that simply means that an auto value is replaced by zero.
        let computed_duration = specified_timing_properties
            .iteration_duration
            .computed_value();

        // > likewise, while getTiming() can return the string auto, getComputedTiming() must return the
        // > specific FillMode used for timing calculations as defined in the description of the fill
        // > member of the EffectTiming interface.
        // > In this level of the specification, that simply means that an auto value is replaced by the none FillMode.
        let computed_fill_mode = if specified_timing_properties.fill_mode == FillMode::Auto {
            FillMode::None
        } else {
            specified_timing_properties.fill_mode
        };

        let iteration_count = specified_timing_properties.iteration_count.max(0.0);
        let active_duration = if computed_duration == 0.0 || iteration_count == 0.0 {
            0.0
        } else {
            computed_duration * iteration_count
        };
        let end_time = ((*specified_timing_properties.start_delay) + active_duration +
            (*specified_timing_properties.end_delay))
            .max(0.0);

        let document = self.window.Document();
        let (local_time, playback_rate) = {
            let animations = document.animation_manager().script_animations.borrow();
            animations
                .iter()
                .find(|(_animation, registered_effect)| {
                    std::ptr::eq(&**registered_effect, self)
                })
                .map(|(animation, _effect)| {
                    (animation.current_time_ms(), animation.playback_rate_for_timing())
                })
                .unwrap_or((None, 1.0))
        };

        let mut active_time = None;
        let mut phase = 0; // 0 idle, 1 before, 2 active, 3 after
        if let Some(local_time_value) = local_time {
            let start_delay = *specified_timing_properties.start_delay;
            let before_active_boundary = start_delay.min(end_time).max(0.0);
            let active_after_boundary = (start_delay + active_duration).min(end_time).max(0.0);
            let backwards = playback_rate < 0.0;
            if local_time_value < before_active_boundary ||
                (backwards && local_time_value == before_active_boundary)
            {
                phase = 1;
                if matches!(computed_fill_mode, FillMode::Backwards | FillMode::Both) {
                    active_time = Some((local_time_value - start_delay).max(0.0));
                }
            } else if local_time_value > active_after_boundary ||
                (!backwards && local_time_value == active_after_boundary)
            {
                phase = 3;
                if matches!(computed_fill_mode, FillMode::Forwards | FillMode::Both) {
                    active_time = Some(
                        (local_time_value - start_delay)
                            .min(active_duration)
                            .max(0.0),
                    );
                }
            } else {
                phase = 2;
                active_time = Some(local_time_value - start_delay);
            }
        }

        let local_time_value = local_time.and_then(Finite::new);
        let mut progress_value = None;
        let mut current_iteration_value = None;
        if let Some(active_time) = active_time {
            let iteration_start = *specified_timing_properties.iteration_start;
            let overall_progress = if computed_duration == 0.0 {
                if phase == 1 { 0.0 } else { iteration_count }
            } else {
                active_time / computed_duration
            } + iteration_start;
            let mut simple_iteration_progress = if overall_progress.is_infinite() {
                iteration_start % 1.0
            } else {
                overall_progress % 1.0
            };
            if simple_iteration_progress == 0.0 && phase != 1 && phase != 0 &&
                active_time == active_duration && iteration_count != 0.0
            {
                simple_iteration_progress = 1.0;
            }
            let current_iteration = if phase == 3 && iteration_count.is_infinite() {
                f64::INFINITY
            } else if simple_iteration_progress == 1.0 {
                overall_progress.floor() - 1.0
            } else {
                overall_progress.floor()
            };
            current_iteration_value = Some(current_iteration);

            let forwards = match specified_timing_properties.playback_direction {
                PlaybackDirection::Normal => true,
                PlaybackDirection::Reverse => false,
                PlaybackDirection::Alternate |
                PlaybackDirection::Alternate_reverse => {
                    if current_iteration.is_infinite() {
                        true
                    } else {
                        let direction_offset = if specified_timing_properties.playback_direction ==
                            PlaybackDirection::Alternate_reverse
                        {
                            1.0
                        } else {
                            0.0
                        };
                        (current_iteration + direction_offset) % 2.0 == 0.0
                    }
                },
            };
            let directed_progress = if forwards {
                simple_iteration_progress
            } else {
                1.0 - simple_iteration_progress
            };
            let before_flag = if (phase == 1 && forwards) || (phase == 3 && !forwards) {
                BeforeFlag::Set
            } else {
                BeforeFlag::Unset
            };
            let duration_seconds = computed_duration / 1000.0;
            let epsilon = if duration_seconds.is_finite() && duration_seconds > 0.0 {
                1.0 / (200.0 * duration_seconds)
            } else {
                f64::EPSILON
            };
            let (_direction, computed_easing) = self.direction_easing_for_sampling();
            let transformed_progress =
                computed_easing.calculate_output(directed_progress, before_flag, epsilon);
            progress_value = Finite::new(transformed_progress);
        }

        ComputedEffectTiming {
            parent: EffectTiming {
                delay: specified_timing_properties.start_delay,
                direction: specified_timing_properties.playback_direction,
                duration: UnrestrictedDoubleOrString::UnrestrictedDouble(computed_duration),
                easing: specified_timing_properties
                    .easing_function
                    .to_css_string()
                    .into(),
                endDelay: specified_timing_properties.end_delay,
                fill: computed_fill_mode,
                iterationStart: specified_timing_properties.iteration_start,
                iterations: specified_timing_properties.iteration_count,
            },
            startTime: Finite::new(0.0).unwrap(),
            endTime: Some(end_time),
            activeDuration: Some(active_duration),
            localTime: Some(local_time_value),
            progress: Some(progress_value),
            currentIteration: Some(current_iteration_value),
        }
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-animationeffect-updatetiming>
    fn UpdateTiming(
        &self,
        cx: &mut js::context::JSContext,
        timing: &OptionalEffectTiming,
    ) -> Fallible<()> {
        // > Updates the specified timing properties of this animation effect by performing the procedure
        // > to update the timing properties of an animation effect passing the timing parameter as input.
        let result = self.update_the_timing_properties(timing);
        if result.is_ok() {
            crate::dom::document::animation_manager::update_script_animation_timing(self, Some(cx));
        }
        result
    }
}

#[derive(Clone, Copy, Debug, JSTraceable, MallocSizeOf)]
enum IterationDurationOrAuto {
    Duration(f64),
    Auto,
}

impl IterationDurationOrAuto {
    fn computed_value(&self) -> f64 {
        match self {
            IterationDurationOrAuto::Auto => 0.0,
            IterationDurationOrAuto::Duration(double) => *double,
        }
    }
}

impl From<IterationDurationOrAuto> for UnrestrictedDoubleOrString {
    fn from(value: IterationDurationOrAuto) -> Self {
        match value {
            IterationDurationOrAuto::Auto => {
                UnrestrictedDoubleOrString::String(DOMString::from_static("auto"))
            },
            IterationDurationOrAuto::Duration(double) => {
                UnrestrictedDoubleOrString::UnrestrictedDouble(double)
            },
        }
    }
}
