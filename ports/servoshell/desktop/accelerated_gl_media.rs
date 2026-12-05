/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::RefMut;

use surfman::{Context, Device};

#[cfg(not(any(
    target_os = "windows",
    target_os = "macos",
    all(target_os = "linux", not(target_env = "ohos"))
)))]
pub(crate) fn setup_gl_accelerated_media(_: RefMut<'_, Device>, _: RefMut<'_, Context>) {}

#[cfg(target_os = "macos")]
pub(crate) fn setup_gl_accelerated_media(device: RefMut<'_, Device>, context: RefMut<'_, Context>) {
    use servo::{MediaGlApi, MediaGlContext, MediaNativeDisplay, Servo};

    // The media pipeline uses this context on its own threads, so it must not
    // be the window's rendering context. Create a dedicated context in the
    // same sharegroup and intentionally keep it alive for the process lifetime;
    // Servo's media GL initialization API stores only the raw handle.
    let descriptor = device.context_descriptor(&context);
    let Ok(media_context) = device.create_context(&descriptor, Some(&context)) else {
        return;
    };
    let native = device.native_context(&media_context);
    let cgl_context = native.0 as usize;
    std::mem::forget(media_context);

    let attributes = device.context_descriptor_attributes(&descriptor);
    let version = attributes.version;
    let api = if version.major > 3 || (version.major == 3 && version.minor >= 2) {
        MediaGlApi::OpenGL3
    } else {
        MediaGlApi::OpenGL
    };
    Servo::initialize_gl_accelerated_media(
        MediaNativeDisplay::Unknown,
        api,
        MediaGlContext::Cgl(cgl_context),
    );
}

#[cfg(all(target_os = "linux", not(target_env = "ohos")))]
pub(crate) fn setup_gl_accelerated_media(device: RefMut<'_, Device>, context: RefMut<'_, Context>) {
    use servo::{MediaGlContext, MediaNativeDisplay, Servo};
    use surfman::multi::connection::Connection;
    use surfman::multi::context::Context;
    use surfman::multi::device::Device;

    let api = api(&device, &context);
    let media_context = match (&*device, &*context) {
        (Device::Default(Device::Default(device)), Context::Default(Context::Default(context))) => {
            MediaGlContext::Egl(device.native_context(context).egl_context as usize)
        },
        (
            Device::Default(Device::Alternate(device)),
            Context::Default(Context::Alternate(context)),
        ) => MediaGlContext::Egl(device.native_context(context).egl_context as usize),
        _ => MediaGlContext::Unknown,
    };

    let media_display = match device.connection() {
        Connection::Default(Connection::Default(connection)) => {
            MediaNativeDisplay::Egl(connection.native_connection().0 as usize)
        },
        Connection::Default(Connection::Alternate(connection)) => {
            MediaNativeDisplay::X11(connection.native_connection().x11_display as usize)
        },
        _ => MediaNativeDisplay::Unknown,
    };

    Servo::initialize_gl_accelerated_media(media_display, api, media_context);
}

#[cfg(target_os = "windows")]
pub(crate) fn setup_gl_accelerated_media(device: RefMut<'_, Device>, context: RefMut<'_, Context>) {
    use servo::{MediaGlContext, MediaNativeDisplay, Servo};

    let api = api(&device, &context);
    let context = MediaGlContext::Egl(device.native_context(&context).egl_context as usize);
    let display = MediaNativeDisplay::Egl(device.native_device().egl_display as usize);
    Servo::initialize_gl_accelerated_media(display, api, context);
}

#[cfg(any(
    all(target_os = "linux", not(target_env = "ohos")),
    target_os = "windows"
))]
fn api(device: &RefMut<Device>, context: &RefMut<Context>) -> servo::MediaGlApi {
    use servo::MediaGlApi;
    use surfman::GLApi;

    let descriptor = device.context_descriptor(context);
    let attributes = device.context_descriptor_attributes(&descriptor);
    let major = attributes.version.major;
    let minor = attributes.version.minor;
    match device.connection().gl_api() {
        GLApi::GL if (major, minor) >= (3, 2) => MediaGlApi::OpenGL3,
        GLApi::GL => MediaGlApi::OpenGL,
        GLApi::GLES if major > 1 => MediaGlApi::Gles2,
        GLApi::GLES => MediaGlApi::Gles1,
    }
}
