/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use embedder_traits::ClipboardPayload;
use servo_base::generic_channel::GenericCallback;

use crate::WebView;

/// A request for the rich item contents of the system clipboard, mirroring
/// [`StringRequest`] for `navigator.clipboard.read()`.
pub struct ClipboardItemsRequest {
    pub(crate) result_sender: GenericCallback<Result<Vec<ClipboardPayload>, String>>,
    response_sent: bool,
}

impl ClipboardItemsRequest {
    pub fn success(mut self, items: Vec<ClipboardPayload>) {
        let _ = self.result_sender.send(Ok(items));
        self.response_sent = true;
    }

    pub fn failure(mut self, message: String) {
        let _ = self.result_sender.send(Err(message));
        self.response_sent = true;
    }
}

impl From<GenericCallback<Result<Vec<ClipboardPayload>, String>>> for ClipboardItemsRequest {
    fn from(result_sender: GenericCallback<Result<Vec<ClipboardPayload>, String>>) -> Self {
        Self {
            result_sender,
            response_sent: false,
        }
    }
}

impl Drop for ClipboardItemsRequest {
    fn drop(&mut self) {
        if !self.response_sent {
            let _ = self
                .result_sender
                .send(Err("No response sent to request.".into()));
        }
    }
}

pub struct StringRequest {
    pub(crate) result_sender: GenericCallback<Result<String, String>>,
    response_sent: bool,
}

impl StringRequest {
    pub fn success(mut self, string: String) {
        let _ = self.result_sender.send(Ok(string));
        self.response_sent = true;
    }

    pub fn failure(mut self, message: String) {
        let _ = self.result_sender.send(Err(message));
        self.response_sent = true;
    }
}

impl From<GenericCallback<Result<String, String>>> for StringRequest {
    fn from(result_sender: GenericCallback<Result<String, String>>) -> Self {
        Self {
            result_sender,
            response_sent: false,
        }
    }
}

impl Drop for StringRequest {
    fn drop(&mut self) {
        if !self.response_sent {
            let _ = self
                .result_sender
                .send(Err("No response sent to request.".into()));
        }
    }
}

/// A delegate that is responsible for accessing the system clipboard. On Mac, Windows, and
/// Linux if the `clipboard` feature is enabled, a default delegate is automatically used
/// that implements clipboard support. An embedding application can override this delegate
/// by using this trait.
pub trait ClipboardDelegate {
    /// A request to clear all contents of the system clipboard.
    fn clear(&self, _webview: WebView) {}

    /// A request to get the text contents of the system clipboard. Once the contents are
    /// retrieved the embedder should call [`StringRequest::success`] with the text or
    /// [`StringRequest::failure`] with a failure message.
    fn get_text(&self, _webview: WebView, _request: StringRequest) {}

    /// A request to set the text contents of the system clipboard to `new_contents`.
    fn set_text(&self, _webview: WebView, _new_contents: String) {}

    /// A request to get the rich item contents of the system clipboard for
    /// `navigator.clipboard.read()`. Embedders that do not override this
    /// provide no rich clipboard: the dropped request fails, which surfaces
    /// as a rejected promise in content.
    fn get_items(&self, _webview: WebView, _request: ClipboardItemsRequest) {}

    /// A request to set the system clipboard contents from rich payload
    /// items for `navigator.clipboard.write()`. The default implementation
    /// falls back to the first textual representation via
    /// [`ClipboardDelegate::set_text`].
    fn set_items(&self, webview: WebView, items: Vec<ClipboardPayload>) {
        for item in items {
            match item {
                ClipboardPayload::Text(text) => {
                    self.set_text(webview, text);
                    return;
                },
                ClipboardPayload::Html {
                    alt_text: Some(alt_text),
                    ..
                } => {
                    self.set_text(webview, alt_text);
                    return;
                },
                _ => {},
            }
        }
    }
}

pub(crate) struct DefaultClipboardDelegate;

impl ClipboardDelegate for DefaultClipboardDelegate {
    fn clear(&self, _webview: WebView) {
        clipboard::clear();
    }

    fn get_text(&self, _webview: WebView, request: StringRequest) {
        clipboard::get_text(request);
    }

    fn set_text(&self, _webview: WebView, new_contents: String) {
        clipboard::set_text(new_contents);
    }

    fn get_items(&self, _webview: WebView, request: ClipboardItemsRequest) {
        clipboard::get_items(request);
    }

    fn set_items(&self, _webview: WebView, items: Vec<ClipboardPayload>) {
        clipboard::set_items(items);
    }
}

mod fallback_clipboard {
    use std::sync::{LockResult, Mutex, OnceLock};

    use crate::clipboard_delegate::StringRequest;

    /// If the clipboard cannot be accessed, we fall back to a simple `String` to store
    /// text for the clipboard. This obviously does not work across processes.
    static SHARED_FALLBACK_CLIPBOARD: OnceLock<Mutex<String>> = OnceLock::new();

    fn with_shared_clipboard(callback: impl FnOnce(&mut String)) {
        let clipboard_mutex =
            SHARED_FALLBACK_CLIPBOARD.get_or_init(|| Mutex::new(Default::default()));
        if let LockResult::Ok(mut string) = clipboard_mutex.lock() {
            callback(&mut string)
        }
    }

    pub(super) fn clear() {
        with_shared_clipboard(|clipboard_string| {
            clipboard_string.clear();
        });
    }

    pub(super) fn get_text(request: StringRequest) {
        with_shared_clipboard(move |clipboard_string| request.success(clipboard_string.clone()));
    }

    pub(super) fn set_text(new_contents: String) {
        with_shared_clipboard(move |clipboard_string| {
            *clipboard_string = new_contents;
        });
    }
}

#[cfg(all(
    feature = "clipboard",
    not(any(target_os = "android", target_env = "ohos"))
))]
mod clipboard {
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use arboard::Clipboard;
    use parking_lot::Mutex;

    use super::StringRequest;
    use crate::clipboard_delegate::fallback_clipboard;

    /// Clipboard operations silently degrade to an in-process string when the
    /// OS clipboard is unavailable — warn loudly once instead of leaving an
    /// invisible debugging trap.
    static FALLBACK_WARNED: AtomicBool = AtomicBool::new(false);

    fn warn_fallback_once(operation: &str, error: &arboard::Error) {
        if !FALLBACK_WARNED.swap(true, Ordering::Relaxed) {
            log::warn!(
                "OS clipboard {operation} failed ({error}); clipboard operations are falling back \
                 to a process-local in-memory store. Copy/paste will NOT reach the system clipboard."
            );
        }
    }

    /// A shared clipboard for use by the [`DefaultClipboardDelegate`](super::DefaultClipboardDelegate).
    /// This is protected by a mutex so that it can only be used by one thread at a time.
    /// The `arboard` documentation suggests that more than one thread shouldn't try to access
    /// the Windows clipboard at a time. See <https://docs.rs/arboard/latest/arboard/struct.Clipboard.html>.
    static SHARED_CLIPBOARD: OnceLock<Option<Mutex<Clipboard>>> = OnceLock::new();

    fn with_shared_clipboard<ResultType>(
        callback: impl FnOnce(&mut Clipboard) -> Result<ResultType, arboard::Error>,
    ) -> Result<ResultType, arboard::Error> {
        match SHARED_CLIPBOARD.get_or_init(|| Clipboard::new().ok().map(Mutex::new)) {
            Some(clipboard_mutex) => callback(&mut clipboard_mutex.lock()),
            None => Err(arboard::Error::ClipboardNotSupported),
        }
    }

    pub(super) fn clear() {
        if let Err(error) = with_shared_clipboard(|clipboard| clipboard.clear()) {
            warn_fallback_once("clear", &error);
            fallback_clipboard::clear();
        }
    }

    pub(super) fn get_text(request: StringRequest) {
        match with_shared_clipboard(|clipboard| clipboard.get_text()) {
            Ok(text) => {
                request.success(text);
                return;
            },
            Err(error) => warn_fallback_once("get_text", &error),
        }
        fallback_clipboard::get_text(request);
    }

    pub(super) fn set_text(new_contents: String) {
        if let Err(error) = with_shared_clipboard(|clipboard| clipboard.set_text(&new_contents)) {
            warn_fallback_once("set_text", &error);
            fallback_clipboard::set_text(new_contents);
        }
    }

    /// Clipboard image dimensions are capped so a hostile or corrupt clipboard
    /// cannot OOM the process through a giant decode allocation.
    const MAX_CLIPBOARD_IMAGE_DIMENSION: u32 = 16_384;

    pub(super) fn get_items(request: super::ClipboardItemsRequest) {
        let result = with_shared_clipboard(|clipboard| {
            let mut items = Vec::new();
            if let Ok(image) = clipboard.get().image() {
                if image.width <= MAX_CLIPBOARD_IMAGE_DIMENSION as usize &&
                    image.height <= MAX_CLIPBOARD_IMAGE_DIMENSION as usize
                {
                    if let Some(rgba) = image::RgbaImage::from_raw(
                        image.width as u32,
                        image.height as u32,
                        image.bytes.to_vec(),
                    )
                    {
                        let mut png_bytes = std::io::Cursor::new(Vec::new());
                        if image::DynamicImage::ImageRgba8(rgba)
                            .write_to(&mut png_bytes, image::ImageFormat::Png)
                            .is_ok()
                        {
                            items.push(embedder_traits::ClipboardPayload::ImagePng(
                                png_bytes.into_inner(),
                            ));
                        }
                    }
                }
            }
            if let Ok(html) = clipboard.get().html() &&
                !html.is_empty()
            {
                let alt_text = clipboard.get_text().ok().filter(|text| !text.is_empty());
                // The plain-text alternative is a representation of the same
                // clipboard content in its own right — expose it alongside
                // the html so `item.types` lists both, as Chrome does.
                if let Some(text) = alt_text.clone() {
                    items.push(embedder_traits::ClipboardPayload::Text(text));
                }
                items.push(embedder_traits::ClipboardPayload::Html { html, alt_text });
            } else if let Ok(text) = clipboard.get_text() &&
                !text.is_empty()
            {
                items.push(embedder_traits::ClipboardPayload::Text(text));
            }
            Ok(items)
        });
        match result {
            Ok(items) => request.success(items),
            Err(error) => request.failure(format!("System clipboard unavailable: {error}")),
        }
    }

    pub(super) fn set_items(items: Vec<embedder_traits::ClipboardPayload>) {
        // Platform constraint: arboard performs one clipboard-ownership
        // operation per call, and on X11/Wayland each operation replaces the
        // previous one — formats cannot be accumulated across calls. Choose
        // the richest single representation instead of clobbering repeatedly:
        // html carries its plain-text alternative within the same operation,
        // then image, then plain text. If the chosen rich write fails or the
        // payload is unusable, fall back to the plain-text representation so
        // a write never silently leaves stale clipboard contents behind a
        // fulfilled promise.
        let mut html_payload = None;
        let mut image_payload = None;
        let mut text_fallback = None;
        for item in items {
            match item {
                embedder_traits::ClipboardPayload::Text(text) => {
                    text_fallback = Some(text);
                },
                embedder_traits::ClipboardPayload::Html { html, alt_text } => {
                    if let Some(alt_text) = alt_text {
                        text_fallback = Some(alt_text);
                    }
                    // An empty html representation carries nothing — treat it
                    // as absent so it cannot displace a valid image payload
                    // in the richest-format selection below.
                    if !html.is_empty() {
                        html_payload = Some(html);
                    }
                },
                embedder_traits::ClipboardPayload::ImagePng(png_bytes) => {
                    image_payload = Some(png_bytes);
                },
            }
        }

        let _ = with_shared_clipboard(|clipboard| {
            let mut write_error = None;
            let mut wrote_any = false;
            if let Some(html) = html_payload {
                let alt = text_fallback.clone().unwrap_or_default();
                match clipboard.set().html(&html, Some(&alt)) {
                    Ok(()) => wrote_any = true,
                    Err(error) => write_error = Some(error),
                }
            } else if let Some(png_bytes) = image_payload {
                if let Ok(decoded) =
                    image::load_from_memory_with_format(&png_bytes, image::ImageFormat::Png)
                {
                    let rgba = decoded.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    if width <= MAX_CLIPBOARD_IMAGE_DIMENSION &&
                        height <= MAX_CLIPBOARD_IMAGE_DIMENSION
                    {
                        let image_data = arboard::ImageData {
                            width: width as usize,
                            height: height as usize,
                            bytes: rgba.into_raw().into(),
                        };
                        match clipboard.set().image(image_data) {
                            Ok(()) => wrote_any = true,
                            Err(error) => write_error = Some(error),
                        }
                    }
                }
            }
            if !wrote_any {
                if let Some(text) = text_fallback {
                    if let Err(error) = clipboard.set_text(&text) {
                        warn_fallback_once("set_text", &error);
                    }
                } else if let Some(error) = write_error {
                    warn_fallback_once("set_items", &error);
                }
            }
            Ok(())
        });
    }

}

#[cfg(all(feature = "clipboard", target_env = "ohos"))]
mod clipboard {
    use super::StringRequest;
    use crate::clipboard_delegate::fallback_clipboard;

    pub(super) fn get_items(request: super::ClipboardItemsRequest) {
        request.failure("Rich clipboard items are not supported on this platform".into());
    }

    pub(super) fn set_items(_items: Vec<embedder_traits::ClipboardPayload>) {}

    pub(super) fn clear() {
        if let Err(error) = ohos_pasteboard::clear() {
            log::warn!(
                "OHOS pasteboard clear failed ({error}); using in-memory fallback_clipboard"
            );
            fallback_clipboard::clear();
        }
    }

    pub(super) fn get_text(request: StringRequest) {
        match ohos_pasteboard::get_text() {
            Ok(text) => request.success(text),
            Err(ohos_pasteboard::Error::NoText) => request.success(String::new()),
            Err(error) => {
                log::warn!(
                    "OHOS pasteboard get_text failed ({error}); using in-memory fallback_clipboard"
                );
                fallback_clipboard::get_text(request);
            },
        }
    }

    pub(super) fn set_text(new_contents: String) {
        if let Err(error) = ohos_pasteboard::set_text(&new_contents) {
            log::warn!(
                "OHOS pasteboard set_text failed ({error}); using in-memory fallback_clipboard"
            );
            fallback_clipboard::set_text(new_contents);
        }
    }
}

#[cfg(any(
    not(feature = "clipboard"),
    all(feature = "clipboard", target_os = "android")
))]
mod clipboard {
    use super::StringRequest;
    use crate::clipboard_delegate::fallback_clipboard;

    pub(super) fn clear() {
        fallback_clipboard::clear();
    }

    pub(super) fn get_text(request: StringRequest) {
        fallback_clipboard::get_text(request);
    }

    pub(super) fn set_text(new_contents: String) {
        fallback_clipboard::set_text(new_contents);
    }

    pub(super) fn get_items(request: super::ClipboardItemsRequest) {
        request.failure("Rich clipboard items are not supported on this platform".into());
    }

    pub(super) fn set_items(_items: Vec<embedder_traits::ClipboardPayload>) {}
}
