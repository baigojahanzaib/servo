/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use net_traits::response::ResponseBody;

/// Minimum weight charged per retained HTTP response variant.
pub(crate) const HTTP_CACHE_ENTRY_OVERHEAD: u64 = 2048;
const UNKNOWN_LENGTH_ESTIMATE: u64 = 256 * 1024;

/// Initial charge for a response variant. Completed bodies already have a
/// stable decoded allocation; wire Content-Length can be misleading after
/// decompression or for chunked responses. In-flight bodies retain a
/// conservative estimate until a future atomic reweighting operation.
pub(crate) fn response_admission_weight(
    declared_length: Option<u64>,
    body: Option<&ResponseBody>,
) -> u64 {
    let estimate = declared_length.unwrap_or(UNKNOWN_LENGTH_ESTIMATE);
    let bytes = match body {
        Some(ResponseBody::Done(bytes)) => bytes.capacity() as u64,
        Some(ResponseBody::Receiving(bytes)) => estimate.max(bytes.capacity() as u64),
        Some(ResponseBody::Empty) | None => estimate,
    };
    HTTP_CACHE_ENTRY_OVERHEAD.saturating_add(bytes)
}

/// Quick Cache expects an item-count estimate, not a byte count.
/// Use the minimum per-entry charge to obtain a conservative estimate of
/// how many entries could fit in the configured byte budget. Keep it nonzero
/// for tiny budgets; the byte weighter still controls actual admission.
pub(crate) fn estimated_http_cache_items(byte_budget: u64) -> usize {
    usize::try_from(byte_budget / HTTP_CACHE_ENTRY_OVERHEAD)
        .unwrap_or(usize::MAX / 2)
        .max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn completed_decoded_allocation_overrides_wire_length() {
        let mut decoded = Vec::with_capacity(4096);
        decoded.extend_from_slice(&[1, 2, 3]);
        let expected = decoded.capacity() as u64 + HTTP_CACHE_ENTRY_OVERHEAD;
        let body = ResponseBody::Done(decoded);
        assert_eq!(response_admission_weight(Some(128), Some(&body)), expected);
        assert_eq!(response_admission_weight(None, Some(&body)), expected);
    }

    #[test]
    fn receiving_body_uses_maximum_of_current_capacity_and_estimate() {
        let body = ResponseBody::Receiving(vec![0; 8192]);
        let capacity = match &body {
            ResponseBody::Receiving(bytes) => bytes.capacity() as u64,
            _ => unreachable!(),
        };
        assert_eq!(response_admission_weight(Some(12), Some(&body)),
                   HTTP_CACHE_ENTRY_OVERHEAD + capacity);
        assert_eq!(response_admission_weight(Some(1024 * 1024), Some(&body)),
                   HTTP_CACHE_ENTRY_OVERHEAD + 1024 * 1024);
    }

    #[test]
    fn empty_completed_and_unavailable_bodies_are_distinct() {
        let empty = ResponseBody::Done(Vec::new());
        assert_eq!(response_admission_weight(None, Some(&empty)), HTTP_CACHE_ENTRY_OVERHEAD);
        assert_eq!(response_admission_weight(None, None),
                   HTTP_CACHE_ENTRY_OVERHEAD + UNKNOWN_LENGTH_ESTIMATE);
        assert_eq!(response_admission_weight(Some(100), Some(&ResponseBody::Empty)),
                   HTTP_CACHE_ENTRY_OVERHEAD + 100);
        assert_eq!(response_admission_weight(Some(u64::MAX), None), u64::MAX);
    }

    #[test]
    fn default_byte_budget_is_not_an_item_count() {
        assert_eq!(estimated_http_cache_items(64 * 1024 * 1024), 32_768);
    }

    #[test]
    fn estimation_scales_with_the_byte_budget() {
        assert_eq!(estimated_http_cache_items(8 * 1024), 4);
        assert_eq!(estimated_http_cache_items(128 * 1024 * 1024), 65_536);
    }

    #[test]
    fn tiny_budgets_keep_constructor_estimate_nonzero() {
        for bytes in [0, 1, 2047, 2048, 4095] {
            assert_eq!(estimated_http_cache_items(bytes), 1);
        }
    }
}
