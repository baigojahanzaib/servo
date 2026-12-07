/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::io::{self, Write};
use std::sync::Arc;

use tokio::sync::Semaphore;

use serde::Serialize;

/// Admit only one HTTP cache write job per cache before scheduling the
/// blocking worker. The owned permit lives in the worker, not the awaiting
/// future: cancellation cannot release it while serialization/SQL is active.
pub(crate) async fn run_serialized_disk_write<R: Send + 'static>(
    gate: &Arc<Semaphore>,
    job: impl FnOnce() -> R + Send + 'static,
) -> Option<R> {
    let permit = gate.clone().acquire_owned().await.ok()?;
    tokio::task::spawn_blocking(move || {
        let _permit = permit;
        job()
    })
    .await
    .ok()
}

/// Serialize a disk-cache value without first allocating its entire encoded
/// representation. An oversized value is an ordinary cache-admission miss.
pub(crate) fn serialize_bounded<T: Serialize + ?Sized>(
    value: &T,
    limit: usize,
) -> Result<Option<Vec<u8>>, postcard::Error> {
    let mut output = BoundedBuffer {
        bytes: Vec::new(),
        limit,
        exceeded: false,
    };
    let result = postcard::to_io(value, &mut output).map(|_| ());
    match result {
        Ok(()) => Ok(Some(output.bytes)),
        Err(_) if output.exceeded => Ok(None),
        Err(error) => Err(error),
    }
}

struct BoundedBuffer {
    bytes: Vec<u8>,
    limit: usize,
    exceeded: bool,
}

impl Write for BoundedBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if buf.len() > self.limit - self.bytes.len() {
            self.exceeded = true;
            return Err(io::Error::other("disk cache serialization limit exceeded"));
        }
        let needed = self.bytes.len() + buf.len();
        if needed > self.bytes.capacity() {
            // Grow geometrically without requesting capacity past the limit.
            // The allocator may still round up its physical allocation.
            let target = self.bytes.capacity().saturating_mul(2).max(needed).min(self.limit);
            self.bytes
                .try_reserve_exact(target - self.bytes.len())
                .map_err(io::Error::other)?;
        }
        self.bytes.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn canceled_waiter_does_not_release_running_write_permit() {
        use std::sync::mpsc;
        use std::time::Duration;

        let gate = Arc::new(Semaphore::new(1));
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let (release_tx, release_rx) = mpsc::channel();
        let first_gate = gate.clone();
        let first = tokio::spawn(async move {
            run_serialized_disk_write(&first_gate, move || {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
            }).await
        });
        started_rx.await.unwrap();
        first.abort();
        assert!(first.await.unwrap_err().is_cancelled());
        assert_eq!(gate.available_permits(), 0);
        assert!(gate.clone().try_acquire_owned().is_err());

        release_tx.send(()).unwrap();
        // The second job can run only after the canceled task's worker exits.
        assert_eq!(run_serialized_disk_write(&gate, || 42).await, Some(42));
        assert_eq!(gate.available_permits(), 1);
    }

    #[tokio::test]
    async fn closed_gate_does_not_start_worker() {
        let gate = Arc::new(Semaphore::new(1));
        gate.close();
        let ran = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let worker_ran = ran.clone();
        let result = run_serialized_disk_write(&gate, move || {
            worker_ran.store(true, std::sync::atomic::Ordering::SeqCst);
        }).await;
        assert_eq!(result, None::<()>);
        assert!(!ran.load(std::sync::atomic::Ordering::SeqCst));
    }

    #[test]
    fn exact_limit_matches_existing_disk_format() {
        let value = vec![vec![1u8, 127, 255], vec![3; 1024]];
        let expected = postcard::to_stdvec(&value).unwrap();
        let result = serialize_bounded(&value, expected.len()).unwrap().unwrap();
        assert_eq!(result, expected);
        let decoded: Vec<Vec<u8>> = postcard::from_bytes(&result).unwrap();
        assert_eq!(decoded, value);
        assert!(serialize_bounded(&value, expected.len() - 1).unwrap().is_none());
    }

    #[test]
    fn large_entries_bypass_and_empty_output_is_valid() {
        let value = vec![42u8; 1024 * 1024];
        assert!(serialize_bounded(&value, 4096).unwrap().is_none());
        assert!(serialize_bounded(&42u8, 0).unwrap().is_none());
        assert_eq!(serialize_bounded(&(), 0).unwrap(), Some(Vec::new()));
    }

    #[test]
    fn rejected_write_never_appends_the_overflow() {
        let mut writer = BoundedBuffer { bytes: Vec::new(), limit: 16, exceeded: false };
        writer.write_all(&[1; 12]).unwrap();
        assert!(writer.write_all(&[2; 5]).is_err());
        assert!(writer.exceeded);
        assert_eq!(writer.bytes, vec![1; 12]);
    }

    #[test]
    fn serialization_errors_are_not_mislabeled_as_oversized_values() {
        struct Invalid;
        impl Serialize for Invalid {
            fn serialize<S: serde::Serializer>(&self, _serializer: S) -> Result<S::Ok, S::Error> {
                Err(serde::ser::Error::custom("test error"))
            }
        }
        assert!(serialize_bounded(&Invalid, 100).is_err());
    }
}
