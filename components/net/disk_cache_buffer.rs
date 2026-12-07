/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::io::{self, Write};

use serde::Serialize;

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
