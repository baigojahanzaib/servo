/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::atomic::{AtomicUsize, Ordering};

/// Remove this cache's contribution when all completed loads are dropped.
/// Taking the local counter makes repeated clear/discard/drop calls idempotent.
/// Other pipelines may concurrently change the global total, so never reset
/// the process-wide atomic directly.
pub(crate) fn release_completed_load_accounting(global: &AtomicUsize, local: &mut usize) {
    let released = std::mem::take(local);
    if released != 0 {
        global.fetch_sub(released, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod completed_load_accounting_tests {
    use super::*;

    #[test]
    fn reset_releases_only_own_contribution() {
        let global = AtomicUsize::new(300);
        let mut first = 100;
        let mut second = 200;
        release_completed_load_accounting(&global, &mut first);
        assert_eq!(first, 0);
        assert_eq!(global.load(Ordering::Relaxed), 200);
        release_completed_load_accounting(&global, &mut first);
        assert_eq!(global.load(Ordering::Relaxed), 200);
        release_completed_load_accounting(&global, &mut second);
        assert_eq!(second, 0);
        assert_eq!(global.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn repeated_reset_and_refill_do_not_accumulate_phantom_bytes() {
        let global = AtomicUsize::new(25);
        let mut local = 0;
        for _ in 0..1000 {
            local += 80;
            global.fetch_add(80, Ordering::Relaxed);
            release_completed_load_accounting(&global, &mut local);
            release_completed_load_accounting(&global, &mut local);
            assert_eq!(global.load(Ordering::Relaxed), 25);
        }
    }
}
