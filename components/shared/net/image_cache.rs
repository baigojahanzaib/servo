/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::Arc;

use log::debug;
use malloc_size_of::{MallocSizeOf, MallocSizeOfOps};
use malloc_size_of_derive::MallocSizeOf;
use paint_api::CrossProcessPaintApi;
use pixels::{CorsStatus, ImageMetadata, RasterImage};
use profile_traits::mem::Report;
use resvg::usvg::{Font, fontdb};
use serde::{Deserialize, Serialize};
use servo_base::cross_process_instant::CrossProcessInstant;
use servo_base::id::{PipelineId, WebViewId};
use servo_url::{ImmutableOrigin, ServoUrl};
use uuid::Uuid;
use webrender_api::ImageKey;
use webrender_api::units::DeviceIntSize;

use crate::FetchResponseMsg;
use crate::request::CorsSettings;

// ======================================================================
// Aux structs and enums.
// ======================================================================

/// An interface for resolving font families and styles for SVG images.
pub trait FontResolver: Sync + Send + MallocSizeOf {
    /// Attempt to resolve a font reference using the provided database of fonts.
    /// Adding new fonts to the database is allowed. Return an index into the database
    /// if the font resolves to an entry, otherwise return None.
    fn resolve(&self, font: &Font, database: &mut Arc<fontdb::Database>) -> Option<fontdb::ID>;
    /// Backup resolve. Find a font that can represent `char` and is not in `excluded`.
    fn resolve_fallback(
        &self,
        char: char,
        excluded: &[fontdb::ID],
        database: &mut Arc<fontdb::Database>,
    ) -> Option<fontdb::ID>;
}

pub type VectorImageId = PendingImageId;

// Represents either a raster image for which the pixel data is available
// or a vector image for which only the natural dimensions are available
// and thus requires a further rasterization step to render.
#[derive(Clone, Debug, MallocSizeOf)]
pub enum Image {
    Raster(#[conditional_malloc_size_of] Arc<RasterImage>),
    Vector(VectorImage),
}

#[derive(Clone, Debug, Deserialize, MallocSizeOf, Serialize)]
pub struct VectorImage {
    pub id: VectorImageId,
    pub svg_id: Option<Uuid>,
    pub metadata: ImageMetadata,
    pub cors_status: CorsStatus,
    pub load_time: Option<CrossProcessInstant>,
}

impl Image {
    pub fn metadata(&self) -> ImageMetadata {
        match self {
            Image::Vector(image, ..) => image.metadata,
            Image::Raster(image) => image.metadata,
        }
    }

    pub fn cors_status(&self) -> CorsStatus {
        match self {
            Image::Vector(image) => image.cors_status,
            Image::Raster(image) => image.cors_status,
        }
    }

    pub fn as_raster_image(&self) -> Option<Arc<RasterImage>> {
        match self {
            Image::Raster(image) => Some(image.clone()),
            Image::Vector(..) => None,
        }
    }

    pub fn load_time(&self) -> Option<CrossProcessInstant> {
        match self {
            Image::Raster(image) => image.load_time,
            Image::Vector(image) => image.load_time,
        }
    }
}

/// Indicating either entire image or just metadata availability
#[derive(Clone, Debug, MallocSizeOf)]
pub enum ImageOrMetadataAvailable {
    ImageAvailable { image: Image, url: ServoUrl },
    MetadataAvailable(ImageMetadata, PendingImageId),
}

/// The result of requesting vector image rasterization.
#[derive(Clone, Debug, MallocSizeOf)]
pub enum RasterizationResult {
    /// The raster image is already available in the cache.
    Image(RasterImage),
    /// The image is being rasterized asynchronously.
    PendingRasterization,
    /// Rasterization was not started because the requested parameters were invalid.
    InvalidSvgParameters,
}

pub type ImageCacheResponseCallback = Box<dyn Fn(ImageCacheResponseMessage) + Send + 'static>;

/// This is optionally passed to the image cache when requesting
/// and image, and returned to the specified event loop when the
/// image load completes. It is typically used to trigger a reflow
/// and/or repaint.
#[derive(MallocSizeOf)]
pub struct ImageLoadListener {
    pipeline_id: PipelineId,
    pub id: PendingImageId,
    #[ignore_malloc_size_of = "Difficult to measure FnOnce"]
    callback: ImageCacheResponseCallback,
}

impl ImageLoadListener {
    pub fn new(
        callback: ImageCacheResponseCallback,
        pipeline_id: PipelineId,
        id: PendingImageId,
    ) -> ImageLoadListener {
        ImageLoadListener {
            pipeline_id,
            callback,
            id,
        }
    }

    pub fn pipeline_id(&self) -> PipelineId {
        self.pipeline_id
    }

    pub fn respond(&self, response: ImageResponse) {
        debug!("Notifying listener");
        (self.callback)(ImageCacheResponseMessage::NotifyPendingImageLoadStatus(
            PendingImageResponse {
                pipeline_id: self.pipeline_id,
                response,
                id: self.id,
            },
        ));
    }
}

/// The returned image.
#[derive(Clone, Debug, MallocSizeOf)]
pub enum ImageResponse {
    /// The requested image was loaded.
    Loaded(Image, ServoUrl),
    /// The request image metadata was loaded.
    MetadataLoaded(ImageMetadata),
    /// The requested image failed to load or decode.
    FailedToLoadOrDecode,
}

/// The unique id for an image that has previously been requested.
#[derive(Clone, Copy, Debug, Deserialize, Eq, Hash, MallocSizeOf, PartialEq, Serialize)]
pub struct PendingImageId(pub u64);

#[derive(Clone, Debug)]
pub struct PendingImageResponse {
    pub pipeline_id: PipelineId,
    pub response: ImageResponse,
    pub id: PendingImageId,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct RasterizationCompleteResponse {
    pub pipeline_id: PipelineId,
    pub image_id: PendingImageId,
    pub requested_size: DeviceIntSize,
}

#[derive(Clone, Debug)]
pub enum ImageCacheResponseMessage {
    NotifyPendingImageLoadStatus(PendingImageResponse),
    VectorImageRasterizationComplete(RasterizationCompleteResponse),
}

// ======================================================================
// ImageCache public API.
// ======================================================================

pub enum ImageCacheResult {
    Available(ImageOrMetadataAvailable),
    FailedToLoadOrDecode,
    Pending(PendingImageId),
    ReadyForRequest(PendingImageId),
}

/// A shared [`ImageCacheFactory`] is a per-process data structure used to create an [`ImageCache`]
/// inside that process in any `ScriptThread`. This allows sharing the same font database (for
/// SVGs) and also decoding thread pool among all [`ImageCache`]s in the same process.
pub trait ImageCacheFactory: Sync + Send {
    fn create(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        paint_api: &CrossProcessPaintApi,
        font_resolver: Arc<dyn FontResolver>,
    ) -> Arc<dyn ImageCache>;
}

/// An [`ImageCache`] manages fetching and decoding images for a single `Pipeline` for its
/// `Document` and all of its associated `Worker`s.
pub trait ImageCache: Sync + Send {
    /// The usvg parsing options used when rasterizing SVG images, including
    /// the font resolution machinery. Hit testing inline SVG subtrees reuses
    /// them so that text geometry matches rasterization.
    fn usvg_options(&self) -> std::sync::Arc<resvg::usvg::Options<'static>> {
        std::sync::Arc::new(resvg::usvg::Options::default())
    }

    fn memory_reports(&self, prefix: &str, ops: &mut MallocSizeOfOps) -> Vec<Report>;

    #[cfg(feature = "test-util")]
    /// Returns the number of rasterization tasks
    fn number_of_rasterize_tasks(&self) -> usize;

    /// Returns the count of decoded SVGs awaiting a WebRender key.
    #[cfg(feature = "test-util")]
    fn number_of_pending_svg_key_assignments(&self) -> usize {
        0
    }

    /// Returns the number of cached GPU eviction markers.
    #[cfg(feature = "test-util")]
    fn number_of_evicted_upload_keys(&self) -> usize {
        0
    }

    /// Get an [`ImageKey`] to be used for external WebRender image management for
    /// things like canvas rendering. Returns `None` when an [`ImageKey`] cannot
    /// be generated properly.
    fn get_image_key(&self) -> Option<ImageKey>;

    /// Upload an 8-bit-per-channel RGBA image for use as a WebRender clip mask,
    /// returning its key. Returns None when keys cannot be generated. Used by
    /// layout to implement `clip-path: polygon()` (webrender consumes image
    /// masks but does not rasterize polygons itself).
    fn upload_clip_mask_image(&self, width: i32, height: i32, rgba: Vec<u8>) -> Option<ImageKey> {
        let _ = (width, height, rgba);
        None
    }

    /// Definitively check whether there is a cached, fully loaded image available.
    fn get_image(
        &self,
        url: ServoUrl,
        origin: ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> Option<Image>;

    /// Returns if the Image is already in the cache or not. If the Image is not yet completely decoded, we return [`ImageCacheResult::Pending`] or [`ImageCacheResult::Available`].
    fn get_cached_image_status(
        &self,
        url: ServoUrl,
        origin: &ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> ImageCacheResult;

    /// Returns `RasterizationResult::Image` if the given `image_id` has already been rasterized at the given `size`.
    /// Returns `RasterizationResult::PendingRasterization` if a new job was triggered to perform the rasterization.
    /// If a notification is needed after rasterization is completed, the `add_rasterization_complete_listener`
    /// API below can be used to add a listener.
    /// Returns `RasterizationResult::InvalidSvgParameters` if the parameters were invalid & no job was started.
    fn rasterize_vector_image(
        &self,
        image_id: VectorImageId,
        size: DeviceIntSize,
        svg_id: Option<Uuid>,
    ) -> RasterizationResult;

    /// Like `rasterize_vector_image`, but completion is gated on pixel bytes being
    /// ready rather than on a WebRender image key being assigned. Canvas consumers
    /// only need the bytes; the key-assignment round-trip can take seconds because
    /// it rides the paint pipeline's frame cadence.
    fn rasterize_vector_image_bytes(
        &self,
        image_id: VectorImageId,
        size: DeviceIntSize,
        svg_id: Option<Uuid>,
    ) -> RasterizationResult;

    /// Adds a new listener to be notified once the given `image_id` has been rasterized at
    /// the given `size`. The listener will receive a `VectorImageRasterizationComplete`
    /// message on the given `sender`, even if the listener is called after rasterization
    /// at has already completed.
    fn add_rasterization_complete_listener(
        &self,
        pipeline_id: PipelineId,
        image_id: VectorImageId,
        size: DeviceIntSize,
        callback: ImageCacheResponseCallback,
    );

    /// Removes the rasterized image from the image_cache, identified by the id of the SVG
    fn evict_rasterized_image(&self, svg_id: &Uuid);

    /// Returns the most recently completed rasterization for an inline SVG element,
    /// so layout can keep painting it while a replacement is in flight.
    fn last_rasterized_svg_image(&self, _svg_id: &Uuid) -> Option<RasterImage> {
        None
    }

    /// Re-upload images whose WebRender keys were deleted by memory eviction and
    /// which have scrolled back near the viewport (FEATHER_IMGMEM stage 2b).
    /// No-op for caches without eviction support.
    fn reupload_evicted_images(&self, _keys: Vec<ImageKey>) {}

    /// Run resident-byte budget enforcement outside the decode path
    /// (FEATHER_IMGMEM). Eviction protection depends on scroll-driven
    /// geometry, so enforcement must also run when geometry changes —
    /// restricting it to decode completion means it almost never fires.
    /// No-op for caches without eviction support.
    fn enforce_memory_budgets(&self) {}

    /// Release the WebRender upload for an animated image that no longer has
    /// any rendered animation consumer. The cached image itself remains
    /// available and can be re-uploaded through the normal eviction re-upload
    /// path if it becomes visible again. No-op for caches without eviction
    /// support.
    fn release_unreferenced_animated_image(&self, _key: ImageKey) {}

    /// Removes the completed image from the image_cache, identified by url, origin, and cors
    fn evict_completed_image(
        &self,
        url: &ServoUrl,
        origin: &ImmutableOrigin,
        cors_setting: &Option<CorsSettings>,
    );

    /// Synchronously get the broken image icon for this [`ImageCache`]. This will
    /// allocate space for this icon and upload it to WebRender.
    fn get_broken_image_icon(&self) -> Option<Arc<RasterImage>>;

    /// Add a new listener for the given pending image id. If the image is already present,
    /// the responder will still receive the expected response.
    fn add_listener(&self, listener: ImageLoadListener);

    /// Inform the image cache about a response for a pending request.
    fn notify_pending_response(&self, id: PendingImageId, action: FetchResponseMsg);

    /// Fills the image cache with a batch of keys.
    fn dispatch_fill_key_cache_with_batch_of_keys(&self, image_keys: Vec<ImageKey>);

    /// Clear the image cache.
    fn clear(&self);

    /// Drop every fully-loaded image held by this cache, freeing its decoded
    /// pixel data, without touching in-flight loads or their listeners. Used
    /// when the owning document becomes hidden; affected images are re-fetched
    /// and decoded when it becomes visible again.
    fn discard_completed_loads(&self);
}
