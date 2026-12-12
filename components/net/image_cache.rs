/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, OnceCell};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::cmp::min;
use std::collections::hash_map::Entry::{Occupied, Vacant};
use std::collections::{HashMap, VecDeque};
use std::panic::AssertUnwindSafe;
use std::sync::Arc;
use std::{mem, thread_local};

use embedder_traits::resources::ResourceBytes;
use imsz::imsz_from_reader;
use log::{debug, error, warn};
use malloc_size_of::{MallocConditionalSizeOf, MallocSizeOf as MallocSizeOfTrait, MallocSizeOfOps};
use malloc_size_of_derive::MallocSizeOf;
use mime::Mime;
use net_traits::image_cache::{
    FontResolver, Image, ImageCache, ImageCacheFactory, ImageCacheResponseCallback,
    ImageCacheResponseMessage, ImageCacheResult, ImageLoadListener, ImageOrMetadataAvailable,
    ImageResponse, PendingImageId, RasterizationCompleteResponse, RasterizationResult, VectorImage,
};
use net_traits::request::CorsSettings;
use net_traits::{FetchResponseMsg, Metadata, NetworkError};
use paint_api::{CrossProcessPaintApi, ImageUpdate, SerializableImageData};
use parking_lot::Mutex;
use pixels::{CorsStatus, ImageFrame, ImageMetadata, PixelFormat, RasterImage, load_from_memory};
use profile_traits::mem::{Report, ReportKind};
use profile_traits::path;
use resvg::tiny_skia;
use resvg::usvg::{self, fontdb};
use rustc_hash::FxHashMap;
use servo_base::cross_process_instant::CrossProcessInstant;
use servo_base::id::{PipelineId, WebViewId};
use servo_base::threadpool::ThreadPool;
use servo_url::{ImmutableOrigin, ServoUrl};
use uuid::Uuid;
use webrender_api::ImageKey as WebRenderImageKey;
use webrender_api::units::DeviceIntSize;

use crate::image_cache_accounting::release_completed_load_accounting;
use crate::image_cache::KeyCacheState::PipelineClosed;
use crate::svg_rasterization_jobs::SvgRasterizationTaskStore;

const MAX_SVG_DEPTH: u32 = 500;

thread_local! {
    pub static SUPPRESS_ABORT_IN_PANIC_HOOK: Cell<bool> = const { Cell::new(false) };
}

/// Returns `true` if embedder's custom panic hook handler should *not* treat the panic
/// as a fatal error that requires termination of the engine.
///
/// This is needed to catch and silence panics in `resvg` crate. `servoshell
/// registers a custom panic hook that aborts the process in `hard_fail` mode
/// even when using `catch_unwind`.
pub fn should_panic_hook_suppress_termination() -> bool {
    SUPPRESS_ABORT_IN_PANIC_HOOK.get()
}

// We bake in rippy.png as a fallback, in case the embedder does not provide a broken
// image icon resource. This version is 229 bytes, so don't exchange it against
// something of higher resolution.
const FALLBACK_RIPPY: &[u8] = include_bytes!("resources/rippy.png");

/// The current SVG stack relies on `resvg` to provide the natural dimensions of
/// the SVG, which it automatically infers from the width/height/viewBox properties
/// of the SVG. Since these can be arbitrarily large, this can cause us to allocate
/// a pixmap with very large dimensions leading to the process being killed due to
/// memory exhaustion. For example, the `/css/css-transforms/perspective-svg-001.html`
/// test uses very large values for viewBox. Hence, we just clamp the maximum
/// width/height of the pixmap allocated for rasterization.
const MAX_SVG_PIXMAP_DIMENSION: u32 = 5000;

/// Upper bound on the decoded pixel data a single [`ImageCache`] retains in
/// `completed_loads`. When a completed load pushes the cache past the bound,
/// the least-recently-used entries are evicted; an evicted image is fetched
/// and decoded again if the page asks for it later.
const MAX_COMPLETED_LOAD_BYTES: usize = 128 * 1024 * 1024;

/// Failed image loads hold URL/origin metadata but no decoded pixels. Bound
/// their separate negative-cache working set even when the byte budget is idle.
const MAX_FAILED_IMAGE_LOADS: usize = 2048;

/// Process-wide decoded byte total across ALL pipeline image caches.
/// Per-pipeline caps let every iframe retain a private 128 MiB with zero
/// cross-document pressure (measured: infinite iframe-image scroll +111MB
/// over only ~15 frames); the global budget is the real bound.
static GLOBAL_COMPLETED_LOADS_BYTES: AtomicUsize = AtomicUsize::new(0);

/// Global decoded-image budget across all pipelines. 384 MiB initial value:
/// generous enough for a heavy main document (~128 MiB) plus dozens of live
/// iframe caches, small enough to bound infinite-scroll accumulation.
const GLOBAL_COMPLETED_LOADS_BUDGET: usize = 384 * 1024 * 1024;

//
// TODO(gw): Remaining work on image cache:
//     * Make use of the prefetch support in various parts of the code.
//     * Profile time in GetImageIfAvailable - might be worth caching these
//       results per paint / layout.
//
// MAYBE(Yoric):
//     * For faster lookups, it might be useful to store the LoadKey in the
//       DOM once we have performed a first load.

// ======================================================================
// Helper functions.
// ======================================================================

fn parse_svg_document_in_memory(
    bytes: &[u8],
    usvg_options: Arc<usvg::Options>,
) -> Result<usvg::Tree, &'static str> {
    usvg::Tree::from_data(bytes, &usvg_options)
        .inspect_err(|error| {
            warn!("Error when parsing SVG data: {error}");
        })
        .map_err(|_| "Not a valid SVG document")
}

fn decode_bytes_sync(
    key: LoadKey,
    bytes: &[u8],
    cors: CorsStatus,
    content_type: Option<Mime>,
    usvg_options: Arc<usvg::Options>,
) -> DecoderMsg {
    let is_svg_document = content_type.is_some_and(|content_type| {
        (
            content_type.type_(),
            content_type.subtype(),
            content_type.suffix(),
        ) == (mime::IMAGE, mime::SVG, Some(mime::XML))
    });

    let image = if is_svg_document {
        parse_svg_document_in_memory(bytes, usvg_options)
            .ok()
            .map(|svg_tree| {
                DecodedImage::Vector(VectorImageData {
                    svg_tree: Arc::new(svg_tree),
                    cors_status: cors,
                })
            })
    } else {
        load_from_memory(bytes, cors).map(DecodedImage::Raster)
    };

    DecoderMsg { key, image }
}

pub(crate) static IMGCOUNT_UPLOADS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(crate) static IMGCOUNT_HIT: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(crate) static IMGCOUNT_MISS: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);
pub(crate) static IMGCOUNT_COMPLETED: std::sync::atomic::AtomicUsize =
    std::sync::atomic::AtomicUsize::new(0);

fn set_webrender_image_key(
    paint_api: &CrossProcessPaintApi,
    image: &mut RasterImage,
    image_key: WebRenderImageKey,
) {
    if image.id.is_some() {
        return;
    }

    let (descriptor, ipc_shared_memory, should_be_cached) =
        image.webrender_image_descriptor_and_data_for_frame(0);
    let data = SerializableImageData::Raw(ipc_shared_memory);
    let n = IMGCOUNT_UPLOADS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
    if std::env::var("FEATHER_IMGPROF").is_ok() {
        eprintln!(
            "IMGPROF upload#{} key={:?} desc={}x{} nframes={}",
            n, image_key, descriptor.size.width, descriptor.size.height,
            image.frames.len()
        );
    }

    paint_api.add_image(image_key, descriptor, data, should_be_cached);
    image.id = Some(image_key);

    // Animated images upload only a bounded frame window. The full decoded
    // buffer is now redundant net-side state, so drop it immediately rather
    // than letting a visible animation pin its entire frame sequence forever.
    if image.frames.len() > 1 {
        let freed = image.evict_decoded();
        if freed > 0 {
            servo_allocator::purge_arenas();
            if *IMGMEM_DEBUG {
                eprintln!("IMGMEM evicted {freed} decoded animation bytes after windowed upload");
            }
        }
    }
}

// ======================================================================
// Aux structs and enums.
// ======================================================================

/// <https://html.spec.whatwg.org/multipage/#list-of-available-images>
type ImageKey = (ServoUrl, ImmutableOrigin, Option<CorsSettings>);

// Represents all the currently pending loads/decodings. For
// performance reasons, loads are indexed by a dedicated load key.
#[derive(Default, MallocSizeOf)]
struct AllPendingLoads {
    // The loads, indexed by a load key. Used during most operations,
    // for performance reasons.
    loads: FxHashMap<LoadKey, PendingLoad>,

    // Get a load key from its url and requesting origin. Used ony when starting and
    // finishing a load or when adding a new listener.
    url_to_load_key: HashMap<ImageKey, LoadKey>,

    // A counter used to generate instances of LoadKey
    keygen: LoadKeyGenerator,
}

impl AllPendingLoads {
    fn new() -> AllPendingLoads {
        AllPendingLoads {
            loads: FxHashMap::default(),
            url_to_load_key: HashMap::default(),
            keygen: LoadKeyGenerator::new(),
        }
    }

    // get a PendingLoad from its LoadKey.
    fn get_by_key_mut(&mut self, key: &LoadKey) -> Option<&mut PendingLoad> {
        self.loads.get_mut(key)
    }

    fn remove(&mut self, key: &LoadKey) -> Option<PendingLoad> {
        self.loads.remove(key).inspect(|pending_load| {
            self.url_to_load_key
                .remove(&(
                    pending_load.url.clone(),
                    pending_load.load_origin.clone(),
                    pending_load.cors_setting,
                ))
                .unwrap();
        })
    }

    fn get_cached(
        &mut self,
        url: ServoUrl,
        origin: &ImmutableOrigin,
        cors_status: Option<CorsSettings>,
    ) -> CacheResult<'_> {
        match self
            .url_to_load_key
            .entry((url.clone(), origin.clone(), cors_status))
        {
            Occupied(url_entry) => {
                let load_key = url_entry.get();
                CacheResult::Hit(*load_key, self.loads.get_mut(load_key).unwrap())
            },
            Vacant(url_entry) => {
                let load_key = self.keygen.next();
                url_entry.insert(load_key);

                let pending_load = PendingLoad::new(url, origin.clone(), cors_status);
                match self.loads.entry(load_key) {
                    Occupied(_) => unreachable!(),
                    Vacant(load_entry) => {
                        let mut_load = load_entry.insert(pending_load);
                        CacheResult::Miss(Some((load_key, mut_load)))
                    },
                }
            },
        }
    }
}

/// Result of accessing a cache.
enum CacheResult<'a> {
    /// The value was in the cache.
    Hit(LoadKey, &'a mut PendingLoad),
    /// The value was not in the cache and needed to be regenerated.
    Miss(Option<(LoadKey, &'a mut PendingLoad)>),
}

/// Represents an image that has completed loading.
/// Images that fail to load (due to network or decode
/// failure) are still stored here, so that they aren't
/// fetched again.
#[derive(MallocSizeOf)]
struct CompletedLoad {
    image_response: ImageResponse,
    id: PendingImageId,
    /// The decoded byte size this entry contributes to the cache budget.
    image_bytes: usize,
}

impl CompletedLoad {
    fn new(image_response: ImageResponse, id: PendingImageId) -> CompletedLoad {
        let image_bytes = match &image_response {
            ImageResponse::Loaded(Image::Raster(image), _) => image.resident_decoded_len(),
            _ => 0,
        };
        CompletedLoad {
            image_response,
            id,
            image_bytes,
        }
    }
}

#[derive(Clone, MallocSizeOf)]
struct VectorImageData {
    #[conditional_malloc_size_of]
    svg_tree: Arc<usvg::Tree>,
    cors_status: CorsStatus,
}

impl std::fmt::Debug for VectorImageData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VectorImageData").finish()
    }
}

enum DecodedImage {
    Raster(RasterImage),
    Vector(VectorImageData),
}

/// Message that the decoder worker threads send to the image cache.
struct DecoderMsg {
    key: LoadKey,
    image: Option<DecodedImage>,
}

#[derive(MallocSizeOf)]
enum ImageBytes {
    InProgress(Vec<u8>),
    Complete(#[conditional_malloc_size_of] Arc<Vec<u8>>),
}

impl ImageBytes {
    fn extend_from_slice(&mut self, data: &[u8]) {
        match *self {
            ImageBytes::InProgress(ref mut bytes) => bytes.extend_from_slice(data),
            ImageBytes::Complete(_) => panic!("attempted modification of complete image bytes"),
        }
    }

    fn mark_complete(&mut self) -> Arc<Vec<u8>> {
        let mut bytes = {
            let own_bytes = match *self {
                ImageBytes::InProgress(ref mut bytes) => bytes,
                ImageBytes::Complete(_) => panic!("attempted modification of complete image bytes"),
            };
            mem::take(own_bytes)
        };
        bytes.shrink_to_fit();
        let bytes = Arc::new(bytes);
        *self = ImageBytes::Complete(bytes.clone());
        bytes
    }

    fn as_slice(&self) -> &[u8] {
        match *self {
            ImageBytes::InProgress(ref bytes) => bytes,
            ImageBytes::Complete(ref bytes) => bytes,
        }
    }

    fn set_capacity(&mut self, size: usize) {
        match self {
            ImageBytes::InProgress(items) => items.reserve(size.saturating_sub(items.len())),
            ImageBytes::Complete(_) => error!("Want to set capacity on already completed image."),
        }
    }
}

// A key used to communicate during loading.
type LoadKey = PendingImageId;

#[derive(Default, MallocSizeOf)]
struct LoadKeyGenerator {
    counter: u64,
}

impl LoadKeyGenerator {
    fn new() -> LoadKeyGenerator {
        LoadKeyGenerator { counter: 0 }
    }
    fn next(&mut self) -> PendingImageId {
        self.counter += 1;
        PendingImageId(self.counter)
    }
}

#[derive(Debug)]
enum LoadResult {
    LoadedRasterImage(RasterImage),
    LoadedVectorImage(VectorImageData),
    FailedToLoadOrDecode,
}

/// Represents an image that is either being loaded
/// by the resource thread, or decoded by a worker thread.
#[derive(MallocSizeOf)]
struct PendingLoad {
    /// The bytes loaded so far. Reset to an empty vector once loading
    /// is complete and the buffer has been transmitted to the decoder.
    bytes: ImageBytes,

    /// Image metadata, if available.
    metadata: Option<ImageMetadata>,

    /// Once loading is complete, the result of the operation.
    result: Option<Result<(), NetworkError>>,

    /// The time when the response finished loading.
    response_end: Option<CrossProcessInstant>,

    /// The listeners that are waiting for this response to complete.
    listeners: Vec<ImageLoadListener>,

    /// The url being loaded. Do not forget that this may be several Mb
    /// if we are loading a data: url.
    url: ServoUrl,

    /// The origin that requested this load.
    load_origin: ImmutableOrigin,

    /// The CORS attribute setting for the requesting
    cors_setting: Option<CorsSettings>,

    /// The CORS status of this image response.
    cors_status: CorsStatus,

    /// The URL of the final response that contains a body.
    final_url: Option<ServoUrl>,

    /// The MIME type from the `Content-type` header of the HTTP response, if any.
    content_type: Option<Mime>,
}

impl PendingLoad {
    fn new(
        url: ServoUrl,
        load_origin: ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> PendingLoad {
        PendingLoad {
            bytes: ImageBytes::InProgress(vec![]),
            metadata: None,
            result: None,
            response_end: None,
            listeners: vec![],
            url,
            load_origin,
            final_url: None,
            cors_setting,
            cors_status: CorsStatus::Unsafe,
            content_type: None,
        }
    }

    fn add_listener(&mut self, listener: ImageLoadListener) {
        self.listeners.push(listener);
    }
}

#[derive(Default, MallocSizeOf)]
struct RasterizationTask {
    #[ignore_malloc_size_of = "Fn is difficult to measure"]
    listeners: Vec<(PipelineId, ImageCacheResponseCallback)>,
    result: Option<RasterImage>,
    /// Pixel bytes as soon as resvg finishes, before the WebRender key-assignment
    /// round-trip completes. Canvas consumers read this; layout uses `result`.
    bytes_result: Option<RasterImage>,
}

/// Used for storing images that do not have a `WebRenderImageKey` yet.
#[derive(Debug, MallocSizeOf)]
enum PendingKey {
    RasterImage((LoadKey, RasterImage)),
    Svg((LoadKey, RasterImage, DeviceIntSize, u64)),
}

/// The state of the `WebRenderImageKey`` cache
#[derive(Debug, Default, MallocSizeOf)]
enum KeyCacheState {
    /// We already requested a batch of keys.
    PendingBatch,
    /// We have some keys in the cache.
    Ready(Vec<WebRenderImageKey>),
    /// Currently filling images from the KeyCache. No new keys will be requested.
    Processing,
    /// We will not process any images anymore because the pipeline is shut down.
    #[default]
    PipelineClosed,
}

impl KeyCacheState {
    fn size(&self) -> usize {
        match self {
            KeyCacheState::PendingBatch |
            KeyCacheState::Processing |
            KeyCacheState::PipelineClosed => 0,
            KeyCacheState::Ready(items) => items.len(),
        }
    }
}

/// As getting new keys takes a round trip over the constellation, we keep a small cache of them.
/// Additionally, this cache will store image resources that do not have a key yet because those
/// are needed to complete the load.
#[derive(Default, MallocSizeOf)]
struct KeyCache {
    /// A cache of `WebRenderImageKey`.
    cache: KeyCacheState,
    /// These images are loaded but have no key assigned to yet.
    images_pending_keys: VecDeque<PendingKey>,
}

impl KeyCache {
    fn new() -> Self {
        KeyCache {
            cache: KeyCacheState::Ready(Vec::new()),
            images_pending_keys: VecDeque::new(),
        }
    }
}

/// ## Image cache implementation.
#[derive(MallocSizeOf)]
struct ImageCacheStore {
    polygon_mask_key: Option<WebRenderImageKey>,
    /// Images that are loading over network, or decoding.
    pending_loads: AllPendingLoads,

    /// Images that have finished loading (successful or not)
    completed_loads: HashMap<ImageKey, CompletedLoad>,

    /// Total decoded byte size of `completed_loads`, checked against
    /// [`MAX_COMPLETED_LOAD_BYTES`].
    completed_loads_bytes: usize,

    /// Successful completed loads in least-recently-used order (front is oldest).
    completed_loads_lru: VecDeque<ImageKey>,

    /// Failed loads in completion order. A FIFO avoids refreshing the lifetime
    /// of a permanently broken resource on every layout query.
    failed_loads_fifo: VecDeque<ImageKey>,

    /// Vector (e.g. SVG) images that have been sucessfully loaded and parsed
    /// but are yet to be rasterized. Since the same SVG data can be used for
    /// rasterizing at different sizes, we use this hasmap to share the data.
    vector_images: FxHashMap<PendingImageId, VectorImageData>,

    /// Vector images for which rasterization at a particular size has started
    /// or completed. If completed, the `result` member of `RasterizationTask`
    /// contains the rasterized image.
    rasterized_vector_images: FxHashMap<(PendingImageId, DeviceIntSize), RasterizationTask>,

    /// Maps a pending image id to a set of sizes for which that image was requested
    svg_rasterization_task_store: SvgRasterizationTaskStore,

    /// Superseded svg rasterizations awaiting eviction: `(new_image_id, old_image_id)`
    /// pairs recorded when a re-serialized svg remaps to a new image id. Eviction is
    /// deferred until the replacement rasterization completes so the old image keeps
    /// rendering in the meantime — the icon never goes blank mid-replacement
    /// (the svg flicker mechanism). Drained in `complete_load_svg`.
    pending_svg_replacements: Vec<(PendingImageId, PendingImageId)>,

    /// Most recently completed rasterization for each inline SVG element (`svg_id`),
    /// returned as a fallback while a re-serialization or re-rasterization is in flight.
    last_rasterized_svg_images: FxHashMap<Uuid, (PendingImageId, RasterImage)>,

    /// Reverse map from rasterized vector `PendingImageId` to all inline SVG element
    /// `Uuid`s sharing that image id (identical inline SVGs deduplicate to one URL/id).
    image_id_to_svg_ids: FxHashMap<PendingImageId, Vec<Uuid>>,

    /// Superseded SVG image ids whose replacement rasterization has completed,
    /// held for one cycle so WebRender does not delete the old ImageKey while
    /// the currently displayed scene still references it.
    retired_svg_image_ids: Vec<PendingImageId>,

    /// The [`RasterImage`] used for the broken image icon, initialized lazily, only when necessary.
    #[conditional_malloc_size_of]
    broken_image_icon_image: OnceCell<Option<Arc<RasterImage>>>,

    /// Cross-process `Paint` API instance.
    paint_api: CrossProcessPaintApi,

    /// The [`WebView`] of the `Webview` associated with this [`ImageCache`].
    webview_id: WebViewId,

    /// The [`PipelineId`] of the `Pipeline` associated with this [`ImageCache`].
    pipeline_id: PipelineId,

    /// Main struct to handle the cache of `WebRenderImageKey` and
    /// images that do not have a key yet.
    key_cache: KeyCache,

    /// WebRender keys whose image data was deleted as part of the image-memory
    /// eviction unit (decoded bytes + WR key together, FEATHER_IMGMEM). The next
    /// cache read of such an image re-uploads it — reusing the same key, so the
    /// permanent `raster_image.id` association stays valid and no mutation of
    /// the shared image object is needed.
    evicted_upload_keys: std::collections::HashSet<WebRenderImageKey>,
}

static IMGMEM_DEBUG: std::sync::LazyLock<bool> =
    std::sync::LazyLock::new(|| std::env::var("FEATHER_IMGMEM_DEBUG").is_ok());

impl ImageCacheStore {
    #[cfg(feature = "test-util")]
    fn number_of_rasterize_tasks(&self) -> usize {
        self.svg_rasterization_task_store.len()
    }

    /// Finishes loading the image by setting the WebRenderImageKey and calling `compete_load` or `complete_load_svg`.
    fn set_key_and_finish_load(&mut self, pending_image: PendingKey, image_key: WebRenderImageKey) {
        match pending_image {
            PendingKey::RasterImage((pending_id, mut raster_image)) => {
                // We can have concurrent sync and async loads for the same image, so if it's
                // not pending anymore we early return since the async result will be ignored in that case.
                if self.pending_loads.get_by_key_mut(&pending_id).is_none() {
                    return;
                }
                set_webrender_image_key(&self.paint_api, &mut raster_image, image_key);
                self.complete_load(pending_id, LoadResult::LoadedRasterImage(raster_image));
            },
            PendingKey::Svg((pending_id, mut raster_image, requested_size, ticket)) => {
                if !self.svg_rasterization_task_store.is_current(pending_id, requested_size, ticket) ||
                    !self.rasterized_vector_images.contains_key(&(pending_id, requested_size))
                {
                    return;
                }
                set_webrender_image_key(&self.paint_api, &mut raster_image, image_key);
                self.svg_rasterization_task_store.cancel(pending_id, requested_size);
                self.complete_load_svg(raster_image, pending_id, requested_size);
            },
        }
    }

    /// If a key is available the image will be immediately loaded, otherwise it will load then the next batch of
    /// keys is received. Only call this if the image does not have a `LoadKey` yet.
    fn load_image_with_keycache(&mut self, pending_image: PendingKey) {
        if let PendingKey::Svg((id, _, size, ticket)) = &pending_image &&
            !self.svg_rasterization_task_store.is_current(*id, *size, *ticket)
        {
            return;
        }
        match self.key_cache.cache {
            KeyCacheState::PendingBatch | KeyCacheState::Processing => {
                self.key_cache.images_pending_keys.push_back(pending_image);
            },
            KeyCacheState::Ready(ref mut cache) => match cache.pop() {
                Some(image_key) => {
                    self.set_key_and_finish_load(pending_image, image_key);
                },
                None => {
                    self.key_cache.images_pending_keys.push_back(pending_image);
                    self.fetch_more_image_keys();
                },
            },
            KeyCacheState::PipelineClosed => {},
        }
    }

    fn fetch_more_image_keys(&mut self) {
        if std::env::var("FEATHER_IMGPROF").is_ok() {
            eprintln!("IMGPROF fetch_more_keys");
        }
        self.key_cache.cache = KeyCacheState::PendingBatch;
        self.paint_api
            .generate_image_key_async(self.webview_id, self.pipeline_id);
    }

    /// Insert received keys into the cache and complete the loading of images.
    fn insert_keys_and_load_images(&mut self, image_keys: Vec<WebRenderImageKey>) {
        if std::env::var("FEATHER_IMGPROF").is_ok() {
            eprintln!("IMGPROF insert_keys n={} pending={}", image_keys.len(), self.key_cache.images_pending_keys.len());
        }
        match &mut self.key_cache.cache {
            KeyCacheState::Processing => {
                // We can set this now to ready as we have the exclusive write access.
                self.key_cache.cache = KeyCacheState::Ready(image_keys);
                let len = min(
                    self.key_cache.cache.size(),
                    self.key_cache.images_pending_keys.len(),
                );
                let images = self
                    .key_cache
                    .images_pending_keys
                    .drain(0..len)
                    .collect::<Vec<PendingKey>>();
                for key in images {
                    self.load_image_with_keycache(key);
                }
                // It is important to fetch new image keys as we might have missed previous returns.
                if !self.key_cache.images_pending_keys.is_empty() {
                    self.paint_api
                        .generate_image_key_async(self.webview_id, self.pipeline_id);
                    self.key_cache.cache = KeyCacheState::PendingBatch
                }
            },
            KeyCacheState::PendingBatch | KeyCacheState::Ready(_) => {
                unreachable!("A batch was received while we didn't request one")
            },
            PipelineClosed => {},
        }
    }

    /// Complete the loading the of the rasterized svg image. This needs the `RasterImage` to
    /// already have a `WebRenderImageKey`.
    fn complete_load_svg(
        &mut self,
        rasterized_image: RasterImage,
        pending_image_id: PendingImageId,
        requested_size: DeviceIntSize,
    ) {
        let listeners = {
            self.rasterized_vector_images
                .get_mut(&(pending_image_id, requested_size))
                .map(|task| {
                    task.result = Some(rasterized_image.clone());
                    std::mem::take(&mut task.listeners)
                })
                .unwrap_or_default()
        };

        let mut superseded_ids = Vec::new();
        let completed_svg_ids = self
            .image_id_to_svg_ids
            .get(&pending_image_id)
            .cloned()
            .unwrap_or_default();
        for svg_id in &completed_svg_ids {
            if let Some((prev_live_id, _)) = self
                .last_rasterized_svg_images
                .insert(*svg_id, (pending_image_id, rasterized_image.clone())) &&
                prev_live_id != pending_image_id &&
                !superseded_ids.contains(&prev_live_id)
            {
                superseded_ids.push(prev_live_id);
            }
        }

        for (pipeline_id, callback) in listeners {
            callback(ImageCacheResponseMessage::VectorImageRasterizationComplete(
                RasterizationCompleteResponse {
                    pipeline_id,
                    image_id: pending_image_id,
                    requested_size,
                },
            ));
        }

        // Replace-when-ready eviction: the replacement rasterization for this
        // image id is now fully live (its WebRender key was set before this
        // completion, so the key-add strictly precedes the key-deletes below in
        // the paint update stream — no frame ever sees neither image). Evict
        // every superseded rasterization recorded against this id, unless
        // another inline SVG still displays it.
        let mut remaining = Vec::new();
        for (new_id, old_id) in std::mem::take(&mut self.pending_svg_replacements) {
            if new_id == pending_image_id {
                if !superseded_ids.contains(&old_id) {
                    superseded_ids.push(old_id);
                }
            } else {
                remaining.push((new_id, old_id));
            }
        }
        self.pending_svg_replacements = remaining;

        // First evict ids retired on an earlier completion (their display lists
        // have since been superseded by newer frames).
        self.evict_retired_svg_images(pending_image_id);

        // Defer deleting this cycle's superseded keys until the next completion
        // (or element unbind / cache clear) so the active WebRender display list
        // never references a deleted ImageKey before layout publishes the new one.
        for old_id in superseded_ids {
            if old_id != pending_image_id && !self.retired_svg_image_ids.contains(&old_id) {
                self.retired_svg_image_ids.push(old_id);
            }
        }
    }

    fn evict_retired_svg_images(&mut self, keep_id: PendingImageId) {
        let to_evict_now = std::mem::take(&mut self.retired_svg_image_ids);
        for old_id in to_evict_now {
            if old_id == keep_id {
                continue;
            }
            if self
                .last_rasterized_svg_images
                .values()
                .any(|(live_id, _)| *live_id == old_id)
            {
                continue;
            }
            self.image_id_to_svg_ids.remove(&old_id);
            self.vector_images.remove(&old_id);
            self.svg_rasterization_task_store.remove_all_for_id(old_id);
            let images_to_remove = self
                .rasterized_vector_images
                .keys()
                .filter(|(id, _size)| *id == old_id)
                .cloned()
                .collect::<Vec<_>>();
            for (id, size) in images_to_remove {
                self.remove_rasterized_vector_image(&id, &size);
            }
        }
    }

    /// The rest of complete load. This requires that images have a valid `WebRenderImageKey`.
    fn complete_load(&mut self, key: LoadKey, load_result: LoadResult) {
        if std::env::var("FEATHER_IMGPROF").is_ok() {
            eprintln!("IMGPROF complete_load key={:?}", key);
        }
        debug!("Completed decoding for {:?}", load_result);
        let pending_load = match self.pending_loads.remove(&key) {
            Some(load) => load,
            None => return,
        };
        let url = pending_load.final_url;
        let image_response = match load_result {
            LoadResult::LoadedRasterImage(mut raster_image) => {
                assert!(raster_image.id.is_some());
                raster_image.load_time = pending_load.response_end;
                ImageResponse::Loaded(Image::Raster(Arc::new(raster_image)), url.unwrap())
            },
            LoadResult::LoadedVectorImage(vector_image) => {
                self.vector_images.insert(key, vector_image.clone());
                let natural_dimensions = vector_image.svg_tree.size().to_int_size();
                let metadata = ImageMetadata {
                    width: natural_dimensions.width(),
                    height: natural_dimensions.height(),
                };

                let vector_image = VectorImage {
                    id: key,
                    svg_id: None,
                    metadata,
                    cors_status: vector_image.cors_status,
                    load_time: pending_load.response_end,
                };
                ImageResponse::Loaded(Image::Vector(vector_image), url.unwrap())
            },
            LoadResult::FailedToLoadOrDecode => ImageResponse::FailedToLoadOrDecode,
        };

        let completed_load = CompletedLoad::new(image_response.clone(), key);
        let completed_key = (
            pending_load.url,
            pending_load.load_origin,
            pending_load.cors_setting,
        );
        let image_bytes = completed_load.image_bytes;
        let failed = matches!(&completed_load.image_response, ImageResponse::FailedToLoadOrDecode);
        if let Some(previous) = self
            .completed_loads
            .insert(completed_key.clone(), completed_load)
        {
            self.completed_loads_bytes = self
                .completed_loads_bytes
                .saturating_sub(previous.image_bytes);
            GLOBAL_COMPLETED_LOADS_BYTES.fetch_sub(previous.image_bytes, Ordering::Relaxed);
            // Once replaced, the old raster is no longer reachable through
            // the cache's re-upload paths. Retire its eviction marker.
            if let ImageResponse::Loaded(Image::Raster(previous), _) = &previous.image_response &&
                let Some(previous_id) = previous.id &&
                !matches!(&image_response, ImageResponse::Loaded(Image::Raster(current), _)
                    if current.id == Some(previous_id))
            {
                self.evicted_upload_keys.remove(&previous_id);
            }
            if matches!(&previous.image_response, ImageResponse::FailedToLoadOrDecode) {
                self.remove_from_failed_fifo(&completed_key);
            } else {
                self.remove_from_lru(&completed_key);
            }
        }
        self.completed_loads_bytes += image_bytes;
        GLOBAL_COMPLETED_LOADS_BYTES.fetch_add(image_bytes, Ordering::Relaxed);
        if failed {
            self.failed_loads_fifo.push_back(completed_key);
            self.enforce_failed_load_budget();
        } else {
            self.completed_loads_lru.push_back(completed_key);
        }
        self.enforce_completed_load_budget();
        self.enforce_resident_byte_budget();

        // Dedupe fanout by pipeline: all listeners of one pipeline share the
        // window's image-cache channel, and the script-side dispatch already
        // broadcasts each message to every callback registered under the id.
        // Without this, n listeners produce n messages each re-broadcast to n
        // callbacks — quadratic dispatch cost on image-dense pages.
        let mut seen_pipelines = std::collections::HashSet::new();
        for listener in pending_load.listeners {
            if seen_pipelines.insert(listener.pipeline_id()) {
                listener.respond(image_response.clone());
            }
        }
    }

    /// Drop the least-recently-used completed loads until the decoded byte
    /// total is back within [`MAX_COMPLETED_LOAD_BYTES`]. Entries whose decoded
    /// `Arc` is still referenced outside the cache (e.g. by a DOM node) are
    /// skipped: evicting them frees no memory and only forces a re-fetch.
    fn enforce_completed_load_budget(&mut self) {
        let mut rotations = self.completed_loads_lru.len();
        while (self.completed_loads_bytes > MAX_COMPLETED_LOAD_BYTES ||
            GLOBAL_COMPLETED_LOADS_BYTES.load(Ordering::Relaxed) > GLOBAL_COMPLETED_LOADS_BUDGET) &&
            rotations > 0
        {
            rotations -= 1;
            let Some(key) = self.completed_loads_lru.pop_front() else {
                break;
            };
            let pinned = matches!(
                self.completed_loads.get(&key),
                Some(load) if matches!(
                    &load.image_response,
                    ImageResponse::Loaded(Image::Raster(image), _) if Arc::strong_count(image) > 1
                )
            );
            if pinned {
                self.completed_loads_lru.push_back(key);
                continue;
            }
            debug!("Evicting {key:?} to keep the image cache under budget");
            self.remove_loaded_image(&key.0, &key.1, &key.2);
        }
    }

    /// Image-memory eviction (FEATHER_IMGMEM=1): evict DECODED BYTES inside pinned
    /// raster images coldest-first until resident bytes fall under budget. Unlike
    /// structural cache eviction, byte eviction works through interior-mutable
    /// residency inside the shared Arc — visible to every pin holder — so images
    /// pinned by DOM/layout (unevictable structurally) still release their memory.
    /// Painting is unaffected for already-uploaded static images (WebRender copy).
    fn enforce_resident_byte_budget(&mut self) {
        static ENABLED: std::sync::LazyLock<bool> = std::sync::LazyLock::new(|| {
            std::env::var("FEATHER_IMGMEM")
                .map(|v| v != "0")
                .unwrap_or(true)
        });
        if !*ENABLED {
            return;
        }
        static RESIDENT_BYTE_BUDGET: std::sync::LazyLock<usize> = std::sync::LazyLock::new(|| {
            std::env::var("FEATHER_IMGMEM_BUDGET_MB")
                .ok()
                .and_then(|v| v.parse::<usize>().ok())
                // 128MB production default, matching Chrome's 64-128MB decoded
                // image budget. 100MB was verified zero-corruption on deep-scroll
                // reddit; geometric protection makes the budget a backstop —
                // far-offscreen eviction only happens under pressure past it.
                .unwrap_or(128)
                * 1024 * 1024
        });
        let mut resident_total =
            pixels::GLOBAL_RESIDENT_DECODED_BYTES.load(std::sync::atomic::Ordering::Relaxed);
        if *IMGMEM_DEBUG {
            eprintln!("IMGMEM probe: enforcement entered, global resident={}MB", resident_total / (1024*1024));
        }
        if resident_total <= *RESIDENT_BYTE_BUDGET {
            return;
        }
        let mut total_freed = 0usize;
        // Coldest-first: iterate the LRU from the front.
        let keys: Vec<ImageKey> = self.completed_loads_lru.iter().cloned().collect();
        for key in keys {
            if resident_total <= *RESIDENT_BYTE_BUDGET {
                break;
            }
            if let Some(load) = self.completed_loads.get(&key) {
                if let ImageResponse::Loaded(Image::Raster(image), _) = &load.image_response {
                    // Geometric eviction verdict (stage 2b): never evict images
                    // layout reports as near the viewport — evicting them is what
                    // caused the black-rectangle corruption on visible content.
                    if let Some(upload_key) = image.id {
                        let protected = pixels::IMAGE_GEOMETRY
                            .read()
                            .unwrap()
                            .get(&upload_key)
                            .map(|record| record.eviction_protected)
                            // No geometry record means the image has not been
                            // laid out yet (e.g. decode completing during initial
                            // load) — we cannot prove it is far offscreen, so
                            // treat it as protected.
                            .unwrap_or(true);
                        if protected && image.frames.len() == 1 {
                            continue;
                        }
                    }
                    // Already-evicted images can never free anything —
                    // skip them before the no-op eviction attempt so
                    // repeated enforcement passes do not churn on the
                    // permanently-evicted cohort.
                    if matches!(
                        &*image.decoded_residency.read().unwrap(),
                        pixels::DecodedBytes::Evicted
                    ) {
                        continue;
                    }
                    let freed = image.evict_decoded();
                    if freed > 0 {
                        // Eviction unit: the WR key must die with the bytes — in
                        // single-process mode WR holds a clone of the same Arc, so
                        // byte eviction alone frees nothing for any painted image.
                        if let Some(upload_key) = image.id &&
                            image.frames.len() == 1
                        {
                            self.paint_api.update_images(
                                self.webview_id.into(),
                                vec![ImageUpdate::DeleteImage(upload_key)].into(),
                            );
                            self.evicted_upload_keys.insert(upload_key);
                        }
                        if *IMGMEM_DEBUG {
                            eprintln!("IMGMEM evicted {freed} decoded bytes for key {:?}", image.id);
                        }
                        resident_total = resident_total.saturating_sub(freed);
                        total_freed += freed;
                    }
                }
            }
        }
        // Pressure valve (inc-49): when the unprotected cohort cannot satisfy
        // the budget — the infinite-feed failure mode, where protection-pinned
        // mass grows without bound — evict coldest-first images in the
        // hysteresis band (eviction_protected but NOT near_viewport). The tight
        // band is never touched: those images are visible or one viewport away.
        // Scroll-triggered re-upload (verified zero-corruption) restores them
        // if the user scrolls back before they enter the tight band.
        if resident_total > *RESIDENT_BYTE_BUDGET {
            let keys: Vec<ImageKey> = self.completed_loads_lru.iter().cloned().collect();
            for key in keys {
                if resident_total <= *RESIDENT_BYTE_BUDGET {
                    break;
                }
                if let Some(load) = self.completed_loads.get(&key) {
                    if let ImageResponse::Loaded(Image::Raster(image), _) = &load.image_response {
                        let Some(upload_key) = image.id else {
                            continue;
                        };
                        let in_hysteresis_band = pixels::IMAGE_GEOMETRY
                            .read()
                            .unwrap()
                            .get(&upload_key)
                            .map(|record| record.eviction_protected && !record.near_viewport)
                            .unwrap_or(false);
                        if !in_hysteresis_band {
                            continue;
                        }
                        if matches!(
                            &*image.decoded_residency.read().unwrap(),
                            pixels::DecodedBytes::Evicted
                        ) {
                            continue;
                        }
                        let freed = image.evict_decoded();
                        if freed > 0 {
                            if image.frames.len() == 1 {
                                self.paint_api.update_images(
                                    self.webview_id.into(),
                                    vec![ImageUpdate::DeleteImage(upload_key)].into(),
                                );
                                self.evicted_upload_keys.insert(upload_key);
                            }
                            if *IMGMEM_DEBUG {
                                eprintln!("IMGMEM pressure-valve evicted {freed} bytes for key {upload_key:?}");
                            }
                            resident_total = resident_total.saturating_sub(freed);
                            total_freed += freed;
                        }
                    }
                }
            }
        }
        // Byte eviction frees Rust heap allocations, but jemalloc retains the
        // dirty pages in its arenas — RSS does not drop on its own (measured:
        // 987MB pinned while the resident counter fell by half). Purge arenas
        // after any pass that actually freed bytes so eviction returns memory
        // to the OS instead of only rebalancing logical counters.
        if total_freed > 0 {
            servo_allocator::purge_arenas();
        }
    }

    /// Re-upload an image whose WR key was deleted by the memory eviction unit,
    /// re-materializing decoded bytes from the retained encoded source if needed.
    /// Reuses the same key so display-list references become valid again.
    fn reupload_if_evicted(&mut self, raster_image: &std::sync::Arc<pixels::RasterImage>) {
        let Some(upload_key) = raster_image.id else {
            return;
        };
        if !self.evicted_upload_keys.contains(&upload_key) {
            return;
        }
        let (descriptor, ipc_shared_memory, should_be_cached) =
            raster_image.webrender_image_descriptor_and_data_for_frame(0);
        self.paint_api.add_image(
            upload_key,
            descriptor,
            SerializableImageData::Raw(ipc_shared_memory),
            should_be_cached,
        );
        self.evicted_upload_keys.remove(&upload_key);
        if *IMGMEM_DEBUG {
            eprintln!("IMGMEM re-uploaded image key {upload_key:?}");
        }
    }

    fn remove_from_lru(&mut self, key: &ImageKey) {
        if let Some(position) = self.completed_loads_lru.iter().position(|k| k == key) {
            self.completed_loads_lru.remove(position);
        }
    }

    fn remove_from_failed_fifo(&mut self, key: &ImageKey) {
        if let Some(position) = self.failed_loads_fifo.iter().position(|candidate| candidate == key) {
            self.failed_loads_fifo.remove(position);
        }
    }

    fn enforce_failed_load_budget(&mut self) {
        while self.failed_loads_fifo.len() > MAX_FAILED_IMAGE_LOADS {
            let Some(key) = self.failed_loads_fifo.pop_front() else {
                break;
            };
            // A failed entry owns no decoded pixels or WebRender resources.
            // Do not evict a successful entry if this key has since changed.
            if self.completed_loads.get(&key).is_some_and(|load| {
                matches!(&load.image_response, ImageResponse::FailedToLoadOrDecode)
            }) {
                let removed = self.completed_loads.remove(&key).unwrap();
                debug_assert_eq!(removed.image_bytes, 0);
            }
        }
    }

    fn remove_loaded_image(
        &mut self,
        url: &ServoUrl,
        origin: &ImmutableOrigin,
        cors_setting: &Option<CorsSettings>,
    ) {
        let key = (url.clone(), origin.clone(), *cors_setting);
        if let Some(loaded_image) = self.completed_loads.remove(&key) {
            self.completed_loads_bytes = self
                .completed_loads_bytes
                .saturating_sub(loaded_image.image_bytes);
            GLOBAL_COMPLETED_LOADS_BYTES.fetch_sub(loaded_image.image_bytes, Ordering::Relaxed);
            if matches!(&loaded_image.image_response, ImageResponse::FailedToLoadOrDecode) {
                self.remove_from_failed_fifo(&key);
            } else {
                self.remove_from_lru(&key);
            }
            if let ImageResponse::Loaded(Image::Raster(image), _) = loaded_image.image_response &&
                let Some(id) = image.id
            {
                self.evicted_upload_keys.remove(&id);
                self.paint_api.update_images(
                    self.webview_id.into(),
                    vec![ImageUpdate::DeleteImage(id)].into(),
                );
            }
        }
    }

    fn remove_rasterized_vector_image(
        &mut self,
        image_id: &PendingImageId,
        device_size: &DeviceIntSize,
    ) {
        self.svg_rasterization_task_store.cancel(*image_id, *device_size);
        // A decoded result waiting for a key is no longer needed. Release its
        // pixels immediately rather than retaining an ambiguous tombstone.
        self.key_cache.images_pending_keys.retain(|pending| {
            !matches!(pending, PendingKey::Svg((id, _, size, _))
                if id == image_id && size == device_size)
        });
        if let Some(entry) = self.rasterized_vector_images.remove(&(*image_id, *device_size)) &&
            let Some(result) = entry.result &&
            let Some(key) = result.id
        {
            self.paint_api.update_images(
                self.webview_id.into(),
                vec![ImageUpdate::DeleteImage(key)].into(),
            );
        }
    }

    /// Retire all rasterization jobs/results for an SVG source that is no
    /// longer retained. Used after removing superseded source IDs.
    fn remove_vector_rasterizations(&mut self, image_id: PendingImageId) {
        self.svg_rasterization_task_store.remove_all_for_id(image_id);
        let keys: Vec<_> = self.rasterized_vector_images.keys()
            .filter(|(id, _)| *id == image_id)
            .copied().collect();
        for (id, size) in keys {
            self.remove_rasterized_vector_image(&id, &size);
        }
    }

    /// Return a completed image if it exists, or None if there is no complete load
    /// or the complete load is not fully decoded or is unavailable.
    fn get_completed_image_if_available(
        &mut self,
        url: ServoUrl,
        origin: ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> Option<Result<(Image, ServoUrl), ()>> {
        let key = (url, origin, cors_setting);
        let result = self.completed_loads.get(&key).map(|completed_load| {
            match &completed_load.image_response {
                ImageResponse::Loaded(image, url) => Ok((image.clone(), url.clone())),
                ImageResponse::FailedToLoadOrDecode | ImageResponse::MetadataLoaded(_) => Err(()),
            }
        });
        // Re-upload-on-read: if this image's WR key was deleted by the
        // image-memory eviction unit, re-materialize the decoded bytes
        // (re-decoding from the retained encoded source if necessary) and
        // re-add the same key. Display lists referencing the key become
        // correct again from the next rebuild.
        if let Some(Ok((Image::Raster(ref raster_image), _))) = result {
            self.reupload_if_evicted(raster_image);
        }
        if matches!(result, Some(Ok(_))) {
            self.remove_from_lru(&key);
            self.completed_loads_lru.push_back(key);
        }
        result
    }

    /// Handle a message from one of the decoder worker threads or from a sync
    /// decoding operation.
    fn handle_decoder(&mut self, msg: DecoderMsg) {
        if std::env::var("FEATHER_IMGPROF").is_ok() {
            eprintln!("IMGPROF handle_decoder key={:?} ok={}", msg.key, msg.image.is_some());
        }
        let image = match msg.image {
            None => LoadResult::FailedToLoadOrDecode,
            Some(DecodedImage::Raster(raster_image)) => {
                self.load_image_with_keycache(PendingKey::RasterImage((msg.key, raster_image)));
                return;
            },
            Some(DecodedImage::Vector(vector_image_data)) => {
                LoadResult::LoadedVectorImage(vector_image_data)
            },
        };
        self.complete_load(msg.key, image);
    }
}

pub struct ImageCacheFactoryImpl {
    /// The data to use for the broken image icon used when images cannot load.
    broken_image_icon_data: Arc<ResourceBytes>,
    /// Thread pool for image decoding
    thread_pool: Arc<ThreadPool>,
}

impl ImageCacheFactoryImpl {
    pub fn new(broken_image_icon_data: ResourceBytes) -> Self {
        debug!("Creating new ImageCacheFactoryImpl");

        Self {
            broken_image_icon_data: Arc::new(broken_image_icon_data),
            thread_pool: ThreadPool::global(),
        }
    }
}

impl ImageCacheFactory for ImageCacheFactoryImpl {
    fn create(
        &self,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        paint_api: &CrossProcessPaintApi,
        font_resolver: Arc<dyn FontResolver>,
    ) -> Arc<dyn ImageCache> {
        let image_string_href_resolver = Box::new(move |_: &str, _: &usvg::Options| {
            // Do not try to load `href` in <image> as local file path.
            None
        });
        let font_resolver2 = font_resolver.clone();
        let font_resolver3 = font_resolver.clone();
        let usvg_font_resolver = usvg::FontResolver {
            select_font: Box::new(move |font, database| font_resolver2.resolve(font, database)),
            select_fallback: Box::new(move |char, ids, database| {
                font_resolver3.resolve_fallback(char, ids, database)
            }),
        };

        let opt = usvg::Options {
            image_href_resolver: usvg::ImageHrefResolver {
                resolve_data: usvg::ImageHrefResolver::default_data_resolver(),
                resolve_string: image_string_href_resolver,
            },
            font_resolver: usvg_font_resolver,
            fontdb: Arc::new(fontdb::Database::new()),
            max_depth: MAX_SVG_DEPTH,
            ..usvg::Options::default()
        };

        Arc::new(ImageCacheImpl {
            store: Arc::new(Mutex::new(ImageCacheStore {
                polygon_mask_key: None,
                pending_loads: AllPendingLoads::new(),
                completed_loads: HashMap::new(),
                completed_loads_bytes: 0,
                completed_loads_lru: VecDeque::new(),
                failed_loads_fifo: VecDeque::new(),
                vector_images: FxHashMap::default(),
                rasterized_vector_images: FxHashMap::default(),
                broken_image_icon_image: OnceCell::new(),
                paint_api: paint_api.clone(),
                pipeline_id,
                webview_id,
                key_cache: KeyCache::new(),
            evicted_upload_keys: std::collections::HashSet::new(),
                svg_rasterization_task_store: SvgRasterizationTaskStore::default(),
                pending_svg_replacements: Vec::new(),
                last_rasterized_svg_images: FxHashMap::default(),
                image_id_to_svg_ids: FxHashMap::default(),
                retired_svg_image_ids: Vec::new(),
            })),
            svg_id_image_id_map: Arc::new(Mutex::new(FxHashMap::default())),
            broken_image_icon_data: self.broken_image_icon_data.clone(),
            thread_pool: self.thread_pool.clone(),
            usvg_options: Arc::new(opt),
            usvg_font_resolver: font_resolver.clone(),
        })
    }
}

pub struct ImageCacheImpl {
    /// Per-[`ImageCache`] data.
    store: Arc<Mutex<ImageCacheStore>>,
    /// Maps an SVGElement uuid to a pending image id in the store
    svg_id_image_id_map: Arc<Mutex<FxHashMap<Uuid, PendingImageId>>>,
    /// The data to use for the broken image icon used when images cannot load.
    broken_image_icon_data: Arc<ResourceBytes>,
    /// Thread pool for image decoding. This is shared with other [`ImageCache`]s in the
    /// same process.
    thread_pool: Arc<ThreadPool>,
    /// The options for usvg. Contains a fontdb::Database and fontresolver.
    usvg_options: Arc<usvg::Options<'static>>,
    /// A font resolve used for resolving fonts when rasterizing SVGs.
    ///
    /// This is only used inside `usvg::Options` but is here so we can measure it.
    usvg_font_resolver: Arc<dyn FontResolver>,
}

impl ImageCache for ImageCacheImpl {
    fn usvg_options(&self) -> Arc<usvg::Options<'static>> {
        self.usvg_options.clone()
    }

    /// Stage 2b scroll-driven re-upload: layout reports evicted keys that
    /// scrolled back near the viewport; re-materialize and re-add each.
    fn reupload_evicted_images(&self, mut keys: Vec<WebRenderImageKey>) {
        if keys.is_empty() {
            return;
        }
        let mut store = self.store.lock();
        keys.retain(|key| store.evicted_upload_keys.contains(key));
        if keys.is_empty() {
            return;
        }
        // Reverse index: WR key -> raster image, built once per scroll batch
        // rather than scanning all completed loads per key.
        let mut reverse: std::collections::HashMap<WebRenderImageKey, std::sync::Arc<pixels::RasterImage>> =
            std::collections::HashMap::new();
        for load in store.completed_loads.values() {
            if let ImageResponse::Loaded(Image::Raster(image), _) = &load.image_response {
                if let Some(id) = image.id {
                    if store.evicted_upload_keys.contains(&id) {
                        reverse.insert(id, image.clone());
                    }
                }
            }
        }
        let mut reuploaded = 0usize;
        for key in keys {
            if let Some(image) = reverse.get(&key).cloned() {
                store.reupload_if_evicted(&image);
                reuploaded += 1;
            }
        }
        if reuploaded > 0 && *IMGMEM_DEBUG {
            eprintln!("IMGMEM scroll-triggered re-upload batch: {reuploaded} images");
        }
    }

    fn enforce_memory_budgets(&self) {
        let mut store = self.store.lock();
        store.enforce_resident_byte_budget();
    }

    fn release_unreferenced_animated_image(&self, key: WebRenderImageKey) {
        let mut store = self.store.lock();
        let is_cached_animated_image = store.completed_loads.values().any(|load| {
            matches!(
                &load.image_response,
                ImageResponse::Loaded(Image::Raster(image), _)
                    if image.id == Some(key) && image.frames.len() > 1
            )
        });
        if !is_cached_animated_image || store.evicted_upload_keys.contains(&key) {
            return;
        }

        store.paint_api.update_images(
            store.webview_id.into(),
            vec![ImageUpdate::DeleteImage(key)].into(),
        );
        store.evicted_upload_keys.insert(key);
        pixels::IMAGE_GEOMETRY.write().unwrap().remove(&key);
        if *IMGMEM_DEBUG {
            eprintln!("IMGMEM released unreferenced animated image key {key:?}");
        }
    }

    fn memory_reports(&self, prefix: &str, ops: &mut MallocSizeOfOps) -> Vec<Report> {
        let (store_size, pending_capacity, completed_charge) = {
            let store = self.store.lock();
            let pending_capacity = store.pending_loads.loads.values().fold(
                0usize,
                |total, load| {
                    let capacity = match &load.bytes {
                        ImageBytes::InProgress(bytes) => bytes.capacity(),
                        ImageBytes::Complete(bytes) => bytes.capacity(),
                    };
                    total.saturating_add(capacity)
                },
            );
            (
                store.size_of(ops),
                pending_capacity,
                store.completed_loads_bytes,
            )
        };
        let fontdb_size = self.usvg_options.conditional_size_of(ops);
        let broken_image_size = self.broken_image_icon_data.conditional_size_of(ops);
        let svg_id_map = self.svg_id_image_id_map.conditional_size_of(ops);
        let svg_font_resolver = self.usvg_font_resolver.size_of(ops);
        vec![
            Report {
                path: path![prefix, "image-cache", "cache"],
                kind: ReportKind::ExplicitSystemHeapSize,
                size: store_size,
            },
            // These are cross-cutting logical byte counters, not extra
            // allocations. Process-global counters repeat per cache report.
            Report {
                path: path![prefix, "image-cache", "logical", "pending-encoded-capacity"],
                kind: ReportKind::NonExplicitSize,
                size: pending_capacity,
            },
            Report {
                path: path![prefix, "image-cache", "logical", "completed-cache-charge"],
                kind: ReportKind::NonExplicitSize,
                size: completed_charge,
            },
            Report {
                path: path![prefix, "image-cache", "logical", "process-completed-cache-charge"],
                kind: ReportKind::NonExplicitSize,
                size: GLOBAL_COMPLETED_LOADS_BYTES.load(Ordering::Relaxed),
            },
            Report {
                path: path![prefix, "image-cache", "logical", "process-decoded-token-bytes"],
                kind: ReportKind::NonExplicitSize,
                size: pixels::GLOBAL_RESIDENT_DECODED_BYTES.load(Ordering::Relaxed),
            },
            Report {
                path: path![prefix, "image-cache", "svg_id_map"],
                kind: ReportKind::ExplicitSystemHeapSize,
                size: svg_id_map,
            },
            Report {
                path: path![prefix, "image-cache", "broken_image_icon"],
                kind: ReportKind::ExplicitSystemHeapSize,
                size: broken_image_size,
            },
            Report {
                path: path![prefix, "image-cache", "svg_font_resolver"],
                kind: ReportKind::ExplicitSystemHeapSize,
                size: svg_font_resolver,
            },
            Report {
                path: path![prefix, "image-cache", "usvg_options"],
                kind: ReportKind::ExplicitSystemHeapSize,
                size: fontdb_size,
            },
        ]
    }

    #[cfg(feature = "test-util")]
    fn number_of_rasterize_tasks(&self) -> usize {
        self.store.lock().number_of_rasterize_tasks()
    }

    #[cfg(feature = "test-util")]
    fn number_of_pending_svg_key_assignments(&self) -> usize {
        self.store.lock().key_cache.images_pending_keys.iter()
            .filter(|pending| matches!(pending, PendingKey::Svg(_)))
            .count()
    }

    #[cfg(feature = "test-util")]
    fn number_of_evicted_upload_keys(&self) -> usize {
        self.store.lock().evicted_upload_keys.len()
    }

    fn upload_clip_mask_image(
        &self,
        width: i32,
        height: i32,
        rgba: Vec<u8>,
    ) -> Option<WebRenderImageKey> {
        let store = self.store.lock();
        let key = store.paint_api.generate_image_key_blocking(store.webview_id)?;
        let shared = servo_base::generic_channel::GenericSharedMemory::from_bytes(&rgba);
        let descriptor = webrender_api::ImageDescriptor::new(
            width,
            height,
            webrender_api::ImageFormat::RGBA8,
            webrender_api::ImageDescriptorFlags::empty(),
        );
        store.paint_api.add_image(
            key,
            descriptor,
            SerializableImageData::Raw(shared),
            false,
        );
        Some(key)
    }

    fn get_image_key(&self) -> Option<WebRenderImageKey> {
        let mut store = self.store.lock();
        if let KeyCacheState::Ready(ref mut cache) = store.key_cache.cache {
            if let Some(image_key) = cache.pop() {
                return Some(image_key);
            }

            store.fetch_more_image_keys();
        }

        store
            .paint_api
            .generate_image_key_blocking(store.webview_id)
    }

    fn get_image(
        &self,
        url: ServoUrl,
        origin: ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> Option<Image> {
        let mut store = self.store.lock();
        let result = store.get_completed_image_if_available(url, origin, cors_setting);
        match result {
            Some(Ok((img, _))) => Some(img),
            _ => None,
        }
    }

    fn get_cached_image_status(
        &self,
        url: ServoUrl,
        origin: &ImmutableOrigin,
        cors_setting: Option<CorsSettings>,
    ) -> ImageCacheResult {
        let mut store = self.store.lock();
        if let Some(result) =
            store.get_completed_image_if_available(url.clone(), origin.clone(), cors_setting)
        {
            match result {
                Ok((image, image_url)) => {
                    debug!("{} is available", url);
                    let n = IMGCOUNT_COMPLETED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                    if std::env::var("FEATHER_IMGPROF").is_ok() && n % 250 == 0 {
                        eprintln!("IMGPROF completed-hit#{}", n);
                    }
                    return ImageCacheResult::Available(ImageOrMetadataAvailable::ImageAvailable {
                        image,
                        url: image_url,
                    });
                },
                Err(()) => {
                    debug!("{} is not available", url);
                    return ImageCacheResult::FailedToLoadOrDecode;
                },
            }
        }

        let result = store
            .pending_loads
            .get_cached(url.clone(), origin, cors_setting);
        match result {
            CacheResult::Hit(key, pl) => {
                let n = IMGCOUNT_HIT.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if std::env::var("FEATHER_IMGPROF").is_ok() && n % 250 == 0 {
                    eprintln!("IMGPROF pending-hit#{}", n);
                }
                match (&pl.result, &pl.metadata) {
                (&Some(Ok(_)), _) => ImageCacheResult::Pending(key),
                (&None, Some(meta)) => {
                    debug!("Metadata available for {} ({:?})", url, key);
                    ImageCacheResult::Available(ImageOrMetadataAvailable::MetadataAvailable(
                        *meta, key,
                    ))
                },
                (&Some(Err(_)), _) | (&None, &None) => {
                    debug!("{} ({:?}) is still pending", url, key);
                    ImageCacheResult::Pending(key)
                },
                }
            },
            CacheResult::Miss(Some((key, _pl))) => {
                debug!("Should be requesting {} ({:?})", url, key);
                let n = IMGCOUNT_MISS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                if std::env::var("FEATHER_IMGPROF").is_ok() {
                    eprintln!("IMGPROF miss#{} url={}", n, url);
                }
                ImageCacheResult::ReadyForRequest(key)
            },
            CacheResult::Miss(None) => {
                debug!("Couldn't find an entry for {}", url);
                ImageCacheResult::FailedToLoadOrDecode
            },
        }
    }

    fn add_rasterization_complete_listener(
        &self,
        pipeline_id: PipelineId,
        image_id: PendingImageId,
        requested_size: DeviceIntSize,
        callback: ImageCacheResponseCallback,
    ) {
        {
            let mut store = self.store.lock();
            let key = (image_id, requested_size);
            if !store.vector_images.contains_key(&image_id) {
                warn!("Unknown image requested for rasterization for key {key:?}");
                return;
            };

            let Some(task) = store.rasterized_vector_images.get_mut(&key) else {
                warn!("Image rasterization task not found in the cache for key {key:?}");
                return;
            };

            // If `result` is `None`, the task is still pending.
            if task.result.is_none() {
                task.listeners.push((pipeline_id, callback));
                return;
            }
        }

        callback(ImageCacheResponseMessage::VectorImageRasterizationComplete(
            RasterizationCompleteResponse {
                pipeline_id,
                image_id,
                requested_size,
            },
        ));
    }

    fn rasterize_vector_image(
        &self,
        image_id: PendingImageId,
        requested_size: DeviceIntSize,
        svg_id: Option<Uuid>,
    ) -> RasterizationResult {
        let mut store = self.store.lock();
        let Some(vector_image) = store.vector_images.get(&image_id).cloned() else {
            warn!("Unknown image id {image_id:?} requested for rasterization");
            return RasterizationResult::InvalidSvgParameters;
        };

        let mut replaced_old_image_id = None;
        if let Some(svg_id) = svg_id {
            let ids = store.image_id_to_svg_ids.entry(image_id).or_default();
            if !ids.contains(&svg_id) {
                ids.push(svg_id);
            }
            if let Some(old_mapped_image_id) =
                self.svg_id_image_id_map.lock().insert(svg_id, image_id) &&
                old_mapped_image_id != image_id
            {
                if let Some(old_ids) = store.image_id_to_svg_ids.get_mut(&old_mapped_image_id) {
                    old_ids.retain(|id| id != &svg_id);
                    if old_ids.is_empty() {
                        store.image_id_to_svg_ids.remove(&old_mapped_image_id);
                    }
                }
                replaced_old_image_id = Some(old_mapped_image_id);
            }
        }

        let cached_result = store
            .rasterized_vector_images
            .get(&(image_id, requested_size))
            .and_then(|task| task.result.clone());
        if let Some(result) = cached_result {
            if let Some(svg_id) = svg_id {
                store
                    .last_rasterized_svg_images
                    .insert(svg_id, (image_id, result.clone()));
            }
            if let Some(old_id) = replaced_old_image_id {
                store.evict_retired_svg_images(image_id);
                if old_id != image_id && !store.retired_svg_image_ids.contains(&old_id) {
                    store.retired_svg_image_ids.push(old_id);
                }
            }
            return RasterizationResult::Image(result);
        }
        if let Some(old_id) = replaced_old_image_id {
            store.pending_svg_replacements.push((image_id, old_id));
        }

        let natural_size = vector_image.svg_tree.size().to_int_size();
        let natural_tinyskia_size = {
            let width = natural_size.width().min(MAX_SVG_PIXMAP_DIMENSION);
            let height = natural_size.height().min(MAX_SVG_PIXMAP_DIMENSION);
            tiny_skia::IntSize::from_wh(width, height)
        };
        let tinyskia_requested_size = {
            let width = requested_size
                .width
                .try_into()
                .unwrap_or(0)
                .min(MAX_SVG_PIXMAP_DIMENSION);
            let height = requested_size
                .height
                .try_into()
                .unwrap_or(0)
                .min(MAX_SVG_PIXMAP_DIMENSION);
            tiny_skia::IntSize::from_wh(width, height).or(natural_tinyskia_size)
        };
        let Some(tinyskia_requested_size) = tinyskia_requested_size else {
            debug!(
                "Asked for requested size {:?} which has zero size, and natural size {:?} has zero dimension. Not returning image",
                requested_size, natural_size
            );
            return RasterizationResult::InvalidSvgParameters;
        };

        if natural_tinyskia_size.is_none() {
            debug!("SVG natural size has zero dimension. Not returning image");
            return RasterizationResult::InvalidSvgParameters;
        }

        let Some(ticket) = store.svg_rasterization_task_store.start(image_id, requested_size) else {
            return RasterizationResult::PendingRasterization;
        };
        store.rasterized_vector_images.entry((image_id, requested_size)).or_default();

        let store = self.store.clone();
        self.thread_pool.spawn(move || {
            // A retired request may have been waiting in the worker queue.
            if !store.lock().svg_rasterization_task_store.is_current(image_id, requested_size, ticket) {
                return;
            }
            let transform = tiny_skia::Transform::from_scale(
                tinyskia_requested_size.width() as f32 / natural_size.width() as f32,
                tinyskia_requested_size.height() as f32 / natural_size.height() as f32,
            );
            let mut pixmap = tiny_skia::Pixmap::new(
                tinyskia_requested_size.width(),
                tinyskia_requested_size.height(),
            )
            .unwrap();

            // Some SVG documents, primarily ones created by fuzzers, can cause resvg to fail
            // assertions and panic. We catch any panics in `resvg::render` here so that we don't
            // crash the whole engine for such cases. In case of a panic, the completion listeners
            // added for this request will never get called.
            //
            // We also need to set `SUPPRESS_ABORT_IN_PANIC_HOOK` for the duration of the call
            // because servoshell registers a custom hook that intercepts the panic and crashes
            // the process when run in hard_fail mode.
            //
            // `AssertUnwindSafe` should be safe here since we will remove the `vector_image`
            // from `store.vector_images` and won't use it again. This assumes `resvg::render`
            // doesn't use internal global state that could become invalid after the panic.
            SUPPRESS_ABORT_IN_PANIC_HOOK.set(true);
            let resvg_result = std::panic::catch_unwind(AssertUnwindSafe(|| {
                resvg::render(&vector_image.svg_tree, transform, &mut pixmap.as_mut());

                let bytes = pixmap.take();
                let frame = ImageFrame {
                    delay: None,
                    byte_range: 0..bytes.len(),
                    width: tinyskia_requested_size.width(),
                    height: tinyskia_requested_size.height(),
                };

                let bytes = Arc::new(bytes);
                RasterImage {
                    metadata: ImageMetadata {
                        width: tinyskia_requested_size.width(),
                        height: tinyskia_requested_size.height(),
                    },
                    format: PixelFormat::RGBA8,
                    frames: vec![frame],
                    decoded_residency: std::sync::Arc::new(std::sync::RwLock::new(
                        pixels::DecodedBytes::Resident(pixels::ResidentBytes::new(bytes)),
                    )),
                    encoded_bytes: None,
                    id: None,
                    cors_status: vector_image.cors_status,
                    load_time: None,
                    is_opaque: false,
                    loop_count: None,
                }
            }));
            SUPPRESS_ABORT_IN_PANIC_HOOK.set(false);

            match resvg_result {
                Ok(rasterized_image) => {
                    let mut store = store.lock();
                    if !store.svg_rasterization_task_store.is_current(image_id, requested_size, ticket) {
                        return;
                    }
                    let Some(task) = store.rasterized_vector_images.get_mut(&(image_id, requested_size)) else {
                        store.svg_rasterization_task_store.cancel(image_id, requested_size);
                        return;
                    };
                    task.bytes_result = Some(rasterized_image.clone());
                    store.load_image_with_keycache(PendingKey::Svg((
                        image_id,
                        rasterized_image,
                        requested_size,
                        ticket,
                    )));
                },
                Err(_) => {
                    warn!("resvg panicked while rasterizing SVG image {image_id:?} at {requested_size:?}");
                    let mut store = store.lock();
                    // A canceled worker must not remove a newer request or source.
                    if !store.svg_rasterization_task_store.is_current(image_id, requested_size, ticket) {
                        return;
                    }
                    store.svg_rasterization_task_store.cancel(image_id, requested_size);
                    store
                        .rasterized_vector_images
                        .remove(&(image_id, requested_size));

                    // Remove the `image_id` from `vector_images` so the check at the top of this
                    // method will fail for subsequent calls and won't trigger rasterization
                    // again. Note, however, this means subsequent rasterization requests for
                    // a different `requested_size` will also fail, but the panics in resvg so far
                    // seem indepenent of the size, so this should be good enough.
                    store.vector_images.remove(&image_id);
                },
            }
        });
        RasterizationResult::PendingRasterization
    }

    fn rasterize_vector_image_bytes(
        &self,
        image_id: PendingImageId,
        requested_size: DeviceIntSize,
        svg_id: Option<Uuid>,
    ) -> RasterizationResult {
        // Trigger (or fast-path) the normal rasterization job, then report byte-level
        // readiness independently of the WebRender key-assignment round-trip.
        let result = self.rasterize_vector_image(image_id, requested_size, svg_id);
        if matches!(result, RasterizationResult::InvalidSvgParameters) {
            return result;
        }
        let store = self.store.lock();
        if let Some(task) = store
            .rasterized_vector_images
            .get(&(image_id, requested_size))
        {
            if let Some(bytes) = task.bytes_result.as_ref() {
                return RasterizationResult::Image(bytes.clone());
            }
        }
        RasterizationResult::PendingRasterization
    }

    /// Add a new listener for the given pending image id. If the image is already present,
    /// the responder will still receive the expected response.
    fn add_listener(&self, listener: ImageLoadListener) {
        let mut store = self.store.lock();
        self.add_listener_with_store(&mut store, listener);
    }

    fn evict_completed_image(
        &self,
        url: &ServoUrl,
        origin: &ImmutableOrigin,
        cors_setting: &Option<CorsSettings>,
    ) {
        let mut store = self.store.lock();
        store.remove_loaded_image(url, origin, cors_setting);
    }

    fn evict_rasterized_image(&self, svg_id: &Uuid) {
        let mut store = self.store.lock();
        let mut ids_to_check = Vec::new();
        let mapped_still_in_use = {
            let mut map = self.svg_id_image_id_map.lock();
            if let Some(mapped_image_id) = map.remove(svg_id) {
                ids_to_check.push(mapped_image_id);
            }
            if let Some((live_id, _)) = store.last_rasterized_svg_images.remove(svg_id) &&
                !ids_to_check.contains(&live_id)
            {
                ids_to_check.push(live_id);
            }
            ids_to_check
                .iter()
                .map(|id| (*id, map.values().any(|mapped| mapped == id)))
                .collect::<Vec<_>>()
        };
        if mapped_still_in_use.is_empty() {
            return;
        }
        for (image_id, in_svg_map) in mapped_still_in_use {
            if let Some(svg_ids) = store.image_id_to_svg_ids.get_mut(&image_id) {
                svg_ids.retain(|id| id != svg_id);
                if svg_ids.is_empty() {
                    store.image_id_to_svg_ids.remove(&image_id);
                }
            }
            let in_last_rasterized = store
                .last_rasterized_svg_images
                .values()
                .any(|(live_id, _)| *live_id == image_id);
            if in_svg_map || in_last_rasterized {
                continue;
            }
            store
                .pending_svg_replacements
                .retain(|(new_id, old_id)| *new_id != image_id && *old_id != image_id);
            store
                .retired_svg_image_ids
                .retain(|retired_id| *retired_id != image_id);
            store.pending_loads.remove(&image_id);
            store.vector_images.remove(&image_id);
            store
                .svg_rasterization_task_store
                .remove_all_for_id(image_id);
            let images_to_remove = store
                .rasterized_vector_images
                .keys()
                .filter(|(id, _size)| *id == image_id)
                .cloned()
                .collect::<Vec<_>>();
            for (id, requested_size) in images_to_remove {
                store.remove_rasterized_vector_image(&id, &requested_size);
            }
        }
    }

    fn last_rasterized_svg_image(&self, svg_id: &Uuid) -> Option<RasterImage> {
        self.store
            .lock()
            .last_rasterized_svg_images
            .get(svg_id)
            .map(|(_, image)| image.clone())
    }

    /// Inform the image cache about a response for a pending request.
    fn notify_pending_response(&self, id: PendingImageId, action: FetchResponseMsg) {
        match (action, id) {
            (FetchResponseMsg::ProcessRequestBody(..), _) |
            (FetchResponseMsg::ProcessCspViolations(..), _) => (),
            (FetchResponseMsg::ProcessResponse(_, response), _) => {
                if std::env::var("FEATHER_IMGPROF").is_ok() && response.is_err() {
                    static RESP_ERR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    let n = RESP_ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)+1;
                    if n%100==0 { eprintln!("IMGPROF resp-err#{}", n); }
                }
                debug!("Received {:?} for {:?}", response.as_ref().map(|_| ()), id);
                let mut store = self.store.lock();
                if let Some(pending_load) = store.pending_loads.get_by_key_mut(&id) {
                    let (cors_status, metadata): (_, Option<Metadata>) = match response {
                        Ok(fetch_metadata) => {
                            (fetch_metadata.cors_status(), Some(fetch_metadata.into()))
                        },
                        Err(_) => (CorsStatus::Unsafe, None),
                    };
                    let (final_url, content_type) = metadata.map_or((None, None), |metadata| {
                        (
                            Some(metadata.final_url),
                            metadata
                                .content_type
                                .map(|content_type| content_type.into_inner().into()),
                        )
                    });
                    pending_load.final_url = final_url;
                    pending_load.content_type = content_type;
                    pending_load.cors_status = cors_status;
                } else {
                    debug!("Pending load for id {:?} already evicted from cache", id);
                }
            },
            (FetchResponseMsg::ProcessResponseChunk(_, data), _) => {
                debug!("Got some data for {:?}", id);
                let mut store = self.store.lock();
                if let Some(pending_load) = store.pending_loads.get_by_key_mut(&id) {
                    pending_load.bytes.extend_from_slice(&data);

                    // jmr0 TODO: possibly move to another task?
                    if pending_load.metadata.is_none() {
                        let mut reader = std::io::Cursor::new(pending_load.bytes.as_slice());
                        if let Ok(info) = imsz_from_reader(&mut reader) {
                            let img_metadata = ImageMetadata {
                                width: info.width as u32,
                                height: info.height as u32,
                            };
                            let mut seen_pipelines = std::collections::HashSet::new();
                            for listener in &pending_load.listeners {
                                if seen_pipelines.insert(listener.pipeline_id()) {
                                    listener.respond(ImageResponse::MetadataLoaded(img_metadata));
                                }
                            }
                            pending_load.metadata = Some(img_metadata);
                        }
                    }
                } else {
                    debug!("Pending load for id {:?} already evicted from cache", id);
                }
            },
            (FetchResponseMsg::ProcessResponseEOF(_, result, timing), key) => {
                debug!("Received EOF for {:?}", key);
                if std::env::var("FEATHER_IMGPROF").is_ok() {
                    static EOF_OK: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    static EOF_ERR: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
                    match &result {
                        Ok(_) => { let n = EOF_OK.fetch_add(1, std::sync::atomic::Ordering::Relaxed)+1; if n%100==0 { eprintln!("IMGPROF eof-ok#{}", n); } },
                        Err(e) => { let n = EOF_ERR.fetch_add(1, std::sync::atomic::Ordering::Relaxed)+1; if n%100==0 { eprintln!("IMGPROF eof-err#{} last={:?}", n, e); } },
                    }
                }
                match result {
                    Ok(_) => {
                        let (bytes, cors_status, content_type) = {
                            let mut store = self.store.lock();
                            if let Some(pending_load) = store.pending_loads.get_by_key_mut(&id) {
                                pending_load.result = Some(Ok(()));
                                pending_load.response_end = Some(
                                    timing.response_end.unwrap_or_else(CrossProcessInstant::now),
                                );
                                debug!("Async decoding {} ({:?})", pending_load.url, key);
                                (
                                    pending_load.bytes.mark_complete(),
                                    pending_load.cors_status,
                                    pending_load.content_type.clone(),
                                )
                            } else {
                                debug!("Pending load for id {:?} already evicted from cache", id);
                                return;
                            }
                        };

                        let local_store = self.store.clone();
                        let usvg_options = self.usvg_options.clone();
                        self.thread_pool.spawn(move || {
                            let msg = decode_bytes_sync(
                                key,
                                &bytes,
                                cors_status,
                                content_type,
                                usvg_options,
                            );
                            local_store.lock().handle_decoder(msg);
                        });
                    },
                    Err(error) => {
                        debug!("Processing error for {key:?}: {error:?}");
                        let mut store = self.store.lock();
                        store.complete_load(id, LoadResult::FailedToLoadOrDecode)
                    },
                }
            },
            (FetchResponseMsg::ProcessContentLength(_response_id, size), _key) => {
                let mut store = self.store.lock();
                if let Some(pending_load) = store.pending_loads.get_by_key_mut(&id) {
                    pending_load.bytes.set_capacity(size);
                }
            },
        }
    }

    /// This method does not block
    fn dispatch_fill_key_cache_with_batch_of_keys(&self, image_keys: Vec<WebRenderImageKey>) {
        // This is safe to do because of the following reason.
        // The only way this can be in a unwelcome state is the following chain of events
        // dispatch_fill_key -> get_image_key -> fetch_image_keys -> insert_keys_and_load_images.
        // However, we ignore all calls for this when the state is set to processing. Returning
        // the state to anything else enforces that we have the exclusive write access to the KeyCache.
        {
            let mut store = self.store.lock();
            if matches!(store.key_cache.cache, KeyCacheState::PipelineClosed) {
                return;
            }
            store.key_cache.cache = KeyCacheState::Processing;
        }

        let store = self.store.clone();
        self.thread_pool.spawn(move || {
            store.lock().insert_keys_and_load_images(image_keys);
        });
    }

    fn clear(&self) {
        self.store.lock().clear();
        *self.svg_id_image_id_map.lock() = Default::default();
    }

    fn discard_completed_loads(&self) {
        self.store.lock().discard_completed_loads();
    }

    fn get_broken_image_icon(&self) -> Option<Arc<RasterImage>> {
        let store = self.store.lock();
        store
            .broken_image_icon_image
            .get_or_init(|| {
                let mut image = load_from_memory(
                    self.broken_image_icon_data.as_ref().as_ref(),
                    CorsStatus::Unsafe,
                )
                .or_else(|| load_from_memory(FALLBACK_RIPPY, CorsStatus::Unsafe))?;
                let image_key = store
                    .paint_api
                    .generate_image_key_blocking(store.webview_id)
                    .expect("Could not generate image key for broken image icon");
                set_webrender_image_key(&store.paint_api, &mut image, image_key);
                Some(Arc::new(image))
            })
            .clone()
    }
}

impl ImageCacheStore {
    /// Clear the image cache.
    // Webrender currently does not care about keys that are loaded but do not have an image attached to it.
    fn clear(&mut self) {
        let deletions: smallvec::SmallVec<_> = self
            .completed_loads
            .values()
            .filter_map(|load| match &load.image_response {
                ImageResponse::Loaded(Image::Raster(image), _) => {
                    image.id.map(ImageUpdate::DeleteImage)
                },
                _ => None,
            })
            .chain(
                self.rasterized_vector_images
                    .values()
                    .filter_map(|task| task.result.as_ref()?.id.map(ImageUpdate::DeleteImage)),
            )
            .chain(
                self.broken_image_icon_image
                    .get()
                    .and_then(|icon| icon.as_ref())
                    .and_then(|icon| icon.id)
                    .map(ImageUpdate::DeleteImage),
            )
            .collect();
        if !deletions.is_empty() {
            self.paint_api
                .update_images(self.webview_id.into(), deletions);
        }
        // Clear these fields, since `clear()` will be called multiple times,
        // explicitly on pipeline close, and again on Drop (as a safeguard,
        // since we could forget to explicitly clear).
        self.completed_loads = Default::default();
        release_completed_load_accounting(
            &GLOBAL_COMPLETED_LOADS_BYTES,
            &mut self.completed_loads_bytes,
        );
        self.completed_loads_lru = Default::default();
        self.failed_loads_fifo = Default::default();
        // Both re-upload paths look up completed loads; there is no source
        // remaining for these old upload keys after clearing the cache.
        self.evicted_upload_keys = Default::default();
        self.vector_images = Default::default();
        self.rasterized_vector_images = Default::default();
        self.svg_rasterization_task_store.clear();
        self.pending_svg_replacements = Default::default();
        self.last_rasterized_svg_images = Default::default();
        self.image_id_to_svg_ids = Default::default();
        self.retired_svg_image_ids = Default::default();
        self.pending_loads = Default::default();
        self.key_cache = Default::default();

        let _ = self.broken_image_icon_image.take();
    }

    /// Drop every fully-loaded image in the cache. Unlike [`Self::clear`] this
    /// leaves pending loads (and their listeners), the SVG source map, the key
    /// cache and the broken-image icon intact, so in-flight fetches still
    /// complete and the cache keeps working. Any `Arc`s to the decoded data
    /// still held by the DOM keep the underlying bytes alive, so this only
    /// frees what callers have also released.
    fn discard_completed_loads(&mut self) {
        let deletions: smallvec::SmallVec<_> = self
            .completed_loads
            .values()
            .filter_map(|load| match &load.image_response {
                ImageResponse::Loaded(Image::Raster(image), _) => {
                    image.id.map(ImageUpdate::DeleteImage)
                },
                _ => None,
            })
            .chain(
                self.rasterized_vector_images
                    .values()
                    .filter_map(|task| task.result.as_ref()?.id.map(ImageUpdate::DeleteImage)),
            )
            .collect();
        if !deletions.is_empty() {
            self.paint_api.update_images(self.webview_id.into(), deletions);
        }
        debug!(
            "Discarded {} completed image loads ({} bytes)",
            self.completed_loads.len(),
            self.completed_loads_bytes
        );
        self.completed_loads = Default::default();
        release_completed_load_accounting(
            &GLOBAL_COMPLETED_LOADS_BYTES,
            &mut self.completed_loads_bytes,
        );
        self.completed_loads_lru = Default::default();
        self.failed_loads_fifo = Default::default();
        // Both re-upload paths look up completed loads; there is no source
        // remaining for these old upload keys after clearing the cache.
        self.evicted_upload_keys = Default::default();
        // Completed surfaces are reclaimable. Pending jobs and their
        // listeners must survive a temporary hide, along with their tickets.
        self.rasterized_vector_images.retain(|_, task| task.result.is_none());
        self.last_rasterized_svg_images.clear();
        self.image_id_to_svg_ids.clear();
        for (_, old_id) in std::mem::take(&mut self.pending_svg_replacements) {
            self.vector_images.remove(&old_id);
            self.remove_vector_rasterizations(old_id);
        }
        for old_id in std::mem::take(&mut self.retired_svg_image_ids) {
            self.vector_images.remove(&old_id);
            self.remove_vector_rasterizations(old_id);
        }
    }
}

impl Drop for ImageCacheStore {
    fn drop(&mut self) {
        self.clear();
    }
}

impl ImageCacheImpl {
    /// Require self.store.lock() before calling.
    fn add_listener_with_store(&self, store: &mut ImageCacheStore, listener: ImageLoadListener) {
        let id = listener.id;
        if let Some(load) = store.pending_loads.get_by_key_mut(&id) {
            if let Some(ref metadata) = load.metadata {
                listener.respond(ImageResponse::MetadataLoaded(*metadata));
            }
            load.add_listener(listener);
            return;
        }
        if let Some(load) = store.completed_loads.values().find(|l| l.id == id) {
            listener.respond(load.image_response.clone());
            return;
        }
        warn!("Couldn't find cached entry for listener {:?}", id);
    }
}
