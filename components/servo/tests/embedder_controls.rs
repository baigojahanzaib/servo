/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! WebView embedder controls API unit tests.
mod common;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use euclid::Point2D;
use servo::{
    DeviceIntPoint, EmbedderControl, InputEvent, InputMethodType, JSValue, Key, KeyState,
    KeyboardEvent, Modifiers, MouseButton, MouseButtonAction, MouseButtonEvent, MouseMoveEvent,
    NamedKey, Scroll, WebView, WebViewBuilder, WebViewPoint, WebViewVector,
};
use url::Url;
use webrender_api::units::{DeviceIntSize, DevicePoint};

use crate::common::{
    ServoTest, WebViewDelegateImpl, click_at_point, evaluate_javascript,
    show_webview_and_wait_for_rendering_to_be_ready, wait_for_webview_scene_to_be_up_to_date,
};

#[test]
fn test_control_show_and_hide() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,\
                    <!DOCTYPE html>\
                        <select id=select style=\"position: absolute; top: 20px; left: 10px; width: 100px; height: 100px\">\
                            <option>one</option>\
                        </select>
                        <script>\
                            select.addEventListener('click', () => {\
                                setTimeout(() => select.parentNode.removeChild(select), 100);\
                            });\
                        </script>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    click_at_point(&webview, Point2D::new(50., 50.), MouseButton::Primary);

    // The form control should be shown and then immediately hidden.
    servo_test.spin(|| delegate.number_of_controls_shown.get() != 1);
    assert_eq!(
        delegate.last_embedder_control_rect().min,
        DeviceIntPoint::new(10, 20)
    );
    servo_test.spin(|| delegate.number_of_controls_hidden.get() != 1);
}


fn press_named_key(webview: &WebView, key: NamedKey) {
    press_named_key_with_modifiers(webview, key, Modifiers::empty());
}

fn press_named_key_with_modifiers(webview: &WebView, key: NamedKey, modifiers: Modifiers) {
    for state in [KeyState::Down, KeyState::Up] {
        let mut event = KeyboardEvent::from_state_and_key(state, Key::Named(key));
        event.event.modifiers = modifiers;
        webview.notify_input_event(InputEvent::Keyboard(event));
    }
}

fn press_character_key(webview: &WebView, character: &str) {
    press_character_key_with_modifiers(webview, character, Modifiers::empty());
}

fn press_character_key_with_modifiers(webview: &WebView, character: &str, modifiers: Modifiers) {
    for state in [KeyState::Down, KeyState::Up] {
        let mut event =
            KeyboardEvent::from_state_and_key(state, Key::Character(character.to_owned()));
        event.event.modifiers = modifiers;
        webview.notify_input_event(InputEvent::Keyboard(event));
    }
}

#[test]
fn test_select_listbox_row_activation() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=3 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option disabled>two</option><option>three</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    let screenshot = Rc::new(RefCell::new(None));
    let callback_screenshot = screenshot.clone();
    webview.take_screenshot(None, move |result| {
        *callback_screenshot.borrow_mut() = Some(result.unwrap());
    });
    servo_test.spin(|| screenshot.borrow().is_none());
    let image = screenshot.borrow();
    let image = image.as_ref().unwrap();
    assert_ne!(image.get_pixel(100, 12), image.get_pixel(100, 60));

    // The second row is disabled, so activating it must not change the selection.
    click_at_point(&webview, Point2D::new(20., 30.), MouseButton::Primary);
    for _ in 0..10 {
        servo_test.servo().spin_event_loop();
    }
    assert_eq!(
        Ok(JSValue::Number(0.0)),
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('select').selectedIndex"
        )
    );

    // The third row is enabled and selectable.
    click_at_point(&webview, Point2D::new(20., 60.), MouseButton::Primary);
    assert_eq!(
        Ok(JSValue::Number(2.0)),
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('select').selectedIndex"
        )
    );

    let screenshot_deadline = Instant::now() + Duration::from_millis(1000);
    let mut selection_was_repainted = false;
    let mut last_pixel = None;
    while Instant::now() < screenshot_deadline {
        let updated_screenshot = Rc::new(RefCell::new(None));
        let callback_screenshot = updated_screenshot.clone();
        webview.take_screenshot(None, move |result| {
            *callback_screenshot.borrow_mut() = Some(result.unwrap());
        });
        servo_test.spin(|| updated_screenshot.borrow().is_none());
        let updated_image = updated_screenshot.borrow();
        let updated_image = updated_image.as_ref().unwrap();
        let pixel = updated_image.get_pixel(100, 60).clone();
        last_pixel = Some(pixel);
        if pixel == *image.get_pixel(100, 12) {
            selection_was_repainted = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        selection_was_repainted,
        "selection highlight did not repaint; last row pixel was {last_pixel:?}"
    );

    // Persistent listboxes never open the transient embedder picker.
    assert_eq!(delegate.number_of_controls_shown.get(), 0);
}

#[test]
fn test_select_listbox_keyboard_navigation() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=3><option selected>one</option><option disabled>two</option><option>three</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );

    for (key, expected) in [
        (NamedKey::ArrowDown, 2.0),
        (NamedKey::ArrowUp, 0.0),
        (NamedKey::End, 2.0),
        (NamedKey::Home, 0.0),
    ] {
        press_named_key(&webview, key);
        for _ in 0..10 {
            servo_test.servo().spin_event_loop();
        }
        assert_eq!(
            Ok(JSValue::Number(expected)),
            evaluate_javascript(
                &servo_test,
                webview.clone(),
                "document.getElementById('select').selectedIndex"
            )
        );
    }
}

fn spin_input_events(servo_test: &ServoTest) {
    for _ in 0..10 {
        servo_test.servo().spin_event_loop();
    }
}

fn selected_option_indices(servo_test: &ServoTest, webview: &WebView) -> JSValue {
    evaluate_javascript(
        servo_test,
        webview.clone(),
        "Array.from(document.getElementById('select').selectedOptions).map(option => option.index).join(',')",
    )
    .unwrap()
}

#[test]
fn test_select_listbox_keyboard_scrolls_selection_into_view() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let options = (0..8)
        .map(|index| format!("<option>option {index}</option>"))
        .collect::<String>();
    let url = format!(
        "data:text/html,<!DOCTYPE html><select id=select size=3 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>first</option><optgroup label=\"Group\">{options}</optgroup></select>"
    );
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(Url::parse(&url).unwrap())
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    let screenshot = Rc::new(RefCell::new(None));
    let callback_screenshot = screenshot.clone();
    webview.take_screenshot(None, move |result| {
        *callback_screenshot.borrow_mut() = Some(result.unwrap());
    });
    servo_test.spin(|| screenshot.borrow().is_none());
    let selected_row_color = screenshot
        .borrow()
        .as_ref()
        .unwrap()
        .get_pixel(100, 12)
        .clone();

    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );
    press_named_key(&webview, NamedKey::End);
    assert_eq!(
        Ok(JSValue::Number(8.0)),
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('select').selectedIndex"
        )
    );

    // The final option starts outside the three-row scrollport. Keyboard selection must
    // scroll it into view, making its selection highlight visible near the bottom row.
    let screenshot_deadline = Instant::now() + Duration::from_millis(1000);
    let mut selection_is_visible = false;
    while Instant::now() < screenshot_deadline {
        let updated_screenshot = Rc::new(RefCell::new(None));
        let callback_screenshot = updated_screenshot.clone();
        webview.take_screenshot(None, move |result| {
            *callback_screenshot.borrow_mut() = Some(result.unwrap());
        });
        servo_test.spin(|| updated_screenshot.borrow().is_none());
        if *updated_screenshot
            .borrow()
            .as_ref()
            .unwrap()
            .get_pixel(100, 60)
            == selected_row_color
        {
            selection_is_visible = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(
        selection_is_visible,
        "selected end option did not scroll into view"
    );
}


fn shift_click_at_point(webview: &WebView, point: DevicePoint, button: MouseButton) {
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Down, Key::Named(NamedKey::Shift));
    event.event.modifiers = Modifiers::SHIFT;
    webview.notify_input_event(InputEvent::Keyboard(event));
    click_at_point(webview, point, button);
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Up, Key::Named(NamedKey::Shift));
    event.event.modifiers = Modifiers::SHIFT;
    webview.notify_input_event(InputEvent::Keyboard(event));
}

fn ctrl_click_at_point(webview: &WebView, point: DevicePoint, button: MouseButton) {
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Down, Key::Named(NamedKey::Control));
    event.event.modifiers = Modifiers::CONTROL;
    webview.notify_input_event(InputEvent::Keyboard(event));
    click_at_point(webview, point, button);
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Up, Key::Named(NamedKey::Control));
    event.event.modifiers = Modifiers::CONTROL;
    webview.notify_input_event(InputEvent::Keyboard(event));
}

#[test]
fn test_select_multiple_shift_click_range_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    // With no prior mouse anchor, the first selected option initializes the
    // anchor, and the shift-clicked option becomes the range end.
    shift_click_at_point(&webview, Point2D::new(20., 60.), MouseButton::Primary);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,1,2".into()),
        selected_option_indices(&servo_test, &webview)
    );

    // Shift-clicking does not move the selection anchor, so contracting back
    // toward it clears options outside the new range.
    shift_click_at_point(&webview, Point2D::new(20., 36.), MouseButton::Primary);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,1".into()),
        selected_option_indices(&servo_test, &webview)
    );

    click_at_point(&webview, Point2D::new(20., 108.), MouseButton::Primary);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("4".into()),
        selected_option_indices(&servo_test, &webview)
    );

    // A following shift-click selects back to the plain-click anchor and clears
    // the previous range outside it.
    shift_click_at_point(&webview, Point2D::new(20., 60.), MouseButton::Primary);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("2,3,4".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

fn drag_primary_at_points(webview: &WebView, start: DevicePoint, end: DevicePoint) {
    let start = start.into();
    let end = end.into();
    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(start)));
    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Down,
        MouseButton::Primary,
        start,
    )));
    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(end)));
    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Up,
        MouseButton::Primary,
        end,
    )));
}

fn drag_primary_path(webview: &WebView, points: &[DevicePoint]) {
    let start = points[0].into();
    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(start)));
    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Down,
        MouseButton::Primary,
        start,
    )));
    for point in &points[1..] {
        let point = (*point).into();
        webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(point)));
    }
    let end = (*points.last().unwrap()).into();
    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Up,
        MouseButton::Primary,
        end,
    )));
}

fn ctrl_drag_primary_path(webview: &WebView, points: &[DevicePoint]) {
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Down, Key::Named(NamedKey::Control));
    event.event.modifiers = Modifiers::CONTROL;
    webview.notify_input_event(InputEvent::Keyboard(event));
    drag_primary_path(webview, points);
    let mut event = KeyboardEvent::from_state_and_key(KeyState::Up, Key::Named(NamedKey::Control));
    event.event.modifiers = Modifiers::CONTROL;
    webview.notify_input_event(InputEvent::Keyboard(event));
}

#[test]
fn test_select_multiple_mouse_drag_range_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    drag_primary_at_points(
        &webview,
        Point2D::new(20., 36.),
        Point2D::new(20., 84.),
    );
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("1,2,3".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_select_listbox_mouse_drag_moves_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    drag_primary_at_points(
        &webview,
        Point2D::new(20., 36.),
        Point2D::new(20., 84.),
    );
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("3".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_select_multiple_ctrl_click_toggles_once() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    ctrl_click_at_point(&webview, Point2D::new(20., 60.), MouseButton::Primary);
    ctrl_click_at_point(&webview, Point2D::new(20., 84.), MouseButton::Primary);
    ctrl_click_at_point(&webview, Point2D::new(20., 60.), MouseButton::Primary);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,3".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_select_multiple_ctrl_drag_restores_contracted_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    ctrl_drag_primary_path(
        &webview,
        &[
            Point2D::new(20., 36.),
            Point2D::new(20., 84.),
            Point2D::new(20., 60.),
        ],
    );
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,1,2".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_select_multiple_ctrl_drag_deselects_from_selected_anchor() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=5 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option selected>three</option><option>four</option><option>five</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    ctrl_drag_primary_path(
        &webview,
        &[Point2D::new(20., 60.), Point2D::new(20., 84.)],
    );
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_select_listbox_mouse_selection_notifies_on_release() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=3 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\"><option selected>one</option><option>two</option><option>three</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "window.events=[]; const select=document.getElementById('select'); select.addEventListener('input',()=>events.push('input')); select.addEventListener('change',()=>events.push('change'));",
    );

    click_at_point(&webview, Point2D::new(20., 36.), MouseButton::Primary);
    for _ in 0..100 {
        servo_test.servo().spin_event_loop();
    }
    let _ = evaluate_javascript(&servo_test, webview.clone(), "0");
    assert_eq!(
        JSValue::String("input,change".into()),
        evaluate_javascript(&servo_test, webview.clone(), "events.join(',')").unwrap()
    );
}

#[test]
fn test_select_multiple_drag_autoscroll_extends_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let rows = (0..30)
        .map(|index| format!("<option>row{index}</option>"))
        .collect::<String>();
    let url = Url::parse(&format!(
        "data:text/html,<!DOCTYPE html><select id=select multiple size=4 style=\"position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px\">{rows}</select>"
    ))
    .unwrap();
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(url)
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "window.events=[]; const select=document.getElementById('select'); select.addEventListener('input',()=>events.push('input')); select.addEventListener('change',()=>events.push('change'));",
    );

    let start = DevicePoint::new(20., 36.).into();
    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(start)));
    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Down,
        MouseButton::Primary,
        start,
    )));
    let below = DevicePoint::new(20., 300.).into();
    webview.notify_input_event(InputEvent::MouseMove(MouseMoveEvent::new(below)));
    for _ in 0..600 {
        servo_test.servo().spin_event_loop();
        std::thread::sleep(Duration::from_millis(1));
    }

    // Notification is deferred until release even though autoscroll ticks mutated the selection.
    assert_eq!(
        JSValue::String("".into()),
        evaluate_javascript(&servo_test, webview.clone(), "events.join(',')").unwrap()
    );

    webview.notify_input_event(InputEvent::MouseButton(MouseButtonEvent::new(
        MouseButtonAction::Up,
        MouseButton::Primary,
        below,
    )));
    spin_input_events(&servo_test);

    let Ok(JSValue::Number(selected_after_release)) = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "select.selectedOptions.length",
    ) else {
        panic!("selectedOptions.length should evaluate to a number");
    };
    assert!(
        selected_after_release >= 5.0,
        "autoscroll should extend the selection beyond the visible rows, got {selected_after_release}"
    );

    // Autoscroll stops at release: further idle time must not extend the selection.
    for _ in 0..300 {
        servo_test.servo().spin_event_loop();
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(
        Ok(JSValue::Number(selected_after_release)),
        evaluate_javascript(&servo_test, webview.clone(), "select.selectedOptions.length")
    );

    let _ = evaluate_javascript(&servo_test, webview.clone(), "0");
    assert_eq!(
        JSValue::String("input,change".into()),
        evaluate_javascript(&servo_test, webview.clone(), "events.join(',')").unwrap()
    );
}

#[test]
fn test_select_multiple_keyboard_focus_and_toggle() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=4><option selected>one</option><option>two</option><option>three</option><option>four</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_named_key_with_modifiers(&webview, NamedKey::ArrowDown, Modifiers::CONTROL);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_character_key(&webview, " ");
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,1".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_named_key_with_modifiers(&webview, NamedKey::ArrowDown, Modifiers::CONTROL);
    press_character_key(&webview, " ");
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,1,2".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_named_key_with_modifiers(&webview, NamedKey::ArrowUp, Modifiers::CONTROL);
    press_character_key(&webview, " ");
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0,2".into()),
        selected_option_indices(&servo_test, &webview)
    );
}


#[test]
fn test_select_multiple_shift_range_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=4><option selected>one</option><option>two</option><option>three</option><option>four</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );

    for (key, expected) in [
        (NamedKey::ArrowDown, "0,1"),
        (NamedKey::ArrowDown, "0,1,2"),
        (NamedKey::ArrowUp, "0,1"),
    ] {
        press_named_key_with_modifiers(&webview, key, Modifiers::SHIFT);
        spin_input_events(&servo_test);
        assert_eq!(
            JSValue::String(expected.into()),
            selected_option_indices(&servo_test, &webview)
        );
    }
}

#[test]
fn test_select_multiple_ctrl_shift_extends_selection() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=6><option selected>one</option><option>two</option><option>three</option><option>four</option><option>five</option><option>six</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );

    for _ in 0..2 {
        press_named_key_with_modifiers(&webview, NamedKey::ArrowDown, Modifiers::CONTROL);
    }
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );

    let ctrl_shift = Modifiers::CONTROL | Modifiers::SHIFT;
    for (key, expected) in [
        (NamedKey::ArrowDown, "0,2,3"),
        (NamedKey::ArrowDown, "0,2,3,4"),
        (NamedKey::ArrowUp, "0,2,3,4"),
    ] {
        press_named_key_with_modifiers(&webview, key, ctrl_shift);
        spin_input_events(&servo_test);
        assert_eq!(
            JSValue::String(expected.into()),
            selected_option_indices(&servo_test, &webview)
        );
    }

    for expected in ["0,2,4", "0,2,3,4"] {
        for state in [KeyState::Down, KeyState::Up] {
            let mut event = KeyboardEvent::from_state_and_key(state, Key::Character(" ".into()));
            event.event.modifiers = ctrl_shift;
            webview.notify_input_event(InputEvent::Keyboard(event));
        }
        spin_input_events(&servo_test);
        assert_eq!(
            JSValue::String(expected.into()),
            selected_option_indices(&servo_test, &webview)
        );
    }
}

#[test]
fn test_select_listbox_page_key_navigation() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=3><option selected>0</option><option>1</option><option>2</option><option disabled>3</option><option>4</option><option>5</option><option>6</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );

    for (key, expected) in [
        (NamedKey::PageDown, 4.0),
        (NamedKey::PageDown, 6.0),
        (NamedKey::PageDown, 6.0),
        (NamedKey::PageUp, 2.0),
        (NamedKey::PageUp, 0.0),
    ] {
        press_named_key(&webview, key);
        for _ in 0..10 {
            servo_test.servo().spin_event_loop();
        }
        assert_eq!(
            Ok(JSValue::Number(expected)),
            evaluate_javascript(
                &servo_test,
                webview.clone(),
                "document.getElementById('select').selectedIndex"
            )
        );
    }
}

#[test]
fn test_select_listbox_typeahead_navigation() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select size=3><option selected>alpha</option><option>amber</option><option>beta</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );

    for (key, expected) in [("a", 0.0), ("a", 1.0), ("m", 1.0), ("b", 2.0)] {
        if key == "b" {
            press_named_key(&webview, NamedKey::Home);
            for _ in 0..10 {
                servo_test.servo().spin_event_loop();
            }
        }
        press_character_key(&webview, key);
        for _ in 0..10 {
            servo_test.servo().spin_event_loop();
        }
        assert_eq!(
            Ok(JSValue::Number(expected)),
            evaluate_javascript(
                &servo_test,
                webview.clone(),
                "document.getElementById('select').selectedIndex"
            )
        );
    }
}

#[test]
fn test_select_multiple_typeahead_includes_spaces() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,<!DOCTYPE html><select id=select multiple size=3><option selected>a one</option><option>a two</option><option>other</option></select>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_character_key(&webview, "a");
    spin_input_events(&servo_test);
    press_character_key(&webview, " ");
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("0".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_character_key(&webview, "t");
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("1".into()),
        selected_option_indices(&servo_test, &webview)
    );

    press_character_key_with_modifiers(&webview, " ", Modifiers::CONTROL);
    spin_input_events(&servo_test);
    assert_eq!(
        JSValue::String("".into()),
        selected_option_indices(&servo_test, &webview)
    );
}

#[test]
fn test_control_rect_with_pinch_zoom() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,\
                    <!DOCTYPE html>\
                        <input id=input style=\"position: absolute; left: 100px; top: 50px; width: 100px; height: 50px; box-sizing: border-box;\">"
            )
            .unwrap(),
        )
        .build();
    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    // Pinch zoom at the origin.
    webview.adjust_pinch_zoom(2.0, Default::default());
    wait_for_webview_scene_to_be_up_to_date(&servo_test, &webview);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('input').focus()",
    );

    // The form control should be shown and then immediately hidden.
    servo_test.spin(|| delegate.number_of_controls_shown.get() != 1);
    assert_eq!(
        delegate.last_embedder_control_rect().min,
        DeviceIntPoint::new(200, 100)
    );
    assert_eq!(
        delegate.last_embedder_control_rect().size(),
        DeviceIntSize::new(200, 100)
    );
}

#[test]
fn test_control_rect_with_scrolling() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,\
                    <!DOCTYPE html>\
                        <input id=input style=\"position: absolute; left: 100px; top: 200px; width: 100px; height: 100px\">
                        <div style=\"width: 10000px; height: 1000px\"></div>"
            )
            .unwrap(),
        )
        .build();
    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    let point = DevicePoint::new(10., 10.);
    webview.notify_scroll_event(
        Scroll::Delta(WebViewVector::Device(point.to_vector())),
        WebViewPoint::Device(point),
    );
    wait_for_webview_scene_to_be_up_to_date(&servo_test, &webview);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('input').focus()",
    );

    // The form control should be shown and then immediately hidden.
    servo_test.spin(|| delegate.number_of_controls_shown.get() != 1);
    assert_eq!(
        delegate.last_embedder_control_rect().min,
        DeviceIntPoint::new(90, 190)
    );
}

#[test]
fn test_control_rect_in_iframe() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,\
                    <!DOCTYPE html>\
                        <iframe id=frame style=\"position: absolute; translate: 20px 20px; left: 30px; top: 30px; border: 0;\" \
                        srcdoc=\"<input id=input style='position: absolute; left: 10px; top: 10px; width: 100px; height: 100px'>\">"
            )
            .unwrap(),
        )
        .build();
    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('frame').contentDocument.getElementById('input').focus({ preventScroll: true })",
    );

    // The form control should be shown and then immediately hidden.
    servo_test.spin(|| delegate.number_of_controls_shown.get() != 1);
    assert_eq!(
        delegate.last_embedder_control_rect().min,
        DeviceIntPoint::new(60, 60)
    );
}

#[test]
fn test_input_mode_ime() {
    let servo_test = ServoTest::new();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(
            Url::parse(
                "data:text/html,\
                    <!DOCTYPE html>\
                    <input id=default>\
                    <input id=email inputmode=email>\
                    <input id=tel inputmode=tel>\
                    <input id=url inputmode=url>\
                    <input id=numeric inputmode=numeric>\
                    <input id=decimal inputmode=decimal>\
                    <input id=search inputmode=search>\
                    <input id=text inputmode=text>\
                    <input id=none inputmode=none>\
                    <input id=override type=email inputmode=tel>",
            )
            .unwrap(),
        )
        .build();

    show_webview_and_wait_for_rendering_to_be_ready(&servo_test, &webview, &delegate);

    let cases = [
        ("default", InputMethodType::Text),
        ("email", InputMethodType::Email),
        ("tel", InputMethodType::Tel),
        ("url", InputMethodType::Url),
        ("numeric", InputMethodType::Number),
        ("decimal", InputMethodType::Number),
        ("search", InputMethodType::Search),
        ("text", InputMethodType::Text),
        ("none", InputMethodType::Text),
        ("override", InputMethodType::Email),
    ];

    for (id, expected_type) in cases {
        delegate.reset();
        let _ = evaluate_javascript(
            &servo_test,
            webview.clone(),
            &format!("document.getElementById('{id}').focus()"),
        );
        let captured_delegate = delegate.clone();
        servo_test.spin(move || captured_delegate.number_of_controls_shown.get() != 1);
        let controls = delegate.controls_shown.borrow();
        assert_eq!(controls.len(), 1);
        let EmbedderControl::InputMethod(ime) = &controls[0] else {
            unreachable!("Expected embedder control to be an IME");
        };
        assert_eq!(ime.input_method_type(), expected_type);
    }
}
