/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cmp::PartialEq;
use std::fmt;
use std::time::Instant;

use embedder_traits::ViewportDetails;
use log::debug;
use rustc_hash::FxHashSet;
use servo_base::id::{BrowsingContextId, HistoryStateId, PipelineId, WebViewId};
use servo_constellation_traits::LoadData;
use servo_url::ServoUrl;

use crate::browsingcontext::NewBrowsingContextInfo;

/// Represents the joint session history
/// <https://html.spec.whatwg.org/multipage/#joint-session-history>
#[derive(Debug)]
pub struct JointSessionHistory {
    /// Diffs used to traverse to past entries. Oldest entries are at the back,
    /// the most recent entries are at the front.
    pub past: Vec<SessionHistoryDiff>,

    /// Diffs used to traverse to future entries. Oldest entries are at the back,
    /// the most recent entries are at the front.
    pub future: Vec<SessionHistoryDiff>,
}

impl JointSessionHistory {
    pub fn new() -> JointSessionHistory {
        JointSessionHistory {
            past: Vec::new(),
            future: Vec::new(),
        }
    }

    pub fn history_length(&self) -> usize {
        self.past.len() + 1 + self.future.len()
    }

    pub fn push_diff(&mut self, diff: SessionHistoryDiff) -> Vec<SessionHistoryDiff> {
        debug!("pushing a past entry; removing future");
        self.past.push(diff);
        std::mem::take(&mut self.future)
    }

    pub fn replace_reloader(&mut self, old_reloader: NeedsToReload, new_reloader: NeedsToReload) {
        for diff in self.past.iter_mut().chain(self.future.iter_mut()) {
            diff.replace_reloader(&old_reloader, &new_reloader);
        }
    }

    pub fn replace_history_state(
        &mut self,
        pipeline_id: PipelineId,
        history_state_id: HistoryStateId,
        url: ServoUrl,
    ) {
        if let Some(SessionHistoryDiff::Pipeline {
            new_history_state_id,
            new_url,
            ..
        }) = self.past.iter_mut().find(|diff| match diff {
            SessionHistoryDiff::Pipeline {
                pipeline_reloader: NeedsToReload::No(id),
                ..
            } => pipeline_id == *id,
            _ => false,
        }) {
            *new_history_state_id = history_state_id;
            *new_url = url.clone();
        }

        if let Some(SessionHistoryDiff::Pipeline {
            old_history_state_id,
            old_url,
            ..
        }) = self.future.iter_mut().find(|diff| match diff {
            SessionHistoryDiff::Pipeline {
                pipeline_reloader: NeedsToReload::No(id),
                ..
            } => pipeline_id == *id,
            _ => false,
        }) {
            *old_history_state_id = Some(history_state_id);
            *old_url = url;
        }
    }

    pub fn remove_entries_for_browsing_context(&mut self, context_id: BrowsingContextId) {
        debug!("{}: Removing entries for browsing context", context_id);
        self.past.retain(|diff| match diff {
            SessionHistoryDiff::BrowsingContext {
                browsing_context_id,
                ..
            } => *browsing_context_id != context_id,
            _ => true,
        });
        self.future.retain(|diff| match diff {
            SessionHistoryDiff::BrowsingContext {
                browsing_context_id,
                ..
            } => *browsing_context_id != context_id,
            _ => true,
        });
    }

    /// Return all unique alive BFCache `PipelineId`s in `past` and `future`.
    pub fn alive_bfcache_pipelines(&self) -> Vec<PipelineId> {
        let mut seen = FxHashSet::default();
        let mut result = Vec::new();
        for id in self
            .past
            .iter()
            .rev()
            .filter_map(SessionHistoryDiff::alive_old_pipeline)
            .chain(
                self.future
                    .iter()
                    .rev()
                    .filter_map(SessionHistoryDiff::alive_new_pipeline),
            )
        {
            if seen.insert(id) {
                result.push(id);
            }
        }
        result
    }

    /// Return unique alive BFCache `PipelineId`s belonging to `top_level_browsing_context_id`
    /// (excluding child iframe sub-pipelines so iframes are not double-counted against the
    /// global cross-tab BFCache cap).
    pub fn alive_top_level_bfcache_pipelines(
        &self,
        top_level_browsing_context_id: BrowsingContextId,
    ) -> Vec<PipelineId> {
        let mut seen = FxHashSet::default();
        let mut result = Vec::new();
        for diff in self.past.iter().rev() {
            if let SessionHistoryDiff::BrowsingContext {
                browsing_context_id,
                old_reloader: NeedsToReload::No(id),
                ..
            } = diff
            {
                if *browsing_context_id == top_level_browsing_context_id && seen.insert(*id) {
                    result.push(*id);
                }
            }
        }
        for diff in self.future.iter().rev() {
            if let SessionHistoryDiff::BrowsingContext {
                browsing_context_id,
                new_reloader: NeedsToReload::No(id),
                ..
            } = diff
            {
                if *browsing_context_id == top_level_browsing_context_id && seen.insert(*id) {
                    result.push(*id);
                }
            }
        }
        result
    }

    /// Compute the BFCache pipelines to evict under a **combined** `past + future` budget of
    /// `max_total` entries, plus any pipelines for which `is_expired(id)` returns `true`.
    ///
    /// Retention priority among non-expired entries:
    /// 1. Up to `min(future_alive, 1)` most-recent future entry (when `max_total > 0`),
    /// 2. Most-recent `past` entries up to the remaining budget,
    /// 3. Any remaining unused budget goes to additional most-recent `future` entries.
    pub fn pipelines_to_evict_for_budget(
        &self,
        max_total: usize,
        is_expired: impl Fn(PipelineId) -> bool,
    ) -> Vec<PipelineId> {
        let mut seen = FxHashSet::default();
        let mut expired = Vec::new();
        let mut past_alive = Vec::new();
        let mut future_alive = Vec::new();

        for id in self
            .past
            .iter()
            .rev()
            .filter_map(SessionHistoryDiff::alive_old_pipeline)
        {
            if !seen.insert(id) {
                continue;
            }
            if is_expired(id) {
                expired.push(id);
            } else {
                past_alive.push(id);
            }
        }

        for id in self
            .future
            .iter()
            .rev()
            .filter_map(SessionHistoryDiff::alive_new_pipeline)
        {
            if !seen.insert(id) {
                continue;
            }
            if is_expired(id) {
                expired.push(id);
            } else {
                future_alive.push(id);
            }
        }

        let reserved_future = future_alive.len().min(1).min(max_total);
        let kept_past = past_alive
            .len()
            .min(max_total.saturating_sub(reserved_future));
        let kept_future = future_alive
            .len()
            .min(max_total.saturating_sub(kept_past));

        expired
            .into_iter()
            .chain(past_alive.into_iter().skip(kept_past))
            .chain(future_alive.into_iter().skip(kept_future))
            .collect()
    }
}

/// Select the oldest-suspended `(WebViewId, PipelineId)` entries to evict so that total
/// global suspended top-level BFCache pipelines across all `WebView`s stays `<= global_max`.
pub fn select_global_bfcache_evictions(
    entries: &[(WebViewId, PipelineId, Instant)],
    global_max: usize,
) -> Vec<(WebViewId, PipelineId)> {
    if entries.len() <= global_max {
        return Vec::new();
    }
    let excess = entries.len() - global_max;
    let mut sorted = entries.to_vec();
    sorted.sort_by_key(|&(_, _, suspended_at)| suspended_at);
    sorted
        .into_iter()
        .take(excess)
        .map(|(webview_id, pipeline_id, _)| (webview_id, pipeline_id))
        .collect()
}

/// Represents a pending change in a session history, that will be applied
/// once the new pipeline has loaded and completed initial layout / paint.
#[derive(Debug)]
pub struct SessionHistoryChange {
    /// The browsing context to change.
    pub browsing_context_id: BrowsingContextId,

    /// The top-level browsing context ancestor.
    pub webview_id: WebViewId,

    /// The pipeline for the document being loaded.
    pub new_pipeline_id: PipelineId,

    /// The old pipeline that the new pipeline should replace.
    pub replace: Option<NeedsToReload>,

    /// Holds data for not-yet constructed browsing contexts that are not
    /// easily available when they need to be constructed.
    pub new_browsing_context_info: Option<NewBrowsingContextInfo>,

    /// The size and hidpi scale factor of the viewport for the browsing context.
    pub viewport_details: ViewportDetails,
}

/// Represents a pipeline or discarded pipeline in a history entry.
// FIXME: https://github.com/servo/servo/issues/34591
#[expect(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum NeedsToReload {
    /// Represents a pipeline that has not been discarded
    No(PipelineId),
    /// Represents a pipeline that has been discarded and must be reloaded with the given `LoadData`
    /// if ever traversed to.
    Yes(PipelineId, LoadData),
}

impl fmt::Display for NeedsToReload {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        match *self {
            NeedsToReload::No(pipeline_id) => write!(fmt, "Alive({})", pipeline_id),
            NeedsToReload::Yes(pipeline_id, ..) => write!(fmt, "Dead({})", pipeline_id),
        }
    }
}

impl NeedsToReload {
    pub fn alive_pipeline_id(&self) -> Option<PipelineId> {
        match *self {
            NeedsToReload::No(pipeline_id) => Some(pipeline_id),
            NeedsToReload::Yes(..) => None,
        }
    }
}

// Custom `PartialEq` that only compares the `PipelineId`s of the same variants while ignoring `LoadData`
impl PartialEq for NeedsToReload {
    fn eq(&self, other: &NeedsToReload) -> bool {
        match *self {
            NeedsToReload::No(pipeline_id) => match *other {
                NeedsToReload::No(other_pipeline_id) => pipeline_id == other_pipeline_id,
                _ => false,
            },
            NeedsToReload::Yes(pipeline_id, _) => match *other {
                NeedsToReload::Yes(other_pipeline_id, _) => pipeline_id == other_pipeline_id,
                _ => false,
            },
        }
    }
}

/// Represents a the difference between two adjacent session history entries.
// FIXME: https://github.com/servo/servo/issues/34591
#[expect(clippy::large_enum_variant)]
#[derive(Debug)]
pub enum SessionHistoryDiff {
    /// Represents a diff where the active pipeline of an entry changed.
    BrowsingContext {
        /// The browsing context whose pipeline changed
        browsing_context_id: BrowsingContextId,
        /// The previous pipeline (used when traversing into the past)
        old_reloader: NeedsToReload,
        /// The next pipeline (used when traversing into the future)
        new_reloader: NeedsToReload,
    },
    /// Represents a diff where the active state of a pipeline changed.
    Pipeline {
        /// The pipeline whose history state changed.
        pipeline_reloader: NeedsToReload,
        /// The old history state id.
        old_history_state_id: Option<HistoryStateId>,
        /// The old url
        old_url: ServoUrl,
        /// The new history state id.
        new_history_state_id: HistoryStateId,
        /// The new url
        new_url: ServoUrl,
    },
    Hash {
        pipeline_reloader: NeedsToReload,
        old_url: ServoUrl,
        new_url: ServoUrl,
    },
}

impl SessionHistoryDiff {
    /// Returns the old pipeline id if that pipeline is still alive, otherwise returns `None`
    pub fn alive_old_pipeline(&self) -> Option<PipelineId> {
        match *self {
            SessionHistoryDiff::BrowsingContext {
                ref old_reloader, ..
            } => match *old_reloader {
                NeedsToReload::No(pipeline_id) => Some(pipeline_id),
                NeedsToReload::Yes(..) => None,
            },
            _ => None,
        }
    }

    /// Returns the new pipeline id if that pipeline is still alive, otherwise returns `None`
    pub fn alive_new_pipeline(&self) -> Option<PipelineId> {
        match *self {
            SessionHistoryDiff::BrowsingContext {
                ref new_reloader, ..
            } => match *new_reloader {
                NeedsToReload::No(pipeline_id) => Some(pipeline_id),
                NeedsToReload::Yes(..) => None,
            },
            _ => None,
        }
    }

    /// Replaces all occurances of the replaced pipeline with a new pipeline
    pub fn replace_reloader(
        &mut self,
        replaced_reloader: &NeedsToReload,
        reloader: &NeedsToReload,
    ) {
        match *self {
            SessionHistoryDiff::BrowsingContext {
                ref mut old_reloader,
                ref mut new_reloader,
                ..
            } => {
                if *old_reloader == *replaced_reloader {
                    *old_reloader = reloader.clone();
                }
                if *new_reloader == *replaced_reloader {
                    *new_reloader = reloader.clone();
                }
            },
            SessionHistoryDiff::Pipeline {
                ref mut pipeline_reloader,
                ..
            } => {
                if *pipeline_reloader == *replaced_reloader {
                    *pipeline_reloader = reloader.clone();
                }
            },
            SessionHistoryDiff::Hash {
                ref mut pipeline_reloader,
                ..
            } => {
                if *pipeline_reloader == *replaced_reloader {
                    *pipeline_reloader = reloader.clone();
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use servo_base::id::{
        BrowsingContextId, PainterId, PipelineId, PipelineNamespace, PipelineNamespaceId, WebViewId,
    };
    use servo_constellation_traits::LoadData;
    use servo_url::ServoUrl;

    use super::{
        JointSessionHistory, NeedsToReload, SessionHistoryDiff, select_global_bfcache_evictions,
    };

    fn init_namespace() {
        PipelineNamespace::install(PipelineNamespaceId(1));
    }

    fn dummy_load_data(url: &str) -> LoadData {
        LoadData::new_for_new_unrelated_webview(ServoUrl::parse(url).unwrap())
    }

    fn push_navigation(
        history: &mut JointSessionHistory,
        bc_id: BrowsingContextId,
        old_id: PipelineId,
        new_id: PipelineId,
    ) {
        history.push_diff(SessionHistoryDiff::BrowsingContext {
            browsing_context_id: bc_id,
            old_reloader: NeedsToReload::No(old_id),
            new_reloader: NeedsToReload::No(new_id),
        });
    }

    fn apply_evictions(history: &mut JointSessionHistory, evicted: Vec<PipelineId>) {
        for id in evicted {
            history.replace_reloader(
                NeedsToReload::No(id),
                NeedsToReload::Yes(id, dummy_load_data("https://example.com/reloaded")),
            );
        }
    }

    #[test]
    fn combined_cap_10_navigations_preserves_history_and_reloads_evicted() {
        init_namespace();
        let bc_id = BrowsingContextId::new();
        let mut history = JointSessionHistory::new();
        let pipelines: Vec<PipelineId> = (0..10).map(|_| PipelineId::new()).collect();

        // Navigate 10 times (9 diffs in `past` + 1 active = history_length 10).
        for i in 0..9 {
            push_navigation(&mut history, bc_id, pipelines[i], pipelines[i + 1]);
            let evicted = history.pipelines_to_evict_for_budget(3, |_| false);
            apply_evictions(&mut history, evicted);
        }

        assert_eq!(history.history_length(), 10);
        let alive = history.alive_bfcache_pipelines();
        assert_eq!(alive.len(), 3, "expected exactly 3 alive BFCache entries");
        // Most recent 3 past pipelines (indices 6, 7, 8) stay alive; older ones (0..=5) are NeedsToReload::Yes.
        assert!(alive.contains(&pipelines[8]));
        assert!(alive.contains(&pipelines[7]));
        assert!(alive.contains(&pipelines[6]));
        for old_id in &pipelines[0..=5] {
            assert!(!alive.contains(old_id));
        }

        // Traversing back 6 steps (to entry #4 / pipelines[3]) hits NeedsToReload::Yes.
        let mut target_reloader = None;
        for _ in 0..6 {
            let diff = history.past.pop().unwrap();
            if let SessionHistoryDiff::BrowsingContext {
                ref old_reloader, ..
            } = diff
            {
                target_reloader = Some(old_reloader.clone());
            }
            history.future.push(diff);
        }
        assert!(
            matches!(target_reloader, Some(NeedsToReload::Yes(id, _)) if id == pipelines[3]),
            "entry #4 must reload cleanly via NeedsToReload::Yes"
        );
    }

    #[test]
    fn combined_cap_splits_past_and_future_and_reuses_unused_budget() {
        init_namespace();
        let bc_id = BrowsingContextId::new();
        let mut history = JointSessionHistory::new();
        let p: Vec<PipelineId> = (0..11).map(|_| PipelineId::new()).collect();

        // 5 past + 5 future, all alive initially.
        for i in 0..5 {
            history.past.push(SessionHistoryDiff::BrowsingContext {
                browsing_context_id: bc_id,
                old_reloader: NeedsToReload::No(p[i]),
                new_reloader: NeedsToReload::No(p[i + 1]),
            });
        }
        // Future has oldest at front, most recent at back (matches Constellation::trim_history).
        for i in (5..10).rev() {
            history.future.push(SessionHistoryDiff::BrowsingContext {
                browsing_context_id: bc_id,
                old_reloader: NeedsToReload::No(p[i]),
                new_reloader: NeedsToReload::No(p[i + 1]),
            });
        }

        let evicted = history.pipelines_to_evict_for_budget(3, |_| false);
        apply_evictions(&mut history, evicted);
        let alive = history.alive_bfcache_pipelines();
        assert_eq!(alive.len(), 3, "past + future combined must be <= 3");
        // Keeps 2 most-recent past (p[4], p[3]) + 1 most-recent future (p[6]).
        assert!(alive.contains(&p[4]));
        assert!(alive.contains(&p[3]));
        assert!(alive.contains(&p[6]));

        // If past is empty, unused budget goes to future (keeps 3 most-recent future).
        let mut future_only = JointSessionHistory::new();
        for i in (0..5).rev() {
            future_only.future.push(SessionHistoryDiff::BrowsingContext {
                browsing_context_id: bc_id,
                old_reloader: NeedsToReload::No(p[i]),
                new_reloader: NeedsToReload::No(p[i + 1]),
            });
        }
        let evicted = future_only.pipelines_to_evict_for_budget(3, |_| false);
        apply_evictions(&mut future_only, evicted);
        assert_eq!(future_only.alive_bfcache_pipelines().len(), 3);
    }

    #[test]
    fn ttl_and_ineligible_evicted_immediately() {
        init_namespace();
        let bc_id = BrowsingContextId::new();
        let mut history = JointSessionHistory::new();
        let p0 = PipelineId::new();
        let p1 = PipelineId::new();
        let p2 = PipelineId::new();
        push_navigation(&mut history, bc_id, p0, p1);
        push_navigation(&mut history, bc_id, p1, p2);

        // Even with budget 3, expired/ineligible p1 is evicted immediately.
        let evicted = history.pipelines_to_evict_for_budget(3, |id| id == p1);
        assert_eq!(evicted, vec![p1]);
    }

    #[test]
    fn global_cross_tab_lru_cap_evicts_oldest_and_ignores_iframes() {
        init_namespace();
        let base = Instant::now();
        let mut entries = Vec::new();
        let painter_id = PainterId::next();
        // 4 WebViews x 3 suspended top-level pipelines each = 12 total; cap = 6.
        for tab in 0..4u64 {
            let wv_id = WebViewId::new(painter_id);
            for step in 0..3u64 {
                let ts = base + Duration::from_secs(tab * 10 + step);
                entries.push((wv_id, PipelineId::new(), ts));
            }
        }

        let evicted = select_global_bfcache_evictions(&entries, 6);
        assert_eq!(evicted.len(), 6, "12 - 6 = 6 oldest must be evicted");
        // First 6 entries (tabs 0 and 1, oldest timestamps) must be the evicted ones.
        for (wv_id, p_id, _) in &entries[0..6] {
            assert!(evicted.contains(&(*wv_id, *p_id)));
        }
        for (wv_id, p_id, _) in &entries[6..12] {
            assert!(!evicted.contains(&(*wv_id, *p_id)));
        }

        // Verify iframe sub-pipelines are excluded from `alive_top_level_bfcache_pipelines`.
        let top_bc = BrowsingContextId::new();
        let iframe_bc = BrowsingContextId::new();
        let mut history = JointSessionHistory::new();
        let top_old = PipelineId::new();
        let top_new = PipelineId::new();
        let iframe_old = PipelineId::new();
        let iframe_new = PipelineId::new();
        push_navigation(&mut history, top_bc, top_old, top_new);
        push_navigation(&mut history, iframe_bc, iframe_old, iframe_new);

        assert_eq!(history.alive_bfcache_pipelines().len(), 2);
        assert_eq!(
            history.alive_top_level_bfcache_pipelines(top_bc),
            vec![top_old]
        );
    }

    #[test]
    fn memory_pressure_evicts_all_suspended_entries() {
        init_namespace();
        let bc_id = BrowsingContextId::new();
        let mut history = JointSessionHistory::new();
        let p: Vec<PipelineId> = (0..4).map(|_| PipelineId::new()).collect();
        for i in 0..3 {
            push_navigation(&mut history, bc_id, p[i], p[i + 1]);
        }
        assert_eq!(history.alive_bfcache_pipelines().len(), 3);

        // Simulate NotifyMemoryPressure flushing all suspended BFCache entries.
        let all = history.alive_bfcache_pipelines();
        apply_evictions(&mut history, all);
        assert_eq!(history.alive_bfcache_pipelines().len(), 0);
        // Back entry is now NeedsToReload::Yes (reloads cleanly without panic/wedge).
        assert!(matches!(
            history.past.last(),
            Some(SessionHistoryDiff::BrowsingContext {
                old_reloader: NeedsToReload::Yes(id, _),
                ..
            }) if *id == p[2]
        ));
    }
}
