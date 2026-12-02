/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! Notification API embedder-integration tests.

mod common;

use std::cell::RefCell;
use std::rc::Rc;

use embedder_traits::{EmbedderPermissionState, PermissionFeature};
use servo::{JSValue, Notification, WebView, WebViewBuilder, WebViewDelegate};
use servo_config::prefs::Preferences;

use crate::common::{ServoTest, evaluate_javascript};

#[derive(Default)]
struct NotificationDelegate {
    notifications: RefCell<Vec<Notification>>,
}

impl WebViewDelegate for NotificationDelegate {
    fn query_permission_state(
        &self,
        _webview: WebView,
        feature: PermissionFeature,
    ) -> EmbedderPermissionState {
        match feature {
            PermissionFeature::Notifications => EmbedderPermissionState::Granted,
            _ => EmbedderPermissionState::Prompt,
        }
    }

    fn show_notification(&self, _webview: WebView, notification: Notification) {
        self.notifications.borrow_mut().push(notification);
    }
}

#[test]
fn test_notification_click_and_close_event_routing() {
    let servo_test = ServoTest::new_with_builder(|builder| {
        let mut preferences = Preferences::default();
        preferences.dom_permissions_testing_allowed_in_nonsecure_contexts = true;
        preferences.dom_notification_enabled = true;
        builder.preferences(preferences)
    });
    let delegate = Rc::new(NotificationDelegate::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(url::Url::parse("data:text/html,<!DOCTYPE html><title>notifications</title>").unwrap())
        .build();

    let result = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "window.notificationClickCount = 0; window.notificationCloseCount = 0;          (() => {            const notification = new Notification('hello');            notification.onclick = () => { window.notificationClickCount += 1; };            notification.onclose = () => { window.notificationCloseCount += 1; };          })();          true",
    );
    assert_eq!(result, Ok(JSValue::Boolean(true)));

    servo_test.spin(|| delegate.notifications.borrow().is_empty());
    let notification_id = delegate.notifications.borrow()[0].id.clone();
    servo_test
        .servo()
        .activate_notification(webview.id(), notification_id.clone());
    let mut click_seen = false;
    for _ in 0..10 {
        let result = evaluate_javascript(&servo_test, webview.clone(), "window.notificationClickCount");
        if result == Ok(JSValue::Number(1.0)) {
            click_seen = true;
            break;
        }
    }
    assert!(click_seen, "notification click event did not run");

    servo_test
        .servo()
        .notify_notification_closed(webview.id(), notification_id.clone());
    servo_test
        .servo()
        .notify_notification_closed(webview.id(), notification_id);
    for _ in 0..10 {
        let result = evaluate_javascript(&servo_test, webview.clone(), "window.notificationCloseCount");
        if result == Ok(JSValue::Number(1.0)) {
            return;
        }
    }
    panic!("external notification close event did not run exactly once");
}
