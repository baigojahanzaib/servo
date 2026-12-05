/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! WebGL worker integration tests.
mod common;

use std::rc::Rc;

use http::{HeaderName, HeaderValue};
use http_body_util::combinators::BoxBody;
use hyper::body::{Bytes, Incoming};
use hyper::{Request as HyperRequest, Response as HyperResponse};
use net::test_util::{make_body, make_server};
use servo::{JSValue, WebViewBuilder};
use servo_config::prefs::Preferences;

use crate::common::{ServoTest, WebViewDelegateImpl, evaluate_javascript};

/// WebGL 2 contexts must be creatable from a constructor-created OffscreenCanvas
/// inside a dedicated worker, not only from canvas elements on the window thread.
#[test]
fn test_webgl2_offscreen_canvas_in_worker() {
    assert!(
        cfg!(feature = "webgl"),
        "Build this test with the `webgl` feature, or getContext() always returns null",
    );

    static PAGE: &str = r#"<!DOCTYPE html>
<script>
window.workerResult = null;
window.blobWorkerResult = null;
const worker = new Worker('/worker.js');
worker.onmessage = event => { window.workerResult = event.data; };
worker.onerror = event => { window.workerResult = 'error:' + event.message; };
worker.postMessage(null);
const source = "onmessage = () => {" +
  "const canvas = new OffscreenCanvas(8, 8);" +
  "const gl = canvas.getContext('webgl2');" +
  "postMessage(gl instanceof WebGL2RenderingContext ? 'ok' : (gl ? 'wrong-type' : 'null'));" +
"}";
const blobWorker = new Worker(URL.createObjectURL(new Blob([source], {type: 'text/javascript'})));
blobWorker.onmessage = event => { window.blobWorkerResult = event.data; };
blobWorker.onerror = event => { window.blobWorkerResult = 'error:' + event.message; };
blobWorker.postMessage(null);
</script>"#;
    static WORKER: &str = r#"onmessage = () => {
  try {
    const canvas = new OffscreenCanvas(8, 8);
    const gl = canvas.getContext('webgl2');
    postMessage(gl instanceof WebGL2RenderingContext ? 'ok' : (gl ? 'wrong-type' : 'null'));
  } catch (error) {
    postMessage('exception:' + error.message);
  }
}"#;
    let handler =
        move |request: HyperRequest<Incoming>,
              response: &mut HyperResponse<BoxBody<Bytes, hyper::Error>>| {
            if request.uri().path() == "/worker.js" {
                response.headers_mut().insert(
                    HeaderName::from_static("content-type"),
                    HeaderValue::from_static("text/javascript"),
                );
                *response.body_mut() = make_body(WORKER.as_bytes().to_vec());
            } else {
                response.headers_mut().insert(
                    HeaderName::from_static("content-type"),
                    HeaderValue::from_static("text/html"),
                );
                *response.body_mut() = make_body(PAGE.as_bytes().to_vec());
            }
        };
    let servo_test = ServoTest::new_with_builder(|builder| {
        let mut preferences = Preferences::default();
        preferences.network_http_proxy_uri = String::new();
        preferences.network_https_proxy_uri = String::new();
        preferences.dom_webgl2_enabled = true;
        preferences.dom_testutils_enabled = true;
        builder.preferences(preferences)
    });
    let (server, url) = make_server(handler);
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .url(url.url().into_url())
        .delegate(delegate.clone())
        .build();
    servo_test.spin(|| !delegate.load_status_changed.get());

    let mut result = Ok(JSValue::Null);
    for _ in 0..200 {
        result = evaluate_javascript(&servo_test, webview.clone(), "window.workerResult");
        if result != Ok(JSValue::Null) {
            break;
        }
    }
    let mut blob_result = Ok(JSValue::Null);
    for _ in 0..200 {
        blob_result = evaluate_javascript(&servo_test, webview.clone(), "window.blobWorkerResult");
        if blob_result != Ok(JSValue::Null) {
            break;
        }
    }
    server.close();
    assert_eq!(result, Ok(JSValue::String("ok".into())));
    assert_eq!(blob_result, Ok(JSValue::String("ok".into())));
    assert_eq!(delegate.crashes.get(), 0);
}
