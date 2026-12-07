/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

/// Minimum weight charged for an HTTP cache entry, even when its body is empty.
pub(crate) const HTTP_CACHE_ENTRY_OVERHEAD: u64 = 2048;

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
