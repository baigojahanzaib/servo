/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use embedder_traits::ClipboardPayload;
use servo_base::generic_channel::GenericCallback;

use crate::WebView;

/// Maximum decoded image dimension (width or height) accepted when transcoding
/// clipboard images between RGBA and PNG, guarding against OOM on malformed inputs.
#[cfg(all(
    feature = "clipboard",
    not(any(target_os = "android", target_env = "ohos"))
))]
const MAX_CLIPBOARD_IMAGE_DIM: u32 = 16_384;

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

pub struct ClipboardWriteRequest {
    pub(crate) result_sender: GenericCallback<Result<(), String>>,
    response_sent: bool,
}

impl ClipboardWriteRequest {
    pub fn success(mut self) {
        let _ = self.result_sender.send(Ok(()));
        self.response_sent = true;
    }

    pub fn failure(mut self, message: String) {
        let _ = self.result_sender.send(Err(message));
        self.response_sent = true;
    }
}

impl From<GenericCallback<Result<(), String>>> for ClipboardWriteRequest {
    fn from(result_sender: GenericCallback<Result<(), String>>) -> Self {
        Self {
            result_sender,
            response_sent: false,
        }
    }
}

impl Drop for ClipboardWriteRequest {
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

    /// A request to get rich contents (`text/plain`, `text/html`, `image/png`) from the system
    /// clipboard.
    fn get_items(&self, _webview: WebView, request: ClipboardItemsRequest) {
        fallback_clipboard::get_items(request);
    }

    /// A request to set rich contents (`text/plain`, `text/html`, `image/png`) on the system
    /// clipboard.
    fn set_items(
        &self,
        webview: WebView,
        items: Vec<ClipboardPayload>,
        request: ClipboardWriteRequest,
    ) {
        if let Some(text) = items.iter().find_map(|item| match item {
            ClipboardPayload::Text(s) => Some(s.clone()),
            ClipboardPayload::Html {
                alt_text: Some(alt),
                ..
            } => Some(alt.clone()),
            _ => None,
        }) {
            self.set_text(webview, text);
        }
        fallback_clipboard::set_items(items);
        request.success();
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

    fn set_items(
        &self,
        _webview: WebView,
        items: Vec<ClipboardPayload>,
        request: ClipboardWriteRequest,
    ) {
        clipboard::set_items(items, request);
    }
}

mod fallback_clipboard {
    use std::sync::{LockResult, Mutex, OnceLock};

    use embedder_traits::ClipboardPayload;

    use crate::clipboard_delegate::{ClipboardItemsRequest, StringRequest};

    /// If the OS clipboard cannot be accessed, we fall back to an in-process store
    /// holding rich clipboard items. This does not work across processes.
    static SHARED_FALLBACK_CLIPBOARD: OnceLock<Mutex<Vec<ClipboardPayload>>> = OnceLock::new();

    fn with_shared_clipboard(callback: impl FnOnce(&mut Vec<ClipboardPayload>)) {
        let clipboard_mutex =
            SHARED_FALLBACK_CLIPBOARD.get_or_init(|| Mutex::new(Default::default()));
        if let LockResult::Ok(mut items) = clipboard_mutex.lock() {
            callback(&mut items)
        }
    }

    pub(super) fn clear() {
        with_shared_clipboard(|items| {
            items.clear();
        });
    }

    pub(super) fn get_text(request: StringRequest) {
        with_shared_clipboard(move |items| {
            let text = items
                .iter()
                .find_map(|item| match item {
                    ClipboardPayload::Text(s) => Some(s.clone()),
                    ClipboardPayload::Html {
                        alt_text: Some(alt),
                        ..
                    } => Some(alt.clone()),
                    _ => None,
                })
                .unwrap_or_default();
            request.success(text);
        });
    }

    pub(super) fn set_text(new_contents: String) {
        with_shared_clipboard(move |items| {
            items.clear();
            items.push(ClipboardPayload::Text(new_contents));
        });
    }

    pub(super) fn get_items(request: ClipboardItemsRequest) {
        with_shared_clipboard(move |items| {
            request.success(items.clone());
        });
    }

    pub(super) fn set_items(new_items: Vec<ClipboardPayload>) {
        with_shared_clipboard(move |items| {
            *items = new_items;
        });
    }
}

#[cfg(all(
    feature = "clipboard",
    not(any(target_os = "android", target_env = "ohos"))
))]
mod clipboard {
    use std::borrow::Cow;
    use std::collections::hash_map::DefaultHasher;
    use std::hash::{Hash, Hasher};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, Ordering};

    use arboard::{Clipboard, ImageData};
    use embedder_traits::ClipboardPayload;
    use image::codecs::png::PngEncoder;
    use image::{ColorType, ImageEncoder, ImageFormat};
    use parking_lot::Mutex;

    use super::{
        ClipboardItemsRequest, ClipboardWriteRequest, MAX_CLIPBOARD_IMAGE_DIM, StringRequest,
    };
    use crate::clipboard_delegate::fallback_clipboard;

    /// Clipboard operations silently degrade to an in-process store when the
    /// OS clipboard is unavailable — warn loudly once instead of leaving an
    /// invisible debugging trap.
    static FALLBACK_WARNED: AtomicBool = AtomicBool::new(false);

    /// Companion HTML cache paired with the alt-text/plain-text written to `arboard::set_html`.
    /// `arboard` 3.7 exposes `set_html` but not `get_html`; caching here preserves HTML
    /// round-trips while the OS clipboard text remains unchanged, and invalidates automatically
    /// if external apps overwrite the clipboard.
    static LAST_HTML_ENTRY: OnceLock<Mutex<Option<(Option<String>, String)>>> = OnceLock::new();

    struct CachedImageCompanions {
        width: usize,
        height: usize,
        rgba_hash: u64,
        plain_text: Option<String>,
        html: Option<(String, Option<String>)>,
    }

    /// Companion text/HTML formats written alongside an `image/png` in a single
    /// `ClipboardItem`. `arboard` writes one format at a time, so we keep the
    /// companion formats keyed by `(width, height, rgba_hash)` and invalidate
    /// automatically when the OS clipboard image changes externally.
    static LAST_IMAGE_COMPANIONS: OnceLock<Mutex<Option<CachedImageCompanions>>> = OnceLock::new();

    fn hash_rgba(rgba: &[u8]) -> u64 {
        let mut hasher = DefaultHasher::new();
        rgba.hash(&mut hasher);
        hasher.finish()
    }

    fn set_last_image_companions(entry: Option<CachedImageCompanions>) {
        let mutex = LAST_IMAGE_COMPANIONS.get_or_init(|| Mutex::new(None));
        *mutex.lock() = entry;
    }

    fn get_matching_image_companions(
        width: usize,
        height: usize,
        rgba: &[u8],
    ) -> (Option<String>, Option<(String, Option<String>)>) {
        let mutex = LAST_IMAGE_COMPANIONS.get_or_init(|| Mutex::new(None));
        let mut guard = mutex.lock();
        if let Some(ref entry) = *guard {
            if entry.width == width && entry.height == height && entry.rgba_hash == hash_rgba(rgba)
            {
                return (entry.plain_text.clone(), entry.html.clone());
            }
            *guard = None;
        }
        (None, None)
    }

    #[cfg(target_os = "linux")]
    fn try_read_external_html() -> Option<String> {
        use std::io::Read;
        use std::process::{Command, Stdio};
        use std::time::{Duration, Instant};

        let mut child = if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            Command::new("wl-paste")
                .args(["--no-newline", "--type", "text/html"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        } else if std::env::var_os("DISPLAY").is_some() {
            Command::new("xclip")
                .args(["-o", "-selection", "clipboard", "-t", "text/html"])
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .ok()
        } else {
            None
        }?;

        let mut stdout = child.stdout.take()?;
        let reader = std::thread::spawn(move || {
            let mut out = Vec::new();
            let _ = stdout.read_to_end(&mut out);
            out
        });

        let deadline = Instant::now() + Duration::from_millis(250);
        let status = loop {
            match child.try_wait() {
                Ok(Some(status)) => break status,
                Ok(None) => {
                    if Instant::now() >= deadline {
                        let _ = child.kill();
                        let _ = child.wait();
                        let _ = reader.join();
                        return None;
                    }
                    std::thread::sleep(Duration::from_millis(5));
                },
                Err(_) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = reader.join();
                    return None;
                },
            }
        };
        let out = reader.join().ok()?;
        if !status.success() || out.is_empty() {
            return None;
        }
        String::from_utf8(out).ok()
    }

    #[cfg(not(target_os = "linux"))]
    fn try_read_external_html() -> Option<String> {
        None
    }

    fn set_last_html(entry: Option<(Option<String>, String)>) {
        let mutex = LAST_HTML_ENTRY.get_or_init(|| Mutex::new(None));
        *mutex.lock() = entry;
    }

    fn get_matching_html(current_text: &str) -> Option<(String, Option<String>)> {
        let mutex = LAST_HTML_ENTRY.get_or_init(|| Mutex::new(None));
        let mut guard = mutex.lock();
        if let Some((ref alt_text, ref html)) = *guard {
            let expected = alt_text.as_deref().unwrap_or(html.as_str());
            if current_text == expected {
                return Some((html.clone(), alt_text.clone()));
            }
            // OS clipboard text changed externally — invalidate cached HTML.
            *guard = None;
        }
        None
    }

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

    fn decode_png_to_rgba(png_bytes: &[u8]) -> Option<(usize, usize, Vec<u8>)> {
        let img = image::load_from_memory_with_format(png_bytes, ImageFormat::Png).ok()?;
        let width = img.width();
        let height = img.height();
        if width == 0 ||
            height == 0 ||
            width > MAX_CLIPBOARD_IMAGE_DIM ||
            height > MAX_CLIPBOARD_IMAGE_DIM
        {
            return None;
        }
        let rgba = img.to_rgba8();
        Some((width as usize, height as usize, rgba.into_raw()))
    }

    fn encode_rgba_to_png(width: usize, height: usize, rgba: &[u8]) -> Option<Vec<u8>> {
        let w = u32::try_from(width).ok()?;
        let h = u32::try_from(height).ok()?;
        if w == 0 || h == 0 || w > MAX_CLIPBOARD_IMAGE_DIM || h > MAX_CLIPBOARD_IMAGE_DIM {
            return None;
        }
        let expected_len = (w as usize).checked_mul(h as usize)?.checked_mul(4)?;
        if rgba.len() != expected_len {
            return None;
        }
        let mut out = Vec::new();
        let encoder = PngEncoder::new(&mut out);
        encoder
            .write_image(rgba, w, h, ColorType::Rgba8.into())
            .ok()?;
        Some(out)
    }

    pub(super) fn clear() {
        set_last_html(None);
        set_last_image_companions(None);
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
        set_last_html(None);
        set_last_image_companions(None);
        if let Err(error) = with_shared_clipboard(|clipboard| clipboard.set_text(&new_contents)) {
            warn_fallback_once("set_text", &error);
            fallback_clipboard::set_text(new_contents);
        }
    }

    pub(super) fn get_items(request: ClipboardItemsRequest) {
        let os_result = with_shared_clipboard(|clipboard| {
            let mut payloads = Vec::new();
            let mut saw_os_error: Option<arboard::Error> = None;

            match clipboard.get_text() {
                Ok(text) => {
                    if let Some((html, alt_text)) = get_matching_html(&text) {
                        payloads.push(ClipboardPayload::Html { html, alt_text });
                    } else if let Some(external_html) = try_read_external_html() {
                        payloads.push(ClipboardPayload::Html {
                            html: external_html,
                            alt_text: Some(text.clone()),
                        });
                    }
                    payloads.push(ClipboardPayload::Text(text));
                },
                Err(arboard::Error::ContentNotAvailable) => {
                    if let Some(external_html) = try_read_external_html() {
                        payloads.push(ClipboardPayload::Html {
                            html: external_html,
                            alt_text: None,
                        });
                    }
                },
                Err(err) => saw_os_error = Some(err),
            }

            match clipboard.get_image() {
                Ok(image) => {
                    let (companion_text, companion_html) = get_matching_image_companions(
                        image.width,
                        image.height,
                        image.bytes.as_ref(),
                    );
                    if let Some((html, alt_text)) = companion_html {
                        if !payloads
                            .iter()
                            .any(|p| matches!(p, ClipboardPayload::Html { .. }))
                        {
                            payloads.push(ClipboardPayload::Html { html, alt_text });
                        }
                    }
                    if let Some(text) = companion_text {
                        if !payloads
                            .iter()
                            .any(|p| matches!(p, ClipboardPayload::Text(_)))
                        {
                            payloads.push(ClipboardPayload::Text(text));
                        }
                    }
                    if let Some(png_bytes) =
                        encode_rgba_to_png(image.width, image.height, image.bytes.as_ref())
                    {
                        payloads.push(ClipboardPayload::ImagePng(png_bytes));
                    }
                },
                Err(arboard::Error::ContentNotAvailable) => {},
                Err(err) => {
                    if saw_os_error.is_none() {
                        saw_os_error = Some(err);
                    }
                },
            }

            if payloads.is_empty() {
                if let Some(err) = saw_os_error {
                    return Err(err);
                }
            }
            Ok(payloads)
        });

        match os_result {
            Ok(payloads) => request.success(payloads),
            Err(error) => {
                warn_fallback_once("get_items", &error);
                fallback_clipboard::get_items(request);
            },
        }
    }

    pub(super) fn set_items(items: Vec<ClipboardPayload>, request: ClipboardWriteRequest) {
        if items.is_empty() {
            set_last_image_companions(None);
            clear();
            request.success();
            return;
        }

        let plain_text = items.iter().find_map(|item| match item {
            ClipboardPayload::Text(s) => Some(s.clone()),
            _ => None,
        });
        let html_item = items.iter().find_map(|item| match item {
            ClipboardPayload::Html { html, alt_text } => Some((html.clone(), alt_text.clone())),
            _ => None,
        });
        let image_item = items.iter().find_map(|item| match item {
            ClipboardPayload::ImagePng(bytes) => Some(bytes.clone()),
            _ => None,
        });

        let decoded_image = if let Some(png_bytes) = image_item {
            let Some((width, height, rgba)) = decode_png_to_rgba(&png_bytes) else {
                request.failure("Invalid or oversized PNG image".to_owned());
                return;
            };
            Some((width, height, rgba))
        } else {
            None
        };

        let os_result = with_shared_clipboard(|clipboard| {
            if let Some((width, height, rgba)) = decoded_image {
                let rgba_hash = hash_rgba(&rgba);
                set_last_html(None);
                let res = clipboard.set_image(ImageData {
                    width,
                    height,
                    bytes: Cow::Owned(rgba),
                });
                if res.is_ok() {
                    if plain_text.is_some() || html_item.is_some() {
                        set_last_image_companions(Some(CachedImageCompanions {
                            width,
                            height,
                            rgba_hash,
                            plain_text,
                            html: html_item,
                        }));
                    } else {
                        set_last_image_companions(None);
                    }
                }
                res
            } else if let Some((html, alt_text)) = html_item {
                set_last_image_companions(None);
                let effective_alt = alt_text.or(plain_text);
                set_last_html(Some((effective_alt.clone(), html.clone())));
                clipboard.set_html(html.as_str(), effective_alt.as_deref())
            } else if let Some(text) = plain_text {
                set_last_image_companions(None);
                set_last_html(None);
                clipboard.set_text(&text)
            } else {
                set_last_image_companions(None);
                set_last_html(None);
                clipboard.clear()
            }
        });

        if let Err(error) = os_result {
            warn_fallback_once("set_items", &error);
            fallback_clipboard::set_items(items);
        }
        request.success();
    }
}

#[cfg(all(feature = "clipboard", target_env = "ohos"))]
mod clipboard {
    use embedder_traits::ClipboardPayload;

    use super::{ClipboardItemsRequest, ClipboardWriteRequest, StringRequest};
    use crate::clipboard_delegate::fallback_clipboard;

    pub(super) fn clear() {
        fallback_clipboard::clear();
        if let Err(error) = ohos_pasteboard::clear() {
            log::warn!(
                "OHOS pasteboard clear failed ({error}); using in-memory fallback_clipboard"
            );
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
        fallback_clipboard::set_text(new_contents.clone());
        if let Err(error) = ohos_pasteboard::set_text(&new_contents) {
            log::warn!(
                "OHOS pasteboard set_text failed ({error}); using in-memory fallback_clipboard"
            );
        }
    }

    pub(super) fn get_items(request: ClipboardItemsRequest) {
        match ohos_pasteboard::get_text() {
            Ok(text) => {
                let mut payloads = Vec::new();
                if !text.is_empty() {
                    payloads.push(ClipboardPayload::Text(text));
                }
                request.success(payloads);
            },
            Err(ohos_pasteboard::Error::NoText) => request.success(Vec::new()),
            Err(error) => {
                log::warn!(
                    "OHOS pasteboard get_items failed ({error}); using in-memory fallback_clipboard"
                );
                fallback_clipboard::get_items(request);
            },
        }
    }

    pub(super) fn set_items(items: Vec<ClipboardPayload>, request: ClipboardWriteRequest) {
        if let Some(text) = items.iter().find_map(|item| match item {
            ClipboardPayload::Text(s) => Some(s.clone()),
            ClipboardPayload::Html {
                alt_text: Some(alt),
                ..
            } => Some(alt.clone()),
            _ => None,
        }) {
            set_text(text);
        }
        fallback_clipboard::set_items(items);
        request.success();
    }
}

#[cfg(any(
    not(feature = "clipboard"),
    all(feature = "clipboard", target_os = "android")
))]
mod clipboard {
    use embedder_traits::ClipboardPayload;

    use super::{ClipboardItemsRequest, ClipboardWriteRequest, StringRequest};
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

    pub(super) fn get_items(request: ClipboardItemsRequest) {
        fallback_clipboard::get_items(request);
    }

    pub(super) fn set_items(items: Vec<ClipboardPayload>, request: ClipboardWriteRequest) {
        fallback_clipboard::set_items(items);
        request.success();
    }
}
