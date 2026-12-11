/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use log::error;
use malloc_size_of_derive::MallocSizeOf;
use net_traits::CachedCodeMetadata;
use rusqlite::{Row, params};
use sea_query::{ColumnDef, Expr, ExprTrait, Iden, OnConflict, Query, SqliteQueryBuilder, Table};
use sea_query_rusqlite::RusqliteBinder;
use servo_config::pref;
use servo_url::ServoUrl;
use tokio::sync::{RwLock as TokioRwLock, Semaphore};

use crate::disk_cache_buffer::{run_serialized_disk_write, serialize_bounded};
use crate::http_cache::{
    CacheEntry, CacheKey, CachedResource, HttpCacheAssignment, MemoryCacheLifecycle,
};

#[derive(MallocSizeOf)]
pub(crate) struct DiskCacheMetadata {
    key: CacheKey,
    /// The size of the serialization or the exact size from the cache metadata.
    size: usize,
}

impl From<&Row<'_>> for DiskCacheMetadata {
    fn from(row: &Row) -> Self {
        let s: String = row.get_unwrap("key");
        Self {
            key: CacheKey::from_url(ServoUrl::parse(&s).unwrap()),
            size: row.get_unwrap("size"),
        }
    }
}

/// The inner part of a `DiskCache`. This data structure stores the state of the cache, so if other
/// instances share the same underlying SQLite database, care must be taken to ensure consistency.
#[derive(MallocSizeOf)]
struct DiskCacheInner {
    entries: VecDeque<DiskCacheMetadata>,
    size: usize,
    #[ignore_malloc_size_of = "Find a better way"]
    db: rusqlite::Connection,
}

#[derive(MallocSizeOf)]
/// A struct representing the disk cache.
pub struct DiskCache {
    path: PathBuf,
    max_size: usize,
    /// Limit overlapping HTTP serialization and database-write allocations.
    #[ignore_malloc_size_of = "Small synchronization primitive"]
    http_write_gate: Arc<Semaphore>,
    // the non constant data. std::sync::Mutex (not tokio): all sqlite work
    // runs inside spawn_blocking so tokio network threads never stall on
    // disk I/O (sec-spec-eff-4 bug 1).
    #[ignore_malloc_size_of = "Arc<Mutex> has no MallocSizeOf; inner is small metadata"]
    inner: std::sync::Arc<std::sync::Mutex<DiskCacheInner>>,
}

/// Maximum byte budget for the persistent JS bytecode (`code_cache`) companion table (64 MiB).
const CODE_CACHE_MAX_SIZE: usize = 64 * 1024 * 1024;

/// Identifications for sea_query of the cache table.
enum DiskCacheTable {
    Table,
    Key,
    Data,
    Size,
    InsertionTimestamp,
}

// Mapping between Enum variant and its corresponding string value
impl Iden for DiskCacheTable {
    fn unquoted(&self) -> &str {
        match self {
            DiskCacheTable::Table => "disk_cache",
            DiskCacheTable::Key => "key",
            DiskCacheTable::Data => "data",
            DiskCacheTable::Size => "size",
            DiskCacheTable::InsertionTimestamp => "insertion_timestamp",
        }
    }
}

impl DiskCache {
    /// Try to create a new [`DiskCache`], returning `None` if this fails. This creates the SQLite
    /// table in the cache file if it does not exist and starts a database connection.
    pub(crate) fn new(cache_directory: PathBuf) -> Option<Arc<DiskCache>> {
        let disk_cache_path = cache_directory.join("cache.sqlite3");
        let Ok(max_disk_cache_size) = pref!(network_http_disk_cache_size).try_into() else {
            return None;
        };

        let Ok(database) = rusqlite::Connection::open(&disk_cache_path) else {
            error!("Could not open disk cache database");
            return None;
        };

            let Ok(db) = rusqlite::Connection::open(&disk_cache_path) else {
                error!("Could not open disk cache database");
                return (None, MemoryCacheLifecycle::empty());
            };

            let _ = db.execute("PRAGMA journal_mode = WAL;", ());
            let _ = db.execute("PRAGMA synchronous = NORMAL;", ());
            let _ = db.execute("PRAGMA temp_store = MEMORY;", ());
            let _ = db.execute("PRAGMA busy_timeout = 2000;", ());
            let query = Table::create()
                .table(DiskCacheTable::Table)
                .if_not_exists()
                .col(
                    ColumnDef::new(DiskCacheTable::Key)
                        .text()
                        .not_null()
                        .primary_key(),
                )
                .col(ColumnDef::new(DiskCacheTable::Data).blob().not_null())
                .col(ColumnDef::new(DiskCacheTable::Size).integer().not_null())
                .col(
                    ColumnDef::new(DiskCacheTable::InsertionTimestamp)
                        .integer()
                        .not_null(),
                )
                .build(SqliteQueryBuilder);
            if let Err(e) = db.execute(query.as_str(), ()) {
                error!("Could not create table. DB Error {:?}", e);
                return (None, MemoryCacheLifecycle::empty());
            }
            if let Err(e) = db.execute(
                "CREATE TABLE IF NOT EXISTS code_cache (
                    key TEXT PRIMARY KEY,
                    validator TEXT NOT NULL,
                    build_id BLOB NOT NULL,
                    stencil_xdr BLOB NOT NULL,
                    size INTEGER NOT NULL,
                    last_accessed INTEGER NOT NULL
                );",
                (),
            ) {
                error!("Could not create code_cache table. DB Error {:?}", e);
            }

            let (query, values) = Query::select()
                .columns([DiskCacheTable::Key, DiskCacheTable::Size])
                .from(DiskCacheTable::Table)
                .build_rusqlite(SqliteQueryBuilder);

            let (entries, size) = {
                let Ok(mut st) = db.prepare(query.as_str()) else {
                    error!("Could not get disk data");
                    return (None, MemoryCacheLifecycle::empty());
                };
                let entries = st
                    .query_map(&*values.as_params(), |row| Ok(DiskCacheMetadata::from(row)))
                    .unwrap()
                    .map(|entry| entry.unwrap())
                    .collect::<VecDeque<_>>();

                let size = entries.iter().map(|entry| entry.size).sum();
                (entries, size)
            };
            let inner = DiskCacheInner {
                entries,
                size,
                db,
                cache_assignment,
            };
            let disk_cache_data = std::sync::Arc::new(DiskCache {
                inner: std::sync::Arc::new(std::sync::Mutex::new(inner)),
                path: disk_cache_path,
                max_size: max_disk_cache_size,
                http_write_gate: Arc::new(Semaphore::new(1)),
            });

            (
                Some(disk_cache_data.clone()),
                MemoryCacheLifecycle {
                    disk_cache: Some(disk_cache_data),
                },
            )
            .col(ColumnDef::new(DiskCacheTable::Data).blob().not_null())
            .col(ColumnDef::new(DiskCacheTable::Size).integer().not_null())
            .col(
                ColumnDef::new(DiskCacheTable::InsertionTimestamp)
                    .integer()
                    .not_null(),
            )
            .build(SqliteQueryBuilder);
        if let Err(e) = database.execute(query.as_str(), ()) {
            error!("Could not create table. DB Error {:?}", e);
            return None;
        }

        let (query, values) = Query::select()
            .columns([DiskCacheTable::Key, DiskCacheTable::Size])
            .from(DiskCacheTable::Table)
            .build_rusqlite(SqliteQueryBuilder);

        let (entries, size) = {
            let Ok(mut st) = database.prepare(query.as_str()) else {
                error!("Could not get disk data");
                return None;
            };
            let entries = st
                .query_map(&*values.as_params(), |row| Ok(DiskCacheMetadata::from(row)))
                .unwrap()
                .map(|entry| entry.unwrap())
                .collect::<VecDeque<_>>();

            let size = entries.iter().map(|entry| entry.size).sum();
            (entries, size)
        };
        let inner = DiskCacheInner {
            entries,
            size,
            db: database,
        };
        Some(Arc::new(DiskCache {
            inner: TokioMutex::new(inner),
            path: disk_cache_path,
            max_size: max_disk_cache_size,
        }))
    }

    /// Restores a cache entry from the disk if it exists.
    /// Crash-safe: reading never deletes the entry (sec-spec-eff-4 bug 2);
    /// the key is promoted to the back of the LRU instead.
    #[servo_tracing::instrument(skip(self))]
    pub(crate) async fn get(&self, key: CacheKey) -> Option<Arc<TokioRwLock<Vec<CachedResource>>>> {
        let inner = self.inner.clone();
        let bytes = tokio::task::spawn_blocking(move || {
            let mut inner = inner.lock().unwrap();
            let (query, query_values) = Query::select()
                .columns([DiskCacheTable::Data])
                .from(DiskCacheTable::Table)
                .and_where(Expr::col(DiskCacheTable::Key).eq(key.as_ref()))
                .build_rusqlite(SqliteQueryBuilder);
            let mut st = inner.db.prepare(query.as_str()).ok()?;
            let data: Vec<u8> = st
                .query_one(&*query_values.as_params(), |row| Ok(row.get_unwrap("data")))
                .ok()?;
            drop(st);
            // LRU promotion: move the entry to the back so frequently read
            // entries survive eviction.
            if let Some(pos) = inner.entries.iter().position(|m| m.key == key) {
                if let Some(metadata) = inner.entries.remove(pos) {
                    inner.entries.push_back(metadata);
                }
            }
            Some(data)
        })
        .await
        .ok()??;
        let _span = profile_traits::trace_span!("deserialize cache request").entered();
        let Ok(value) = postcard::from_bytes(&bytes) else {
            error!("Could not deserialize cached resource");
            return None;
        };
        let deserialized_vec_cached_response = Arc::new(TokioRwLock::new(value));

        Some(deserialized_vec_cached_response)
    }

    /// Stores a [`CacheEntry`]` to disk.
    #[servo_tracing::instrument(skip(self))]
    /// Removes the disk row for `key`, if any. Used when a cache entry is
    /// invalidated (e.g. a POST naming it in Location/Content-Location) so
    /// the pre-update response cannot survive on disk and serve as fresh
    /// after a crash or restart.
    pub(crate) async fn delete(&self, key: &CacheKey) {
        let inner = self.inner.clone();
        let key_string = key.as_ref().to_string();
        tokio::task::spawn_blocking(move || {
            let mut inner = inner.lock().unwrap();
            delete_http_entry(&mut inner, &key_string);
        })
        .await
        .ok();
    }

    pub(crate) async fn store(&self, key: CacheKey, entry: CacheEntry) {
        let inner = self.inner.clone();
        let max_size = self.max_size;
        // Acquire before constructing the encoded blob. The worker owns the
        // permit through SQLite completion, including when its caller is canceled.
        let _ = run_serialized_disk_write(&self.http_write_gate, move || {
            let serialized = {
                // Never hold the SQLite mutex while waiting for a resource.
                let resources = entry.lock.blocking_read();
                let data_to_serialize: Vec<&CachedResource> = resources
                    .iter()
                    .filter(|cached_resource| cached_resource.is_done())
                    .collect();
                serialize_bounded(&*data_to_serialize, max_size / 4)
            };
            // Release the original shared response before entering SQLite.
            drop(entry);
            let data = match serialized {
                Ok(Some(data)) => data,
                Ok(None) => {
                    delete_http_entry(&mut inner.lock().unwrap(), key.as_ref());
                    return;
                },
                Err(error) => {
                    error!("Could not serialize cache entry: {error}");
                    return;
                },
            };

            let mut inner = inner.lock().unwrap();
            let data_size = data.len();
            let timestamp = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            let (query, params) = Query::insert()
                .into_table(DiskCacheTable::Table)
                .columns([
                    DiskCacheTable::Key,
                    DiskCacheTable::Data,
                    DiskCacheTable::Size,
                    DiskCacheTable::InsertionTimestamp,
                ])
                .on_conflict(
                    OnConflict::column(DiskCacheTable::Key)
                        .update_columns([
                            DiskCacheTable::Data,
                            DiskCacheTable::Size,
                            DiskCacheTable::InsertionTimestamp,
                        ])
                        .to_owned(),
                )
                .values_panic([
                    key.as_ref().into(),
                    data.into(),
                    (data_size as u32).into(),
                    timestamp.into(),
                ])
                .build_rusqlite(SqliteQueryBuilder);

            if let Err(e) = inner.db.execute(query.as_str(), &*params.as_params()) {
                error!("Could not insert cache data. Error {}", e);
                return;
            }
            // Incremental size accounting: an overwrite replaces the old
            // entry's bytes rather than adding a duplicate.
            if let Some(pos) = inner.entries.iter().position(|m| m.key == key) {
                if let Some(old) = inner.entries.remove(pos) {
                    inner.size = inner.size.saturating_sub(old.size);
                }
            }
            inner.entries.push_back(DiskCacheMetadata {
                key,
                size: data_size,
            });
            inner.size += data_size;
            evict_to_budget(&mut inner, max_size);
        })
        .await;
    }

    /// Deletes data from the cache until the size is <= max_size
    #[servo_tracing::instrument(skip(self))]
    async fn delete_until_cache_size(&self) {
        let inner = self.inner.clone();
        let max_size = self.max_size;
        tokio::task::spawn_blocking(move || {
            let mut inner = inner.lock().unwrap();
            evict_to_budget(&mut inner, max_size);
        })
        .await
        .ok();
    }

    /// Look up cached JS bytecode (`JS::Stencil` XDR) for `key` (normalized URL).
    /// Non-destructive on read; updates `last_accessed` for LRU eviction.
    /// If `http_validator_prefix` is `Some(prefix)` and the stored validator does not
    /// start with it (e.g. `ETag` changed), returns `None` immediately without transferring
    /// stale XDR bytes over IPC.
    pub(crate) async fn get_code_cache(
        &self,
        key: &str,
        http_validator_prefix: Option<&str>,
    ) -> Option<CachedCodeMetadata> {
        // Never persist or read script bytecode in ephemeral `--temporary-storage` mode.
        if servo_config::opts::get().temporary_storage {
            return None;
        }
        let inner = self.inner.clone();
        let key = key.to_owned();
        let prefix = http_validator_prefix.map(str::to_owned);
        tokio::task::spawn_blocking(move || {
            let inner = inner.lock().unwrap();
            if inner.cache_assignment != HttpCacheAssignment::Public {
                return None;
            }
            // Filter by `http_validator_prefix` inside SQLite so a stale ETag never
            // reads/copies a multi-MB `stencil_xdr` BLOB while holding the cache mutex.
            let (validator, build_id, data): (String, Vec<u8>, Vec<u8>) = {
                let mut st = inner
                    .db
                    .prepare(
                        "SELECT validator, build_id, stencil_xdr FROM code_cache
                         WHERE key = ?1 AND (?2 IS NULL OR SUBSTR(validator, 1, LENGTH(?2)) = ?2)",
                    )
                    .ok()?;
                st.query_row(params![&key, prefix.as_deref()], |row| {
                    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
                })
                .ok()?
            };

            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let _ = inner.db.execute(
                "UPDATE code_cache SET last_accessed = ?1 WHERE key = ?2",
                params![now, &key],
            );

            Some(CachedCodeMetadata {
                validator,
                build_id,
                data,
            })
        })
        .await
        .ok()
        .flatten()
    }

    /// Store serialized JS bytecode (`JS::Stencil` XDR) for `key` (normalized URL),
    /// enforcing the dedicated 64 MiB LRU cap on `code_cache`.
    pub(crate) async fn put_code_cache(
        &self,
        key: &str,
        validator: String,
        build_id: Vec<u8>,
        data: Vec<u8>,
    ) {
        if servo_config::opts::get().temporary_storage ||
            data.is_empty() ||
            data.len() > CODE_CACHE_MAX_SIZE
        {
            return;
        }
        let inner = self.inner.clone();
        let key = key.to_owned();
        let _ = tokio::task::spawn_blocking(move || {
            let inner = inner.lock().unwrap();
            if inner.cache_assignment != HttpCacheAssignment::Public {
                return;
            }
            let now = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_secs() as i64)
                .unwrap_or(0);
            let size = data.len() as i64;
            if let Err(e) = inner.db.execute(
                "INSERT OR REPLACE INTO code_cache (key, validator, build_id, stencil_xdr, size, last_accessed)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![&key, validator, build_id, data, size, now],
            ) {
                error!("Could not insert code_cache entry: {:?}", e);
                return;
            }

            // Enforce dedicated LRU cap on code_cache.
            let total: i64 = inner
                .db
                .query_row("SELECT COALESCE(SUM(size), 0) FROM code_cache", [], |row| {
                    row.get(0)
                })
                .unwrap_or(0);
            if total as usize > CODE_CACHE_MAX_SIZE {
                let mut remaining = total as usize;
                let mut to_delete: Vec<String> = Vec::new();
                if let Ok(mut st) = inner
                    .db
                    .prepare("SELECT key, size FROM code_cache ORDER BY last_accessed ASC")
                {
                    if let Ok(rows) = st.query_map([], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, i64>(1)?))
                    }) {
                        for row in rows.flatten() {
                            if remaining <= CODE_CACHE_MAX_SIZE {
                                break;
                            }
                            if row.0 == key {
                                continue;
                            }
                            remaining =
                                remaining.saturating_sub(usize::try_from(row.1).unwrap_or(0));
                            to_delete.push(row.0);
                        }
                    }
                }
                for old_key in to_delete {
                    let _ = inner
                        .db
                        .execute("DELETE FROM code_cache WHERE key = ?1", params![old_key]);
                }
            }
        })
        .await;
    }

    /// Delete cached JS bytecode for `key` (e.g. after corrupt XDR decode or mismatch).
    pub(crate) async fn delete_code_cache(&self, key: &str) {
        let inner = self.inner.clone();
        let key = key.to_owned();
        let _ = tokio::task::spawn_blocking(move || {
            let inner = inner.lock().unwrap();
            if inner.cache_assignment != HttpCacheAssignment::Public {
                return;
            }
            let _ = inner
                .db
                .execute("DELETE FROM code_cache WHERE key = ?1", params![&key]);
        })
        .await;
    }

    /// Queries the current disk cache size from the sql database.
    #[servo_tracing::instrument(skip(self))]
    fn get_disk_cache_total_size(&self, conn: &rusqlite::Connection) -> Option<usize> {
        let (size, size_values) = Query::select()
            .expr(Expr::col(DiskCacheTable::Size).sum())
            .from(DiskCacheTable::Table)
            .build_rusqlite(SqliteQueryBuilder);
        let Ok(mut st) = conn.prepare(size.as_str()) else {
            return None;
        };

        // According to the sqlite documentation we will return NULL on an empty table.
        let query_result =
            st.query_one(&*size_values.as_params(), |row| Ok(row.get(0).unwrap_or(0)));
        if let Err(query_result) = query_result {
            error!("Could nto get new sum size {}", query_result);
            None
        } else {
            query_result.ok()
        }
    }

    /// Clears the disk cache.
    /// Should only be called in sync context and will panic.
    #[servo_tracing::instrument(skip(self))]
    pub(crate) fn clear(&self) {
        let mut inner = self.inner.lock().unwrap();
        let (query, params) = Query::delete()
            .from_table(DiskCacheTable::Table)
            .build_rusqlite(SqliteQueryBuilder);
        if inner
            .db
            .execute(query.as_str(), &*params.as_params())
            .is_err()
        {
            error!("Could not clear disk cache");
        }
        let _ = inner.db.execute("DELETE FROM code_cache", ());
        inner.entries.clear();
        inner.size = 0;
    }

    #[cfg(feature = "test-util")]
    pub fn keys_in_database(&self) -> Vec<CacheKey> {
        use url::Url;

        let (query, params) = Query::select()
            .columns([DiskCacheTable::Key])
            .from(DiskCacheTable::Table)
            .build_rusqlite(SqliteQueryBuilder);
        let inner = self.inner.blocking_lock();
        let mut statement = inner.db.prepare(query.as_str()).unwrap();
        statement
            .query_map(&*params.as_params(), |row| Ok(row.get_unwrap("key")))
            .unwrap()
            .flatten()
            .flat_map(|string: String| Url::parse(&string))
            .map(|url| CacheKey::from_url(ServoUrl::from_url(url)))
            .collect()
    }
}

/// Remove the row and matching in-memory metadata under the same SQLite
/// mutex. Called only from a blocking worker.
fn delete_http_entry(inner: &mut DiskCacheInner, key: &str) {
    if let Err(error) = inner.db.execute(
        "DELETE FROM disk_cache WHERE key = ?",
        rusqlite::params![key],
    ) {
        error!("Could not delete disk cache entry: {error}");
        return;
    }
    if let Some(pos) = inner.entries.iter().position(|m| m.key.as_ref() == key) &&
        let Some(old) = inner.entries.remove(pos)
    {
        inner.size = inner.size.saturating_sub(old.size);
    }
}

/// True-LRU eviction (sec-spec-eff-4 bug 3): evict oldest-first (pop_front)
/// until the cache is within budget; terminates immediately when the index
/// is empty instead of spinning.
fn evict_to_budget(inner: &mut DiskCacheInner, max_size: usize) {
    let mut keys_to_delete = vec![];
    while inner.size > max_size {
        let Some(metadata) = inner.entries.pop_front() else {
            break;
        };
        inner.size = inner.size.saturating_sub(metadata.size);
        keys_to_delete.push(metadata.key);
    }
    if keys_to_delete.is_empty() {
        return;
    }
    let keys_ref = keys_to_delete.iter().map(|key| key.as_ref());
    let (query, values) = Query::delete()
        .from_table(DiskCacheTable::Table)
        .and_where(Expr::col(DiskCacheTable::Key).is_in(keys_ref))
        .build_rusqlite(SqliteQueryBuilder);
    if inner
        .db
        .execute(query.as_str(), &*values.as_params())
        .is_err()
    {
        error!("Could not delete old disk cache entries");
    }
    // Keep code_cache clean of evicted disk_cache keys.
    for key in &keys_to_delete {
        let _ = inner
            .db
            .execute("DELETE FROM code_cache WHERE key = ?1", params![key.as_ref()]);
    }
}
