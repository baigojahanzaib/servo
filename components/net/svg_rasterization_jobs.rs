/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use malloc_size_of_derive::MallocSizeOf;
use net_traits::image_cache::PendingImageId;
use rustc_hash::FxHashMap;
use webrender_api::units::DeviceIntSize;

/// Ticketed SVG rasterization jobs. A late worker or queued key assignment
/// must match the exact current job, not merely its image ID and size.
#[derive(Debug, Default, MallocSizeOf)]
pub(crate) struct SvgRasterizationTaskStore {
    in_flight: FxHashMap<(PendingImageId, DeviceIntSize), u64>,
    next_ticket: u64,
}

impl SvgRasterizationTaskStore {
    #[cfg(any(test, feature = "test-util"))]
    pub(crate) fn len(&self) -> usize {
        self.in_flight.len()
    }

    pub(crate) fn start(&mut self, id: PendingImageId, size: DeviceIntSize) -> Option<u64> {
        if self.in_flight.contains_key(&(id, size)) {
            return None;
        }
        self.next_ticket = self.next_ticket.checked_add(1).expect("SVG rasterization ticket exhausted");
        self.in_flight.insert((id, size), self.next_ticket);
        Some(self.next_ticket)
    }

    pub(crate) fn is_current(&self, id: PendingImageId, size: DeviceIntSize, ticket: u64) -> bool {
        self.in_flight.get(&(id, size)) == Some(&ticket)
    }

    pub(crate) fn cancel(&mut self, id: PendingImageId, size: DeviceIntSize) {
        self.in_flight.remove(&(id, size));
    }

    pub(crate) fn remove_all_for_id(&mut self, id: PendingImageId) {
        self.in_flight.retain(|(candidate, _), _| *candidate != id);
    }

    pub(crate) fn clear(&mut self) {
        // Do not reuse tickets after cache reset.
        self.in_flight = Default::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn svg_job_lifetime_canceled_ticket_cannot_match_replacement() {
        let mut jobs = SvgRasterizationTaskStore::default();
        let id = PendingImageId(1);
        let size = DeviceIntSize::new(100, 100);
        let old = jobs.start(id, size).unwrap();
        assert_eq!(jobs.start(id, size), None);
        jobs.cancel(id, size);
        let replacement = jobs.start(id, size).unwrap();
        assert_ne!(old, replacement);
        assert!(!jobs.is_current(id, size, old));
        assert!(jobs.is_current(id, size, replacement));
        assert_eq!(jobs.len(), 1);
    }

    #[test]
    fn svg_job_lifetime_source_retirement_and_clear_preserve_identity() {
        let mut jobs = SvgRasterizationTaskStore::default();
        let first = PendingImageId(1);
        let second = PendingImageId(2);
        let small = DeviceIntSize::new(32, 32);
        let large = DeviceIntSize::new(64, 64);
        let a = jobs.start(first, small).unwrap();
        let b = jobs.start(first, large).unwrap();
        let c = jobs.start(second, small).unwrap();
        jobs.remove_all_for_id(first);
        assert!(!jobs.is_current(first, small, a));
        assert!(!jobs.is_current(first, large, b));
        assert!(jobs.is_current(second, small, c));
        assert_eq!(jobs.len(), 1);
        jobs.clear();
        let restarted = jobs.start(second, small).unwrap();
        assert_ne!(restarted, c);
        assert!(!jobs.is_current(second, small, c));
        assert!(jobs.is_current(second, small, restarted));
    }
}
