/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::HashMap;
use std::fmt::Debug;
use std::thread;

use indexmap::IndexMap;
use log::error;
use net_traits::request::Request;
use net_traits::response::Response;
use servo_base::generic_channel::{self, GenericReceiver, GenericSender};
use servo_url::ImmutableOrigin;
use storage_traits::cache_storage::{
    CacheStorageError, CacheStorageThreadHandle, CacheStorageThreadMessage,
    CacheStorageThreadResponse, CachedResponse,
};
use storage_traits::client_storage::StorageProxyMap;

trait CacheStorageEngine {
    type Error: Debug;

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-has>
    fn has_cache(
        &self,
        origin: &ImmutableOrigin,
        cache_name: &str,
    ) -> Result<bool, CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-open>
    fn open_cache(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: String,
        proxy_map: &StorageProxyMap,
    ) -> Result<(), CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-keys>
    fn keys(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
    ) -> Result<Vec<String>, CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-keys>
    fn cache_names(&self, origin: &ImmutableOrigin) -> Vec<String>;

    /// <https://w3c.github.io/ServiceWorker/#dom-cachestorage-delete>
    fn delete_cache(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        proxy_map: &StorageProxyMap,
    ) -> Result<bool, CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-keys>
    /// Enumerate the cache names existing for the origin.
    fn cache_names(
        &mut self,
        origin: ImmutableOrigin,
    ) -> Result<Vec<String>, CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-put>
    fn put_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        entry: CachedResponse,
    ) -> Result<(), CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-match>
    /// <https://w3c.github.io/ServiceWorker/#cache-storage-match>
    /// Cross-cache match over every cache of the origin.
    fn match_entry_any(
        &mut self,
        origin: ImmutableOrigin,
        url: &str,
    ) -> Result<Option<CachedResponse>, CacheStorageError<Self::Error>>;

    fn match_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        url: &str,
    ) -> Result<Option<CachedResponse>, CacheStorageError<Self::Error>>;

    /// <https://w3c.github.io/ServiceWorker/#cache-delete>
    fn delete_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        url: &str,
    ) -> Result<bool, CacheStorageError<Self::Error>>;
}

/// <https://w3c.github.io/ServiceWorker/#dfn-request-response-list>
pub struct RequestResponseList {
    /// A list of cached entries keyed by exact request url (simplified matching).
    pub list: Vec<CachedResponse>,
}

pub struct MemCacheStorageEngine {
    /// “A name to cache map is an ordered map”
    /// <https://w3c.github.io/ServiceWorker/#dfn-name-to-cache-map>
    name_to_cache_map: HashMap<(ImmutableOrigin, String), RequestResponseList>,
    /// Per-cache bottle directories (the client-storage registry hands one to
    /// every cache at open time). Presence of a dir entry means the cache is
    /// write-through persisted; absence (tests/memory mode) means pure memory.
    dirs: HashMap<(ImmutableOrigin, String), PathBuf>,
}

impl MemCacheStorageEngine {
    /// Write-through persist a cache's entries into its bottle directory.
    /// Best-effort: persistence failure degrades to in-memory behavior rather
    /// than failing the operation.
    fn persist_cache(&self, key: &(ImmutableOrigin, String)) {
        let (Some(dir), Some(cache)) = (self.dirs.get(key), self.name_to_cache_map.get(key)) else {
            return;
        };
        let _ = std::fs::create_dir_all(dir);
        match bincode::serialize(&cache.list) {
            Ok(bytes) => {
                let tmp = dir.join("entries.bin.tmp");
                if std::fs::write(&tmp, bytes).is_ok() {
                    let _ = std::fs::rename(&tmp, dir.join("entries.bin"));
                }
            },
            Err(err) => error!("Failed to serialize cache entries: {err:?}"),
        }
    }

    /// Load persisted entries for a cache, if any. Returns the number loaded.
    fn load_cache(&mut self, key: &(ImmutableOrigin, String)) -> usize {
        let Some(dir) = self.dirs.get(key).cloned() else {
            return 0;
        };
        let path = dir.join("entries.bin");
        let Ok(bytes) = std::fs::read(&path) else {
            return 0;
        };
        let Ok(list) = bincode::deserialize::<Vec<CachedResponse>>(&bytes) else {
            return 0;
        };
        let count = list.len();
        if count > 0 {
            if let Some(cache) = self.name_to_cache_map.get_mut(key) {
                if cache.list.is_empty() {
                    cache.list = list;
                }
            }
        }
        count
    }
}

impl CacheStorageEngine for MemCacheStorageEngine {
    type Error = ();

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-has>
    /// The parallel steps.
    fn has_cache(
        &self,
        origin: &ImmutableOrigin,
        cache_name: &str,
    ) -> Result<bool, CacheStorageError<Self::Error>> {
        // Step 2.1:For each key → value of the relevant name to cache map:
        // Step 2.1.1: If cacheName matches key, resolve promise with true and abort these steps.
        // Step 2.2: Resolve promise with false.
        // Note: promise resolved in the callback in CacheStorage.
        Ok(self
            .caches_by_origin
            .get(origin)
            .is_some_and(|caches| caches.contains_key(cache_name)))
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-open>
    /// The parallel steps.
    fn open_cache(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: String,
        proxy_map: &StorageProxyMap,
    ) -> Result<(), CacheStorageError<Self::Error>> {
        // Step 2.1: For each key → value of the relevant name to cache map:
        // Step 2.1.1: If cacheName matches key, then:
        // Resolve promise with a new Cache object that represents value.
        // Note: promise resolved in script.
        if self.has_cache(&origin, &cache_name)? {
            // Step 2.1.2: Abort these steps.
            return Ok(());
        }

        // Step 2.2: Let cache be a new request response list.
        let cache = RequestResponseList { list: Vec::new() };

        // Step 2.3: Set the relevant name to cache map[cacheName] to cache.
        // If this cache write operation failed due to exceeding the granted quota limit,
        // reject promise with a QuotaExceededError and abort these steps.
        // Note: there are no quota checks storage side at this point.
        let Ok(response) = proxy_map
            .handle
            .create_database(proxy_map.bottle_id, cache_name.clone())
            .recv()
        else {
            return Err(CacheStorageError::Internal(()));
        };
        if response.is_err() {
            return Err(CacheStorageError::Internal(()));
        }
        let key = (origin, cache_name);
        if let Ok((dir, _newly_created)) = response {
            self.dirs.insert(key.clone(), dir);
        }
        self.name_to_cache_map.insert(key.clone(), cache);
        self.load_cache(&key);

        // Step 2.4: Resolve promise with a new Cache object that represents cache.
        // Note: promise resolved in script.
        Ok(())
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-keys>
    /// The parallel steps.
    fn keys(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
    ) -> Result<Vec<String>, CacheStorageError<Self::Error>> {
        // Step 5.1: Let requests be an empty list.
        let mut requests: Vec<String> = Vec::new();

        // Step 5.2: If the optional argument request is omitted, then:
        // Step 5.2.1: For each requestResponse of the relevant request response list:
        let Some(relevant_cache) = self
            .caches_by_origin
            .get(&origin)
            .and_then(|caches| caches.get(cache_name))
        else {
            return Err(CacheStorageError::Internal(()));
        };
        // Step 5.2.2: Add requestResponse’s request to requests.
        for entry in &relevant_cache.list {
            requests.push(entry.url.clone());
        }

        // Step 5.3: Else:
        // Note: implementing this steps depends on Query Cache; todo.

        Ok(requests)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-keys>
    /// The parallel steps: every key of the relevant name to cache map for
    /// this origin, in creation order (insertion order is not tracked —
    /// map iteration order is the honest approximation; callers in the
    /// versioned-cache cleanup pattern only need membership).
    fn cache_names(
        &mut self,
        origin: ImmutableOrigin,
    ) -> Result<Vec<String>, CacheStorageError<Self::Error>> {
        Ok(self
            .name_to_cache_map
            .keys()
            .filter(|(o, _)| *o == origin)
            .map(|(_, name)| name.clone())
            .collect())
    }

    fn cache_names(&self, origin: &ImmutableOrigin) -> Vec<String> {
        // Step 2.1: Let cacheKeys be the result of getting the keys of the relevant name to cache map.
        // Note: The items in the result ordered set are in the order that their corresponding entry
        // was added to the name to cache map.
        self.caches_by_origin
            .get(origin)
            .map(|caches| caches.keys().cloned().collect())
            .unwrap_or_default()

    /// <https://w3c.github.io/ServiceWorker/#dom-cachestorage-delete>
    /// The "running the algorithm specified in has" part, and the parallel steps.
    fn delete_cache(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        proxy: &StorageProxyMap,
    ) -> Result<bool, CacheStorageError<Self::Error>> {
        // Step 1: Let promise be the result of running the algorithm specified in has(cacheName) method with cacheName.
        // Step 2: Return the result of reacting to promise with a fulfillment handler that,
        // when called with argument cacheExists,
        // performs the following substeps:
        // Note: skipping th promise here.

        // Step 2.1: If cacheExists is false, then:
        // Step 2.1.1: Return false.
        let Some(caches) = self.caches_by_origin.get_mut(&origin) else {
            return Ok(false);
        };

        // Step 2.3: Run the following substeps in parallel:
        // Step 2.3.1: Remove the relevant name to cache map[cacheName].
        let has = caches.shift_remove(cache_name).is_some();
        if caches.is_empty() {
            self.caches_by_origin.remove(&origin);
        }

        if has {
            let Ok(response) = proxy
                .handle
                .delete_database(proxy.bottle_id, cache_name.to_string())
                .recv()
            else {
                return Err(CacheStorageError::Internal(()));
            };
            if response.is_err() {
                return Err(CacheStorageError::Internal(()));
            }
        }

        // Step 2.3.2: Resolve cacheJobPromise with true.
        // Note: promise resolved in script.
        Ok(has)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-put>
    /// Simplified: request matching by exact url only (ignoreSearch/ignoreMethod/ignoreVary
    /// not yet honored). An existing entry with the same url is replaced, per spec step 7.
    fn put_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        entry: CachedResponse,
    ) -> Result<(), CacheStorageError<Self::Error>> {
        let key = (origin, cache_name.to_string());
        let Some(cache) = self.name_to_cache_map.get_mut(&key) else {
            return Err(CacheStorageError::Internal(()));
        };
        cache.list.retain(|existing| existing.url != entry.url);
        cache.list.push(entry);
        self.persist_cache(&key);
        Ok(())
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-match>
    /// Simplified exact-url matching.
    /// Simplified: iteration order is the HashMap's, not creation order —
    /// first-hit priority across multiple caches is unspecified (single-cache
    /// usage, the dominant real-world pattern, is unaffected).
    fn match_entry_any(
        &mut self,
        origin: ImmutableOrigin,
        url: &str,
    ) -> Result<Option<CachedResponse>, CacheStorageError<Self::Error>> {
        for ((entry_origin, _name), cache) in &self.name_to_cache_map {
            if *entry_origin == origin {
                for entry in &cache.list {
                    if entry.url == url {
                        return Ok(Some(entry.clone()));
                    }
                }
            }
        }
        Ok(None)
    }

    fn match_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        url: &str,
    ) -> Result<Option<CachedResponse>, CacheStorageError<Self::Error>> {
        let Some(cache) = self
            .name_to_cache_map
            .get(&(origin, cache_name.to_string()))
        else {
            return Err(CacheStorageError::Internal(()));
        };
        for entry in &cache.list {
            if entry.url == url {
                return Ok(Some(entry.clone()));
            }
        }
        Ok(None)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-delete>
    fn delete_entry(
        &mut self,
        origin: ImmutableOrigin,
        cache_name: &str,
        url: &str,
    ) -> Result<bool, CacheStorageError<Self::Error>> {
        let key = (origin, cache_name.to_string());
        let Some(cache) = self.name_to_cache_map.get_mut(&key) else {
            return Err(CacheStorageError::Internal(()));
        };
        let before = cache.list.len();
        cache.list.retain(|entry| entry.url != url);
        let changed = cache.list.len() != before;
        if changed {
            self.persist_cache(&key);
        }
        Ok(changed)
    }
}

pub trait CacheStorageThreadFactory {
    fn new() -> Self;
}

impl CacheStorageThreadFactory for CacheStorageThreadHandle {
    // Current memory-only implementation needs no tempdir or config dir.
    fn new() -> CacheStorageThreadHandle {
        let (generic_sender, generic_receiver) = generic_channel::channel().unwrap();
        let sender_clone = generic_sender.clone();
        thread::Builder::new()
            .name("CacheStorageThread".to_owned())
            .spawn(move || {
                let engine = MemCacheStorageEngine {
                    name_to_cache_map: Default::default(),
                    dirs: Default::default(),
                };
                let mut cache_storage_thread =
                    CacheStorageThread::new(sender_clone, generic_receiver, engine);
                cache_storage_thread.start();
            })
            .expect("Thread spawning failed");

        CacheStorageThreadHandle::new(generic_sender)
    }
}

struct CacheStorageThread<E: CacheStorageEngine> {
    receiver: GenericReceiver<CacheStorageThreadMessage>,
    // Note: a sender to self might be required later for the storage engine.
    _sender: GenericSender<CacheStorageThreadMessage>,
    engine: E,
}

impl<E> CacheStorageThread<E>
where
    E: CacheStorageEngine,
{
    pub fn new(
        _sender: GenericSender<CacheStorageThreadMessage>,
        receiver: GenericReceiver<CacheStorageThreadMessage>,
        engine: E,
    ) -> CacheStorageThread<E> {
        CacheStorageThread {
            _sender,
            receiver,
            engine,
        }
    }

    pub fn start(&mut self) {
        while let Ok(message) = self.receiver.recv() {
            match message {
                CacheStorageThreadMessage::HasCache {
                    cache_name,
                    callback,
                    proxy: _,
                    origin,
                } => {
                    let result = self.engine.has_cache(&origin, &cache_name);
                    if callback
                        .send(CacheStorageThreadResponse::HasCacheResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for HasCache message.");
                    }
                },
                CacheStorageThreadMessage::OpenCache {
                    cache_name,
                    callback,
                    proxy,
                    origin,
                } => {
                    let result = self
                        .engine
                        .open_cache(origin.clone(), cache_name.clone(), &proxy);
                    if callback
                        .send(CacheStorageThreadResponse::OpenCacheResult {
                            result: result.map_err(|e| format!("{:?}", e)),
                            cache_name,
                        })
                        .is_err()
                    {
                        error!("Failed to send response to script for OpenCache message.");
                    }
                },
                CacheStorageThreadMessage::Keys {
                    cache_name,
                    callback,
                    origin,
                } => {
                    let result = self.engine.keys(origin.clone(), &cache_name);
                    if callback
                        .send(CacheStorageThreadResponse::KeysResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for Keys message.");
                    }
                },
                CacheStorageThreadMessage::KeysCaches { callback, origin } => {
                    let result = self.engine.cache_names(origin.clone());
                    if callback
                        .send(CacheStorageThreadResponse::KeysCachesResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for KeysCaches message.");
                    }
                },
                CacheStorageThreadMessage::CacheNames { origin, callback } => {
                    let names = self.engine.cache_names(&origin);
                        .send(CacheStorageThreadResponse::CacheNames(names))
                        error!("Failed to send response to script for CacheNames message.");
                CacheStorageThreadMessage::DeleteCache {
                    cache_name,
                    callback,
                    proxy,
                    origin,
                } => {
                    let result = self
                        .engine
                        .delete_cache(origin.clone(), &cache_name, &proxy);
                    if callback
                        .send(CacheStorageThreadResponse::DeleteCacheResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for DeleteCache message.");
                    }
                },
                CacheStorageThreadMessage::PutEntry {
                    cache_name,
                    entry,
                    callback,
                    origin,
                } => {
                    let result = self
                        .engine
                        .put_entry(origin.clone(), &cache_name, entry);
                    if callback
                        .send(CacheStorageThreadResponse::PutEntryResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for PutEntry message.");
                    }
                },
                CacheStorageThreadMessage::MatchEntry {
                    cache_name,
                    url,
                    callback,
                    origin,
                } => {
                    let result = self
                        .engine
                        .match_entry(origin.clone(), &cache_name, &url);
                    if callback
                        .send(CacheStorageThreadResponse::MatchEntryResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for MatchEntry message.");
                    }
                },
                CacheStorageThreadMessage::MatchAnyCache {
                    url,
                    callback,
                    origin,
                } => {
                    let result = self.engine.match_entry_any(origin.clone(), &url);
                    if callback
                        .send(CacheStorageThreadResponse::MatchEntryResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for MatchAnyCache message.");
                    }
                },
                CacheStorageThreadMessage::DeleteEntry {
                    cache_name,
                    url,
                    callback,
                    origin,
                } => {
                    let result = self
                        .engine
                        .delete_entry(origin.clone(), &cache_name, &url);
                    if callback
                        .send(CacheStorageThreadResponse::DeleteEntryResult(
                            result.map_err(|e| format!("{:?}", e)),
                        ))
                        .is_err()
                    {
                        error!("Failed to send response to script for DeleteEntry message.");
                    }
                },
                CacheStorageThreadMessage::Exit(sender) => {
                    let _ = sender.send(());
                    break;
                },
            }
        }
    }
}
