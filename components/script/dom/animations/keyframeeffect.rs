/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::ffi::CString;
use std::ops::ControlFlow;
use std::ptr::NonNull;
use std::sync::LazyLock;

use cssparser::{Parser, Token};
use dom_struct::dom_struct;
use js::context::JSContext;
use js::conversions::{
    ConversionResult, FromJSValConvertible, ToJSValConvertible, jsstr_to_string,
};
use js::gc::{HandleValue, RootedVec};
use js::jsapi::{Heap, JS_GetPropertyById, JSITER_OWNONLY, JSObject, PropertyKey};
use js::rust::wrappers2::{GetArrayLength, IsArrayObject, JS_IndexToId};
use script_bindings::js::JS_GetPropertyById as JS_GetPropertyByIdSafe;
use js::jsval::{ObjectValue, UndefinedValue};
use js::rust::{
    ForOfIterationFailure, HandleObject, IdVector, IntoHandle, IntoMutableHandle, for_of,
};
use rustc_hash::FxHashMap;
use script_bindings::cell::DomRefCell;
use script_bindings::codegen::GenericBindings::KeyframeEffectBinding::{
    BaseKeyframe, CompositeOperationOrAuto,
};
use script_bindings::codegen::GenericBindings::WindowBinding::WindowMethods;
use script_bindings::codegen::GenericBindings::AnimationEffectBinding::OptionalEffectTiming;
use script_bindings::codegen::GenericUnionTypes::{
    UnrestrictedDoubleOrKeyframeEffectOptions, UnrestrictedDoubleOrString,
};
use script_bindings::conversions::StringificationBehavior;
use script_bindings::error::{Error, Fallible};
use script_bindings::inheritance::Castable;
use script_bindings::js::{
    GetPropertyKeys, JS_DefineProperty, JS_IdToValue, JS_NewObject, PropertyFlags,
};
use script_bindings::num::Finite;
use script_bindings::reflector::reflect_dom_object_with_proto;
use script_bindings::root::DomRoot;
use script_bindings::str::DOMString;
use style::parser::{Parse, ParserContext};
use style::properties::generated::PropertyDeclaration;
use style::properties::{
    Importance, LonghandId, NonCustomPropertyId, PropertyDeclarationBlock, PropertyId,
    SourcePropertyDeclaration,
};
use style::stylesheets::CssRuleType;
use style::typed_om::NumericBaseType;
use style::values::specified::calc::{CalcNode, CalcParseFlags, Leaf, PercentageContext};
use style_traits::{CssWriter, ParseError, ParsingMode, ToCss};

use crate::css::css::parser_context_for_document;
use crate::dom::Document;
use crate::dom::animationeffect::AnimationEffect;
use crate::dom::bindings::codegen::Bindings::KeyframeEffectBinding::{
    BaseComputedKeyframe, CompositeOperation, IterationCompositeOperation, KeyframeEffectMethods,
};
use crate::dom::bindings::root::MutNullableDom;
use crate::dom::element::Element;
use crate::dom::window::Window;

/// <https://drafts.csswg.org/web-animations-1/#keyframeeffect>
#[dom_struct]
pub(crate) struct KeyframeEffect {
    animationeffect: AnimationEffect,

    /// <https://drafts.csswg.org/web-animations-1/#effect-target-target-element>
    // FIXME: Store a target pseudo-selector
    // to fully match the concept of the effect target
    //
    // https://drafts.csswg.org/web-animations-1/#effect-target-target-pseudo-selector
    // https://drafts.csswg.org/web-animations-1/#keyframe-effect-effect-target.
    target_element: MutNullableDom<Element>,

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-pseudoelement>
    /// The normalized pseudo-element selector this effect targets, if any.
    pseudo_element: DomRefCell<Option<DOMString>>,

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-composite>
    composite: DomRefCell<CompositeOperation>,

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-iterationcomposite>
    iteration_composite: DomRefCell<IterationCompositeOperation>,

    /// <https://drafts.csswg.org/web-animations-1/#keyframe>
    keyframes: DomRefCell<Vec<Keyframe>>,
}

impl KeyframeEffect {
    /// The target element this effect animates, if any.
    pub(crate) fn target_element(&self) -> Option<DomRoot<crate::dom::types::Element>> {
        self.target_element.get()
    }

    /// The parsed keyframes (offsets, easings, declarations) for sampling.
    /// The normalized pseudo-element selector this effect targets, if any.
    pub(crate) fn target_pseudo_element(&self) -> Option<DOMString> {
        self.pseudo_element.borrow().clone()
    }

    pub(crate) fn keyframes_for_sampling(&self) -> std::cell::Ref<'_, Vec<Keyframe>> {
        self.keyframes.borrow()
    }

    pub(crate) fn composite_for_sampling(&self) -> CompositeOperation {
        *self.composite.borrow()
    }

    pub(crate) fn accumulates_iterations_for_sampling(&self) -> bool {
        matches!(
            *self.iteration_composite.borrow(),
            IterationCompositeOperation::Accumulate
        )
    }

    pub(crate) fn new_inherited(window: &Window) -> Self {
        Self {
            animationeffect: AnimationEffect::new_inherited(window),
            target_element: Default::default(),
            pseudo_element: DomRefCell::new(None),
            composite: DomRefCell::new(CompositeOperation::Replace),
            iteration_composite: DomRefCell::new(IterationCompositeOperation::Replace),
            keyframes: Default::default(),
        }
    }

    fn new_with_proto(
        cx: &mut JSContext,
        window: &Window,
        proto: Option<HandleObject>,
    ) -> DomRoot<Self> {
        reflect_dom_object_with_proto(cx, Box::new(Self::new_inherited(window)), window, proto)
    }

    pub(crate) fn new(cx: &mut JSContext, window: &Window) -> DomRoot<Self> {
        Self::new_with_proto(cx, window, None)
    }
}

fn clone_keyframes_for_copy_constructor(keyframes: &[Keyframe]) -> Vec<Keyframe> {
    keyframes
        .iter()
        .map(|keyframe| {
            let declarations = keyframe
                .declarations
                .iter()
                .map(|declaration| {
                    let mut block = PropertyDeclarationBlock::default();
                    for longhand in declaration.block.normal_declaration_iter() {
                        block.push(longhand.clone(), Importance::Normal);
                    }
                    KeyframePropertyDeclaration {
                        property_id: declaration.property_id.clone(),
                        block,
                    }
                })
                .collect();
            Keyframe {
                offset: keyframe.offset,
                easing_function: keyframe.easing_function.clone(),
                composite: keyframe.composite,
                declarations,
            }
        })
        .collect()
}

/// Return the target element of a script-driven effect (downcasting the
/// `AnimationEffect` to its `KeyframeEffect` implementation), if any.
pub(crate) fn script_effect_target(
    effect: &crate::dom::types::AnimationEffect,
) -> Option<DomRoot<crate::dom::types::Element>> {
    use crate::dom::bindings::inheritance::Castable;
    effect
        .downcast::<KeyframeEffect>()
        .and_then(|keyframe_effect| keyframe_effect.target_element())
}

/// Validate and normalize a pseudo-element selector per css-pseudo-4 as
/// required by the `pseudoElement` setter: the name must be a known
/// pseudo-element, non-functional names must not have an argument and
/// functional names must have one. Names are ASCII case-insensitive and
/// normalize to lowercase, while functional arguments (custom idents) preserve
/// their case.
fn normalize_pseudo_element_selector(input: &str) -> Option<String> {
    let rest = input.strip_prefix("::")?;
    let (name, argument) = match rest.find('(') {
        Some(position) => {
            if !rest.ends_with(')') {
                return None;
            }
            (&rest[..position], Some(&rest[position + 1..rest.len() - 1]))
        },
        None => (rest, None),
    };
    let valid_ident_char = |c: char| {
        c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii()
    };
    if name.is_empty() ||
        !name.chars().all(&valid_ident_char) ||
        name.chars().next().is_some_and(|c| c.is_ascii_digit())
    {
        return None;
    }
    let lowercased_name = name.to_ascii_lowercase();
    const TREE_PSEUDOS: &[&str] = &[
        "after",
        "backdrop",
        "before",
        "details-content",
        "file-selector-button",
        "first-letter",
        "first-line",
        "grammar-error",
        "marker",
        "placeholder",
        "selection",
        "spelling-error",
        "target-text",
        "view-transition",
    ];
    const FUNCTIONAL_PSEUDOS: &[&str] = &[
        "highlight",
        "part",
        "slotted",
        "view-transition-group",
        "view-transition-image-pair",
        "view-transition-new",
        "view-transition-old",
    ];
    match argument {
        None => {
            if TREE_PSEUDOS.contains(&lowercased_name.as_str()) {
                Some(format!("::{lowercased_name}"))
            } else {
                None
            }
        },
        Some(argument) => {
            if !FUNCTIONAL_PSEUDOS.contains(&lowercased_name.as_str()) {
                return None;
            }
            let trimmed = argument.trim();
            if trimmed.is_empty() || !trimmed.chars().all(|c| valid_ident_char(c) || c == '*' || c.is_ascii_whitespace()) {
                return None;
            }
            Some(format!("::{lowercased_name}({trimmed})"))
        },
    }
}

impl KeyframeEffectMethods<crate::DomTypeHolder> for KeyframeEffect {
    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-keyframeeffect>
    fn Constructor(
        cx: &mut JSContext,
        window: &Window,
        _: Option<HandleObject>,
        target: Option<&Element>,
        keyframes: *mut JSObject,
        options: UnrestrictedDoubleOrKeyframeEffectOptions,
    ) -> Fallible<DomRoot<KeyframeEffect>> {
        // Step 1. Create a new KeyframeEffect object, effect.
        let effect = KeyframeEffect::new(cx, window);

        // Step 2. Set the target element of effect to target.
        effect.target_element.set(target);

        // Step 3. Set the target pseudo-selector to the pseudoElement value of
        // options, if any, validating it as a pseudo-element selector.
        if let UnrestrictedDoubleOrKeyframeEffectOptions::KeyframeEffectOptions(options) =
            &options
        {
            if let Some(pseudo) = &options.pseudoElement {
                let normalized = normalize_pseudo_element_selector(&pseudo.str())
                    .ok_or(Error::Syntax(None))?;
                *effect.pseudo_element.borrow_mut() = Some(normalized.into());
            }
        }

        // Step 4. Let timing input be the result corresponding to the first matching
        // condition below: if options is a KeyframeEffectOptions object, the timing
        // members of options; otherwise the duration given by options.
        let timing_input = match &options {
            UnrestrictedDoubleOrKeyframeEffectOptions::UnrestrictedDouble(duration) => {
                let mut timing = OptionalEffectTiming::empty();
                timing.duration =
                    Some(UnrestrictedDoubleOrString::UnrestrictedDouble(*duration));
                timing
            },
            UnrestrictedDoubleOrKeyframeEffectOptions::KeyframeEffectOptions(options) => {
                let timing = &options.parent;
                let mut input = OptionalEffectTiming::empty();
                input.delay = Some(timing.delay);
                input.endDelay = Some(timing.endDelay);
                input.fill = Some(timing.fill);
                input.iterationStart = Some(timing.iterationStart);
                input.iterations = Some(timing.iterations);
                input.duration = Some(match &timing.duration {
                    UnrestrictedDoubleOrString::UnrestrictedDouble(double) => {
                        UnrestrictedDoubleOrString::UnrestrictedDouble(*double)
                    },
                    UnrestrictedDoubleOrString::String(string) => {
                        UnrestrictedDoubleOrString::String(string.clone())
                    },
                });
                input.direction = Some(timing.direction);
                input.easing = Some(timing.easing.clone());
                input
            },
        };

        // Step 5. Call the procedure to update the timing properties of an animation effect of
        // effect from timing input.
        // If that procedure causes an exception to be thrown, propagate the exception and abort this procedure.
        effect
            .upcast::<AnimationEffect>()
            .update_the_timing_properties(&timing_input)?;

        // Step 6. If options is a KeyframeEffectOptions object, assign the composite property of effect
        // to the corresponding value from options. Invalid enum values are rejected by WebIDL conversion.
        if let UnrestrictedDoubleOrKeyframeEffectOptions::KeyframeEffectOptions(options) = &options {
            *effect.composite.borrow_mut() = options.composite;
            *effect.iteration_composite.borrow_mut() = options.iterationComposite;
        }

        // Step 7. Initialize the set of keyframes by performing the procedure defined for setKeyframes()
        // passing keyframes as the input.
        effect.SetKeyframes(cx, keyframes)?;

        Ok(effect)
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-keyframeeffect-source>
    fn Constructor_(
        cx: &mut JSContext,
        window: &Window,
        _: Option<HandleObject>,
        source: &KeyframeEffect,
    ) -> Fallible<DomRoot<KeyframeEffect>> {
        let effect = KeyframeEffect::new(cx, window);
        effect
            .target_element
            .set(source.target_element.get().as_deref());
        effect
            .upcast::<AnimationEffect>()
            .copy_timing_properties_from(source.upcast::<AnimationEffect>());
        *effect.composite.borrow_mut() = *source.composite.borrow();
        *effect.iteration_composite.borrow_mut() = *source.iteration_composite.borrow();
        *effect.pseudo_element.borrow_mut() = source.pseudo_element.borrow().clone();
        *effect.keyframes.borrow_mut() =
            clone_keyframes_for_copy_constructor(&source.keyframes.borrow());
        Ok(effect)
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-target>
    fn GetTarget(&self) -> Option<DomRoot<Element>> {
        self.target_element.get()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-target>
    fn SetTarget(&self, target: Option<&Element>) {
        self.target_element.set(target);
        crate::dom::document::animation_manager::replace_script_animation_keyframes(
            self.upcast::<AnimationEffect>(),
        );
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-composite>
    fn Composite(&self) -> CompositeOperation {
        *self.composite.borrow()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-composite>
    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-pseudoelement>
    fn GetPseudoElement(&self) -> Fallible<Option<DOMString>> {
        Ok(self.pseudo_element.borrow().clone())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-pseudoelement>
    fn SetPseudoElement(&self, pseudo_element: Option<DOMString>) -> Fallible<()> {
        match pseudo_element {
            None => {
                *self.pseudo_element.borrow_mut() = None;
                Ok(())
            },
            Some(value) => {
                let normalized = normalize_pseudo_element_selector(&value.str())
                    .ok_or(Error::Syntax(None))?;
                *self.pseudo_element.borrow_mut() = Some(normalized.into());
                Ok(())
            },
        }
    }

    fn SetComposite(&self, composite: CompositeOperation) {
        *self.composite.borrow_mut() = composite;
        crate::dom::document::animation_manager::replace_script_animation_keyframes(
            self.upcast::<AnimationEffect>(),
        );
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-iterationcomposite>
    fn IterationComposite(&self) -> IterationCompositeOperation {
        *self.iteration_composite.borrow()
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-iterationcomposite>
    fn SetIterationComposite(&self, iteration_composite: IterationCompositeOperation) {
        *self.iteration_composite.borrow_mut() = iteration_composite;
        crate::dom::document::animation_manager::replace_script_animation_keyframes(
            self.upcast::<AnimationEffect>(),
        );
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-getkeyframes>
    fn GetKeyframes(
        &self,
        cx: &mut JSContext,
        result: &mut RootedVec<'_, Box<Heap<*mut JSObject>>>,
    ) -> Fallible<()> {
        let window = self.upcast::<AnimationEffect>().window();

        // Step 1. Let result be an empty sequence of objects.
        debug_assert!(result.is_empty());

        // Step 2. Let keyframes be one of the following:
        // If this keyframe effect is associated with a CSSAnimation, and its keyframes have not been replaced
        // by a successful call to setKeyframes(),
        // the computed keyframes for this keyframe effect.
        // Otherwise,
        // the result of applying the procedure compute missing keyframe offsets to the keyframes for this keyframe effect.
        let keyframes = self.keyframes.borrow();
        let computed_offsets = compute_missing_keyframe_offsets(&keyframes);

        // Step 3. For each keyframe in keyframes perform the following steps:
        for (keyframe, computed_offset) in keyframes.iter().zip(computed_offsets.iter()) {
            // Step 3.1 Initialize a dictionary object, output keyframe, using the following definition:
            // TODO Step 3.2 Set the offset, computedOffset, easing, and composite members of output keyframe
            // to the respective keyframe offset, computed keyframe offset, keyframe-specific easing function,
            // and keyframe-specific composite operation values of keyframe.
            let base_keyframe = BaseComputedKeyframe {
                composite: keyframe.composite,
                offset: keyframe.offset,
                computedOffset: computed_offset.and_then(Finite::new),
                easing: keyframe.easing_function.clone(),
            };
            rooted!(&in(cx) let mut output_keyframe = JS_NewObject(cx, None));
            base_keyframe.to_jsobject(cx, output_keyframe.handle_mut());

            // Step 3.3 For each animation property-value pair declaration in keyframe, perform the following steps:
            for property_value_pair in &keyframe.declarations {
                debug_assert!(property_value_pair.property_id.is_animatable());

                // Step 3.3.1 Let property name be the result of applying the animation property name to IDL attribute
                // name algorithm to the property name of declaration.
                let mut property_name = String::new();
                let mut writer = CssWriter::new(&mut property_name);
                if property_value_pair.property_id.to_css(&mut writer).is_err() {
                    continue;
                }
                let property_name = if property_name.starts_with("--") {
                    property_name
                } else {
                    animation_property_name_to_idl_attribute_name(&property_name)
                };

                // Step 3.3.2 Let IDL value be the result of serializing the property value of declaration
                // by passing declaration to the algorithm to serialize a CSS value [CSSOM].
                let mut value_string = String::new();
                let is_single_value_value_to_css = {
                    let mut layout = window.layout_mut();
                    property_value_pair.block.single_value_to_css(
                        &property_value_pair.property_id,
                        &mut value_string,
                        None,
                        layout.stylist_mut(),
                    )
                };
                if is_single_value_value_to_css.is_err() {
                    continue;
                }

                // Step 3.3.3 Let value be the result of converting IDL value to an ECMAScript String value.
                rooted!(&in(cx) let mut value = UndefinedValue());
                value_string.to_jsval(cx, value.handle_mut());

                // Step 3.3.4 Call the [[DefineOwnProperty]] internal method on output keyframe with property
                // name property name, Property Descriptor { [[Writable]]: true, [[Enumerable]]: true, [[Configurable]]:
                // true, [[Value]]: value } and Boolean flag false.
                let Ok(property_name) = CString::new(property_name) else {
                    continue;
                };

                let success = JS_DefineProperty(
                    cx,
                    output_keyframe.handle(),
                    &property_name,
                    value.handle(),
                    PropertyFlags::ENUMERABLE |
                        PropertyFlags::WRITABLE |
                        PropertyFlags::CONFIGURABLE,
                );
                if !success {
                    if cfg!(debug_assertions) {
                        unreachable!("Setting a property on output_keyframe should never fail");
                    }
                    return Err(Error::Operation(None));
                }
            }

            // Step 3.4 Append output keyframe to result.
            result.push(Heap::boxed(output_keyframe.get()))
        }

        // Step 4. Return result.
        Ok(())
    }

    /// <https://drafts.csswg.org/web-animations-1/#dom-keyframeeffect-setkeyframes>
    fn SetKeyframes(&self, cx: &mut JSContext, keyframes: *mut JSObject) -> Fallible<()> {
        // > This effect’s set of keyframes is replaced with the result of performing the procedure to
        // > process a keyframes argument. If that procedure throws an exception, this effect’s
        // > keyframes are not modified.
        let document = self.upcast::<AnimationEffect>().window().Document();
        let keyframes = process_a_keyframes_argument(cx, &document, keyframes)?;
        *self.keyframes.safe_borrow_mut(cx.no_gc()) = keyframes;
        crate::dom::document::animation_manager::replace_script_animation_keyframes(
            self.upcast::<AnimationEffect>(),
        );
        Ok(())
    }
}

fn validate_keyframe_offsets(keyframes: &[Keyframe]) -> Fallible<()> {
    let mut previous_offset: Option<f64> = None;
    for keyframe in keyframes {
        let Some(offset) = keyframe.offset.map(|offset| *offset) else {
            continue;
        };
        if !(0.0..=1.0).contains(&offset) {
            return Err(Error::Type(
                c"Keyframe offsets must be numbers between 0 and 1".to_owned(),
            ));
        }
        if let Some(previous_offset) = previous_offset
            && previous_offset > offset
        {
            return Err(Error::Type(
                c"Keyframe offsets must be loosely sorted".to_owned(),
            ));
        }
        previous_offset = Some(offset);
    }
    Ok(())
}

/// <https://drafts.csswg.org/web-animations-1/#process-a-keyframes-argument>
fn process_a_keyframes_argument(
    cx: &mut JSContext,
    document: &Document,
    keyframes: *mut JSObject,
) -> Fallible<Vec<Keyframe>> {
    // Step 1. If object is null, return an empty sequence of keyframes.
    if keyframes.is_null() {
        return Ok(Vec::new());
    }

    // Step 2. Let processed keyframes be an empty sequence of keyframes.

    // Step 3. Let method be the result of GetMethod(object, @@iterator).
    // Step 4. Check the completion record of method.
    // Step 5. Perform the steps corresponding to the first matching condition below:
    rooted!(&in(cx) let iterable = ObjectValue(keyframes));
    let mut keyframes = Vec::new();
    let result = for_of(cx, iterable.handle(), |cx, iterator_element| {
        // Step 5.3.4 Let nextItem be IteratorValue(next).
        // Step 5.3.5 Check the completion record of nextItem.
        // Note: This happens inside the "for_of" call.

        // Step 5.3.6 If Type(nextItem) is not Undefined, Null or Object, then throw a TypeError
        // and abort these steps.
        if !iterator_element.is_null_or_undefined() && !iterator_element.is_object() {
            return Err(ForOfIterationFailure::Other(Error::Type(
                c"Keyframe must be an object, null or undefined".to_owned(),
            )));
        }

        // Step 5.3.7 Append to processed keyframes the result of running the procedure to process a
        // keyframe-like object passing nextItem as the keyframe input with the allow lists flag set to false.
        keyframes.push(process_a_keyframe_like_object(
            cx,
            document,
            iterator_element,
        )?);

        Ok(ControlFlow::Continue(()))
    });
    let mut keyframes = match result {
        Ok(()) => Ok(keyframes),
        Err(ForOfIterationFailure::ValueIsNotIterable) => {
            // Step 5, Otherwise: the object is not iterable, so it is a
            // property-indexed keyframe object ({opacity: [0, 1], ...}).
            // Process it with the allow lists flag set, expanding each
            // property value sequence across the produced keyframes.
            process_property_indexed_keyframes(cx, document, iterable.handle())
        },
        Err(ForOfIterationFailure::JSFailed) => Err(Error::JSFailed),
        Err(ForOfIterationFailure::Other(error)) => Err(error),
    }?;
    validate_keyframe_offsets(&keyframes)?;

    // Easing parse errors are deliberately validated only after the complete
    // keyframes argument has been iterated and all animation properties read.
    // This ordering is observable through getters and custom iterators.
    let urlextradata = document.url().into_url().into();
    let parser_context = parser_context_for_document(
        document,
        CssRuleType::Style,
        ParsingMode::DEFAULT,
        &urlextradata,
    );
    for keyframe in &mut keyframes {
        let Some(canonical_easing) =
            canonicalize_easing(&keyframe.easing_function.str(), &parser_context)
        else {
            return Err(Error::Type(
                c"\"easing\" is not a valid timing function".to_owned(),
            ));
        };
        keyframe.easing_function = canonical_easing.into();
    }
    Ok(keyframes)
}

/// <https://drafts.csswg.org/web-animations-1/#keyframe>
#[derive(JSTraceable, MallocSizeOf)]
pub(crate) struct Keyframe {
    pub(crate) offset: Option<Finite<f64>>,
    pub(crate) easing_function: DOMString,
    #[expect(dead_code)]
    pub(crate) composite: CompositeOperationOrAuto,
    pub(crate) declarations: Vec<KeyframePropertyDeclaration>,
}

/// <https://drafts.csswg.org/web-animations-1/#compute-missing-keyframe-offsets>
pub(crate) fn compute_missing_keyframe_offsets(keyframes: &[Keyframe]) -> Vec<Option<f64>> {
    let mut computed_offsets: Vec<Option<f64>> = keyframes
        .iter()
        .map(|keyframe| keyframe.offset.map(|offset| *offset))
        .collect();
    let keyframe_count = computed_offsets.len();
    if keyframe_count == 0 {
        return computed_offsets;
    }

    if keyframe_count > 1 && computed_offsets[0].is_none() {
        computed_offsets[0] = Some(0.0);
    }
    if computed_offsets[keyframe_count - 1].is_none() {
        computed_offsets[keyframe_count - 1] = Some(1.0);
    }

    let mut start = 0;
    while start < keyframe_count {
        if computed_offsets[start].is_none() {
            start += 1;
            continue;
        }
        let mut end = start + 1;
        while end < keyframe_count && computed_offsets[end].is_none() {
            end += 1;
        }
        if end == keyframe_count {
            break;
        }

        let start_offset = computed_offsets[start].expect("start offset was checked above");
        let end_offset = computed_offsets[end].expect("end offset was checked above");
        let span = end - start;
        for index in 1..span {
            computed_offsets[start + index] = Some(
                start_offset + (end_offset - start_offset) * index as f64 / span as f64,
            );
        }
        start = end;
    }

    computed_offsets
}

#[derive(JSTraceable, MallocSizeOf)]
pub(crate) struct KeyframePropertyDeclaration {
    #[no_trace]
    #[expect(dead_code)]
    pub(crate) property_id: PropertyId,
    /// The block is known to only contain declarations for `property_id`. There might
    /// be more than one value if `property_id` is a shorthand.
    #[no_trace]
    pub(crate) block: PropertyDeclarationBlock,
}

/// A keyframe produced while expanding a property-indexed keyframe object.
/// Unlike the stored representation, this keeps the computed offset used for
/// sorting and merging before explicit offsets are assigned positionally.
struct PropertyIndexedKeyframe {
    computed_offset: f64,
    offset: Option<f64>,
    declarations: Vec<(PropertyId, String)>,
}

/// Compute offsets for a property-specific keyframe sequence whose offsets are
/// initially all null.
fn evenly_distributed_offsets(count: usize) -> Vec<f64> {
    match count {
        0 => Vec::new(),
        1 => vec![1.0],
        count => (0..count)
            .map(|index| index as f64 / (count - 1) as f64)
            .collect(),
    }
}

/// Collect own string property keys without performing user-observable property
/// access, sorted by Unicode codepoint as required while processing keyframes.
#[expect(unsafe_code)]
fn sorted_own_string_property_names(
    cx: &mut JSContext,
    ids: &IdVector,
) -> Fallible<Vec<String>> {
    let mut properties = Vec::new();
    for id in ids.iter() {
        if !id.is_string() {
            continue;
        }
        rooted!(&in(cx) let rooted_id = *id);
        rooted!(&in(cx) let mut key_value = UndefinedValue());
        if !JS_IdToValue(cx, rooted_id.handle().get(), key_value.handle_mut()) {
            return Err(Error::JSFailed);
        }
        rooted!(&in(cx) let js_string = key_value.to_string());
        let Some(js_string) = NonNull::new(js_string.get()) else {
            continue;
        };
        properties.push(unsafe { jsstr_to_string(cx, js_string) });
    }
    // Base keyframe members are read before animation properties. WebIDL
    // dictionary conversion orders those members lexicographically; animation
    // properties then follow in Unicode-codepoint order.
    fn access_rank(name: &str) -> u8 {
        match name {
            "composite" => 0,
            "easing" => 1,
            "offset" => 2,
            _ => 3,
        }
    }
    properties.sort_by(|first, second| {
        (access_rank(first), first).cmp(&(access_rank(second), second))
    });
    Ok(properties)
}

/// Find the live property key for a name in an ID vector that remains rooted
/// for the duration of the keyframe property access loop.
#[expect(unsafe_code)]
fn property_key_for_name(
    cx: &mut JSContext,
    ids: &IdVector,
    property_name: &str,
) -> Fallible<Option<PropertyKey>> {
    for id in ids.iter() {
        if !id.is_string() {
            continue;
        }
        rooted!(&in(cx) let rooted_id = *id);
        rooted!(&in(cx) let mut key_value = UndefinedValue());
        if !JS_IdToValue(cx, rooted_id.handle().get(), key_value.handle_mut()) {
            return Err(Error::JSFailed);
        }
        rooted!(&in(cx) let js_string = key_value.to_string());
        let Some(js_string) = NonNull::new(js_string.get()) else {
            continue;
        };
        if unsafe { jsstr_to_string(cx, js_string) } == property_name {
            return Ok(Some(*id));
        }
    }
    Ok(None)
}

/// Process a property-indexed keyframe object (the non-iterable object form of the
/// keyframes argument, e.g. `{opacity: [0, 1], transform: ["none", "none"]}`) with the
/// allow lists flag set: each animatable property value may be a single value or a
/// sequence whose items distribute over the produced keyframes.
/// <https://drafts.csswg.org/web-animations-1/#process-a-keyframes-argument>
#[expect(unsafe_code)]
fn process_property_indexed_keyframes(
    cx: &mut JSContext,
    document: &Document,
    keyframe_input: HandleValue,
) -> Fallible<Vec<Keyframe>> {
    if keyframe_input.is_null_or_undefined() || !keyframe_input.is_object() {
        return Ok(Vec::new());
    }
    rooted!(&in(cx) let object = keyframe_input.to_object());
    let urlextradata = document.url().into_url().into();
    let mut parser_context = parser_context_for_document(
        document,
        CssRuleType::Style,
        ParsingMode::DEFAULT,
        &urlextradata,
    );

    // Collect the base members and the animatable property value sequences. The
    // property names are sorted before any user-observable getters run, and
    // unsupported or non-animatable properties are filtered out before access.
    let mut property_values: Vec<(String, PropertyId, Vec<String>)> = Vec::new();
    let mut frame_offsets: Vec<Option<f64>> = Vec::new();
    let mut easing_values: Vec<String> = Vec::new();
    let mut composite_values: Vec<String> = Vec::new();
    let mut ids = IdVector::new(cx);
    if !GetPropertyKeys(cx, object.handle(), JSITER_OWNONLY, ids.handle_mut()) {
        return Err(Error::JSFailed);
    }
    let property_names = sorted_own_string_property_names(cx, &ids)?;
    for property_name in property_names {
        let is_base_member = matches!(property_name.as_str(), "offset" | "easing" | "composite");
        let property_id = if is_base_member {
            None
        } else {
            lookup_keyframe_property(&property_name)
        };
        if !is_base_member && property_id.is_none() {
            continue;
        }

        let Some(id) = property_key_for_name(cx, &ids, &property_name)? else {
            continue;
        };
        rooted!(&in(cx) let id = id);
        rooted!(&in(cx) let mut property_value = UndefinedValue());
        if !unsafe {
            JS_GetPropertyById(
                cx.raw_cx(),
                object.handle().into_handle(),
                id.handle().into_handle(),
                property_value.handle_mut().into_handle_mut(),
            )
        } {
            return Err(Error::JSFailed);
        }

        match property_name.as_str() {
            "offset" => {
                frame_offsets =
                    scalar_or_sequence_offsets(cx, property_value.handle(), &parser_context)?;
            },
            "easing" => {
                easing_values = scalar_or_sequence_strings(cx, property_value.handle())?;
            },
            "composite" => {
                composite_values = scalar_or_sequence_strings(cx, property_value.handle())?;
            },
            _ => {
                let values = scalar_or_sequence_strings(cx, property_value.handle())?;
                if !values.is_empty() {
                    property_values.push((
                        property_name,
                        property_id.expect("filtered to animatable properties"),
                        values,
                    ));
                }
            },
        }
    }

    // Validate every supplied easing, including easings that would be unused after
    // truncation. This must happen even when there are no animation properties.
    let mut canonical_easings = Vec::with_capacity(easing_values.len());
    for easing in &easing_values {
        let Some(canonical_easing) = canonicalize_easing(easing, &parser_context) else {
            return Err(Error::Type(
                c"\"easing\" is not a valid timing function".to_owned(),
            ));
        };
        canonical_easings.push(canonical_easing);
    }

    let mut parsed_composites = Vec::with_capacity(composite_values.len());
    for composite in &composite_values {
        let Some(composite) = parse_composite_operation(composite) else {
            return Err(Error::Type(
                c"\"composite\" is not a valid composite operation".to_owned(),
            ));
        };
        parsed_composites.push(composite);
    }

    // Expand each property independently. In particular, sequences with different
    // lengths produce different per-property keyframe positions before merging.
    let mut expanded_keyframes = Vec::new();
    for (_, property_id, values) in &property_values {
        let offsets = evenly_distributed_offsets(values.len());
        for (value, computed_offset) in values.iter().zip(offsets) {
            expanded_keyframes.push(PropertyIndexedKeyframe {
                computed_offset,
                offset: None,
                declarations: vec![(property_id.clone(), value.clone())],
            });
        }
    }

    // Sort by computed offset and merge adjacent keyframes with equal computed
    // offsets. The sort is stable, so declarations keep their sorted-property order.
    expanded_keyframes.sort_by(|first, second| {
        first
            .computed_offset
            .partial_cmp(&second.computed_offset)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut merged_keyframes: Vec<PropertyIndexedKeyframe> = Vec::new();
    for keyframe in expanded_keyframes {
        if let Some(last) = merged_keyframes.last_mut()
            && last.computed_offset == keyframe.computed_offset
        {
            last.declarations.extend(keyframe.declarations);
            continue;
        }
        merged_keyframes.push(keyframe);
    }

    // Explicit offsets are positional: a scalar is a sequence of length one, and
    // excess array entries are ignored.
    for (keyframe, offset) in merged_keyframes.iter_mut().zip(frame_offsets.iter()) {
        keyframe.offset = *offset;
    }

    // Validate the explicit keyframe offsets before parsing any property values.
    let mut previous_offset: Option<f64> = None;
    for keyframe in &merged_keyframes {
        let Some(offset) = keyframe.offset else {
            continue;
        };
        if !offset.is_finite() || !(0.0..=1.0).contains(&offset) {
            return Err(Error::Type(
                c"Keyframe offsets must be finite numbers between 0 and 1".to_owned(),
            ));
        }
        if let Some(previous_offset) = previous_offset
            && previous_offset > offset
        {
            return Err(Error::Type(
                c"Keyframe offsets must be loosely sorted".to_owned(),
            ));
        }
        previous_offset = Some(offset);
    }

    let mut easings = canonical_easings;
    if easings.is_empty() {
        easings.push("linear".to_owned());
    }

    let mut keyframes = Vec::with_capacity(merged_keyframes.len());
    for (index, keyframe) in merged_keyframes.into_iter().enumerate() {
        let mut declarations = Vec::new();
        for (property_id, value) in keyframe.declarations {
            if let Some(declaration) =
                parse_single_property_declaration(&property_id, &value, &mut parser_context)
            {
                declarations.push(declaration);
            }
        }
        keyframes.push(Keyframe {
            offset: keyframe.offset.and_then(Finite::new),
            easing_function: easings[index % easings.len()].clone().into(),
            composite: if parsed_composites.is_empty() {
                CompositeOperationOrAuto::Auto
            } else {
                parsed_composites[index % parsed_composites.len()]
            },
            declarations,
        });
    }
    Ok(keyframes)
}

fn parse_composite_operation(composite: &str) -> Option<CompositeOperationOrAuto> {
    match composite {
        "replace" => Some(CompositeOperationOrAuto::Replace),
        "add" => Some(CompositeOperationOrAuto::Add),
        "accumulate" => Some(CompositeOperationOrAuto::Accumulate),
        "auto" => Some(CompositeOperationOrAuto::Auto),
        _ => None,
    }
}

fn canonicalize_easing(easing: &str, parser_context: &ParserContext) -> Option<String> {
    use style::values::specified::TimingFunction;

    let mut parser = Parser::new(easing);
    let timing_function = parser
        .parse_entirely(|input| TimingFunction::parse(parser_context, input))
        .ok()?;
    let mut serialized = String::new();
    timing_function
        .to_css(&mut CssWriter::new(&mut serialized))
        .ok()?;
    Some(serialized)
}

/// Convert a JS value that is either a scalar or an array of scalars into
/// per-frame strings, using DOMString conversion for each item.
#[expect(unsafe_code)]
fn scalar_or_sequence_strings(cx: &mut JSContext, value: HandleValue) -> Fallible<Vec<String>> {
    let mut array_flag = false;
    if value.is_object() && !unsafe { IsArrayObject(cx, value, &mut array_flag) } {
        return Err(Error::JSFailed);
    }
    if array_flag {
        rooted!(&in(cx) let array_obj = value.to_object());
        let mut len = 0;
        if !unsafe { GetArrayLength(cx, array_obj.handle(), &mut len) } {
            return Err(Error::JSFailed);
        }
        let mut result = Vec::new();
        for index in 0..len {
            rooted!(&in(cx) let mut id: PropertyKey);
            if !unsafe { JS_IndexToId(cx, index, id.handle_mut()) } {
                return Err(Error::JSFailed);
            }
            rooted!(&in(cx) let mut element = UndefinedValue());
            if !JS_GetPropertyByIdSafe(cx, array_obj.handle(), id.handle(), element.handle_mut()) {
                return Err(Error::JSFailed);
            }
            if element.is_null_or_undefined() {
                result.push(String::new());
                continue;
            }
            match DOMString::from_jsval(cx, element.handle(), StringificationBehavior::Default) {
                Ok(ConversionResult::Success(dom_string)) => {
                    result.push(dom_string.str().to_owned())
                },
                _ => result.push(String::new()),
            }
        }
        return Ok(result);
    }
    match DOMString::from_jsval(cx, value, StringificationBehavior::Default) {
        Ok(ConversionResult::Success(dom_string)) => Ok(vec![dom_string.str().to_owned()]),
        Ok(ConversionResult::Failure(_)) => Ok(Vec::new()),
        Err(_) => Err(Error::JSFailed),
    }
}

/// Convert a JS value that is either a scalar offset or an array of offsets
/// into per-frame offsets. Numeric conversion follows the ordinary WebIDL
/// conversion; strings that remain non-numeric can additionally be resolvable
/// numeric CSS calc() expressions.
#[expect(unsafe_code)]
fn scalar_or_sequence_offsets(
    cx: &mut JSContext,
    value: HandleValue,
    parser_context: &ParserContext<'_>,
) -> Fallible<Vec<Option<f64>>> {
    fn read_offset(
        cx: &mut JSContext,
        v: HandleValue,
        parser_context: &ParserContext<'_>,
    ) -> Fallible<Option<f64>> {
        Ok(convert_keyframe_offset(cx, v, parser_context)?.map(|offset| *offset))
    }

    let mut array_flag = false;
    if value.is_object() && !unsafe { IsArrayObject(cx, value, &mut array_flag) } {
        return Err(Error::JSFailed);
    }
    if !array_flag {
        return Ok(vec![read_offset(cx, value, parser_context)?]);
    }
    rooted!(&in(cx) let array_obj = value.to_object());
    let mut len = 0;
    if !unsafe { GetArrayLength(cx, array_obj.handle(), &mut len) } {
        return Err(Error::JSFailed);
    }
    let mut result = Vec::new();
    for index in 0..len {
        rooted!(&in(cx) let mut id: PropertyKey);
        if !unsafe { JS_IndexToId(cx, index, id.handle_mut()) } {
            return Err(Error::JSFailed);
        }
        rooted!(&in(cx) let mut element = UndefinedValue());
        if !JS_GetPropertyByIdSafe(cx, array_obj.handle(), id.handle(), element.handle_mut()) {
            return Err(Error::JSFailed);
        }
        result.push(read_offset(cx, element.handle(), parser_context)?);
    }
    Ok(result)
}

/// Convert the manually represented keyframe offset member.
#[expect(unsafe_code)]
fn convert_keyframe_offset(
    cx: &mut JSContext,
    raw_value: HandleValue,
    parser_context: &ParserContext<'_>,
) -> Fallible<Option<Finite<f64>>> {
    if raw_value.is_null_or_undefined() {
        return Ok(None);
    }

    // Numeric offsets follow the WebIDL double conversion, including numeric
    // strings such as "0.5" and object coercions.
    let number = match f64::from_jsval(cx, raw_value, ()) {
        Ok(ConversionResult::Success(number)) => number,
        Ok(ConversionResult::Failure(_)) => f64::NAN,
        Err(()) => return Err(Error::JSFailed),
    };
    if number.is_finite() {
        return Ok(Some(Finite::wrap(number)));
    }

    // CSS numeric math-function strings are not numbers after ordinary WebIDL
    // conversion. Parse them as calc trees, treating percentages as fractions
    // of the 0..1 offset range as browser-compatible keyframe offsets do.
    if raw_value.is_string() {
        rooted!(&in(cx) let js_string = raw_value.to_string());
        if let Some(js_string) = NonNull::new(js_string.get()) {
            let input = unsafe { jsstr_to_string(cx, js_string) };
            let mut parser = Parser::new(&input);
            if let Some(number) = parser
                .parse_entirely(|input| -> Result<Option<f32>, ParseError> {
                    let function = match *input.next()? {
                        Token::Function(ref name) => CalcNode::math_function(parser_context, name)?,
                        _ => return Err(ParseError::unexpected_token()),
                    };
                    let node = CalcNode::parse(
                        parser_context,
                        input,
                        function,
                        CalcParseFlags::new(PercentageContext::allowed_with_hint(
                            NumericBaseType::Percent,
                        )),
                    )?;
                    Ok(match node.resolve() {
                        Ok(Leaf::Number(number)) => Some(number.get()),
                        Ok(Leaf::Percentage(percentage)) => Some(percentage.get()),
                        _ => None,
                    })
                })
                .ok()
                .flatten()
                .filter(|number| number.is_finite())
            {
                return Ok(Some(Finite::wrap(number as f64)));
            }
        }
    }

    Err(Error::Type(
        c"Keyframe offsets must be finite numbers or resolvable numeric calc() values".to_owned(),
    ))
}

/// <https://drafts.csswg.org/web-animations-1/#process-a-keyframe-like-object>
fn process_a_keyframe_like_object(
    cx: &mut JSContext,
    document: &Document,
    keyframe_input: HandleValue,
) -> Fallible<Keyframe> {
    // Step 1. Run the procedure to convert an ECMAScript value to a dictionary type [WEBIDL] with keyframe input
    // as the ECMAScript value, and the dictionary type depending on the value of the allow lists flag as follows:
    // If allow lists is true,
    // Use the following dictionary type:
    //
    // dictionary BasePropertyIndexedKeyframe {
    //   (double? or sequence<double?>)                         offset = [];
    //   (DOMString or sequence<DOMString>)                     easing = [];
    //   (CompositeOperationOrAuto or sequence<CompositeOperationOrAuto>) composite = [];
    // };
    //
    // Otherwise,
    //     Use the following dictionary type:
    //
    //     dictionary BaseKeyframe {
    //       double?                  offset = null;
    //       DOMString                easing = "linear";
    //       CompositeOperationOrAuto composite = "auto";
    //     };
    //
    // Store the result of this procedure as keyframe output.
    //
    // Note: 'allow lists' is currently never true.
    // Use the following dictionary type:
    let Ok(keyframe_output) = BaseKeyframe::new(cx, keyframe_input) else {
        return Err(Error::JSFailed);
    };
    let ConversionResult::Success(keyframe_output) = keyframe_output else {
        return Err(Error::Operation(None));
    };
    let urlextradata = document.url().into_url().into();
    let mut parser_context = parser_context_for_document(
        document,
        CssRuleType::Style,
        ParsingMode::DEFAULT,
        &urlextradata,
    );
    rooted!(&in(cx) let raw_offset = keyframe_output.offset.get());
    let offset = convert_keyframe_offset(cx, raw_offset.handle(), &parser_context)?;
    let mut keyframe_output = Keyframe {
        offset,
        easing_function: keyframe_output.easing.clone(),
        composite: keyframe_output.composite,
        declarations: Vec::new(),
    };

    // Step 2. If keyframe input is null or undefined, return keyframe output.
    if keyframe_input.is_null_or_undefined() {
        return Ok(keyframe_output);
    }

    // From Step 3 onwards our implementation diverges from the specification. The spec
    // wants us to build a list of animatable CSS properties and a list of properties on
    // the object, then compute the union between the two.
    //
    // Instead, we iterate over all properties on the object and then check if they correspond
    // to an animatable property.
    rooted!(&in(cx) let object = keyframe_input.to_object());

    // Steps 2 - 6 are in get_property_declarations
    keyframe_output.declarations =
        get_property_declarations(cx, object.handle(), &mut parser_context)?;

    // Step 7. Return keyframe output. Easing validation is deferred until the
    // complete keyframes argument has been processed.
    Ok(keyframe_output)
}

/// Implements Step 2-6 of  <https://drafts.csswg.org/web-animations-1/#process-a-keyframe-like-object>.
#[expect(unsafe_code)]
fn get_property_declarations(
    cx: &mut JSContext,
    object: HandleObject,
    parser_context: &mut ParserContext<'_>,
) -> Fallible<Vec<KeyframePropertyDeclaration>> {
    // The spec tells us to iterate over all animatable properties and see if they're defined
    // on the object. Instead we can iterate over the own properties of the object and see
    // if they're animated properties, that's easier. Sorting before access also makes the
    // getter order observable in the required Unicode-codepoint order.
    let mut ids = IdVector::new(cx);
    if !GetPropertyKeys(cx, object, JSITER_OWNONLY, ids.handle_mut()) {
        return Err(Error::JSFailed);
    }
    let properties = sorted_own_string_property_names(cx, &ids)?;

    let mut declarations = Vec::with_capacity(properties.len());
    for property_name in properties {
        let Some(property_id) = lookup_keyframe_property(&property_name) else {
            continue;
        };
        let Some(id) = property_key_for_name(cx, &ids, &property_name)? else {
            continue;
        };
        rooted!(&in(cx) let id = id);
        debug_assert!(property_id.is_animatable());

        // Step 6.1 Let raw value be the result of calling the [[Get]] internal method on keyframe input,
        // with property name as the property key and keyframe input as the receiver.
        // Step 6.2 Check the completion record of raw value.
        rooted!(&in(cx) let mut property_value = UndefinedValue());
        if !unsafe {
            JS_GetPropertyById(
                cx.raw_cx(),
                object.into_handle(),
                id.handle().into_handle(),
                property_value.handle_mut().into_handle_mut(),
            )
        } {
            return Err(Error::JSFailed);
        }

        // Step 6.3 Convert raw value to a DOMString or to a sequence of DOMStrings property values as follows:
        // If allow lists is true, [..] (Note: We don't implement "allow lists")
        // Otherwise,
        // Let property values be the result of converting raw value to a DOMString using the procedure
        // for converting an ECMAScript value to a DOMString [WEBIDL].
        let property_value = match DOMString::from_jsval(
            cx,
            property_value.handle(),
            StringificationBehavior::Default,
        ) {
            Ok(ConversionResult::Success(property_value)) => property_value,
            Ok(ConversionResult::Failure(error_message)) => {
                return Err(Error::Operation(
                    error_message
                        .to_str()
                        .ok()
                        .map(|message| message.to_owned()),
                ));
            },
            Err(_) => return Err(Error::JSFailed),
        };

        // Step 6.4 Calculate the normalized property name as the result of applying the IDL attribute name
        // to animation property name algorithm to property name.
        // Note: Due to the way our implementation differs from the spec (refer to the comment at
        // the top of this function), we already have the normalized property name.

        // Parse the property value as a value for the given animatable CSS property.
        // The specification continues to treat the value as a plain string, but there's not much point.
        let Some(declaration) =
            parse_single_property_declaration(&property_id, &property_value.str(), parser_context)
        else {
            continue;
        };

        // Step 6.5 Add a property to keyframe output with normalized property name as the property name,
        // and property values as the property value.
        declarations.push(declaration);
    }

    Ok(declarations)
}

/// Parses `input` as a value for `property`, returning `None` on failure.
fn parse_single_property_declaration(
    property: &PropertyId,
    input: &str,
    parser_context: &mut ParserContext<'_>,
) -> Option<KeyframePropertyDeclaration> {
    let mut declaration = SourcePropertyDeclaration::default();
    let mut parser = Parser::new(input);

    // TODO: Consider reporting parse errors somewhere useful, like the devtools console.
    parser
        .parse_entirely(|parser| {
            PropertyDeclaration::parse_into(
                &mut declaration,
                property.clone(),
                parser_context,
                parser,
            )
        })
        .ok()?;

    let mut block = PropertyDeclarationBlock::new();
    block.extend(declaration.drain(), Importance::Normal);

    Some(KeyframePropertyDeclaration {
        property_id: property.clone(),
        block,
    })
}

/// Look up an animatable CSS property or custom property by the IDL attribute
/// name used in keyframe objects.
fn lookup_keyframe_property(attribute_name: &str) -> Option<PropertyId> {
    if let Ok(custom_property_name) = style::custom_properties::parse_name(attribute_name) {
        return Some(PropertyId::Custom(custom_property_name.into()));
    }
    lookup_css_property_by_idl_attribute_name(attribute_name).map(PropertyId::NonCustom)
}

/// This is the inverse of <https://drafts.csswg.org/web-animations-1/#animation-property-name-to-idl-attribute-name>.
fn lookup_css_property_by_idl_attribute_name(attribute_name: &str) -> Option<NonCustomPropertyId> {

    // Step 2. If property refers to the CSS float property, return the string "cssFloat".
    if attribute_name == "cssFloat" {
        return Some(LonghandId::Float.into());
    }

    // Step 3. If property refers to the CSS offset property, return the string "cssOffset".
    // NOTE: "offset" is not supported yet.

    // Step 4. Otherwise, return the result of applying the CSS property to IDL attribute algorithm
    // [CSSOM] to property.
    static IDL_ATTRIBUTE_TO_ANIMATED_PROPERTY_LOOKUP_TABLE: LazyLock<
        FxHashMap<String, NonCustomPropertyId>,
    > = LazyLock::new(|| {
        log::debug!("Initializing map from IDL attribute names to CSS properties");

        NonCustomPropertyId::iter()
            .filter(|non_custom_property| non_custom_property.is_animatable())
            .filter(|non_custom_property| {
                non_custom_property
                    .to_property_id()
                    .enabled_for_all_content()
            })
            .map(|non_custom_property| {
                let idl_attribute_name =
                    animation_property_name_to_idl_attribute_name(non_custom_property.name());
                (idl_attribute_name, non_custom_property)
            })
            .collect()
    });
    IDL_ATTRIBUTE_TO_ANIMATED_PROPERTY_LOOKUP_TABLE
        .get(attribute_name)
        .copied()
}

/// <https://drafts.csswg.org/web-animations-1/#animation-property-name-to-idl-attribute-name>
///
/// # Panics
/// Panics when the property name is empty or consists only of `-` characters.
/// In general it is assumed that `property_name` is a CSS property.
fn animation_property_name_to_idl_attribute_name(property_name: &str) -> String {
    // The CSS float property is exposed to keyframe objects as cssFloat.
    if property_name == "float" {
        return "cssFloat".to_owned();
    }

    let mut idl_attribute_name = String::with_capacity(property_name.len());

    let mut chunks = property_name.split('-');
    let Some(first_chunk) = chunks.next() else {
        unreachable!("CSS property name should not consist only of dashes");
    };
    idl_attribute_name.push_str(first_chunk);
    for chunk in chunks {
        let mut characters = chunk.chars();
        let Some(to_capitalize) = characters.next() else {
            continue;
        };
        idl_attribute_name.push(to_capitalize.to_ascii_uppercase());
        idl_attribute_name.push_str(characters.as_str());
    }

    idl_attribute_name
}
