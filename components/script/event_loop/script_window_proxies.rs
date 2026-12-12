/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use rustc_hash::{FxBuildHasher, FxHashSet};
use script_bindings::cell::DomRefCell;
use script_bindings::inheritance::Castable;
use script_bindings::root::{Dom, DomRoot};
use servo_base::generic_channel;
use servo_base::id::{BrowsingContextId, PipelineId, WebViewId};
use servo_constellation_traits::ScriptToConstellationMessage;

use crate::dom::bindings::trace::HashMapTracedValues;
use crate::dom::html::htmliframeelement::HTMLIFrameElement;
use crate::dom::node::NodeTraits;
use crate::dom::types::{GlobalScope, Window};
use crate::dom::windowproxy::{CreatorBrowsingContextInfo, WindowProxy};
use crate::messaging::ScriptThreadSenders;

#[derive(JSTraceable, Default, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::allow_unrooted_in_rc)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub(crate) struct ScriptWindowProxies {
    map: DomRefCell<HashMapTracedValues<BrowsingContextId, Dom<WindowProxy>, FxBuildHasher>>,
    /// Browsing contexts that have been torn down in this webview. Proxies are
    /// only ever removed from the map when their context is dead, so every
    /// removal is recorded here: cross-process traffic (notably postMessage
    /// from a source generation that died while the message was in flight)
    /// must not resurrect proxy entries for dead contexts, since the strong
    /// `parent`/`frame_element` chains of resurrected entries pin dead
    /// window/document object graphs and bypass the pipeline-exit purge that
    /// already ran for their generation.
    #[no_trace]
    dead: DomRefCell<FxHashSet<BrowsingContextId>>,
}

impl ScriptWindowProxies {
    pub(crate) fn find_window_proxy(&self, id: BrowsingContextId) -> Option<DomRoot<WindowProxy>> {
        self.map
            .borrow()
            .get(&id)
            .map(|context| DomRoot::from_ref(&**context))
    }

    pub(crate) fn top_level_window_proxies(&self) -> Vec<DomRoot<WindowProxy>> {
        self.map
            .borrow()
            .values()
            .filter(|proxy| proxy.parent().is_none())
            .map(|proxy| proxy.as_rooted())
            .collect()
    }

    pub(crate) fn insert(&self, id: BrowsingContextId, proxy: &WindowProxy) {
        if self.dead.borrow().contains(&id) {
            return;
        }
        self.map.borrow_mut().insert(id, Dom::from_ref(proxy));
    }

    pub(crate) fn is_dead(&self, id: &BrowsingContextId) -> bool {
        self.dead.borrow().contains(id)
    }

    pub(crate) fn remove(&self, id: BrowsingContextId) {
        if self.map.borrow_mut().remove(&id).is_some() {
            self.dead.borrow_mut().insert(id);
        }
    }

    /// Remove the given browsing context and every proxy whose ancestor chain
    /// passes through it. When a pipeline exits, the constellation closes its
    /// child browsing contexts recursively, so any proxy in this process that
    /// represents the exiting context or one of its descendants — including
    /// dissimilar-origin proxies created for cross-origin embeds — is dead.
    /// Leaving them in the map keeps their strong `parent`/`frame_element`
    /// chains alive, which pins the entire dead window/document object graph
    /// from the garbage collector.
    pub(crate) fn remove_subtree(&self, root_id: BrowsingContextId) {
        let mut removed: Vec<BrowsingContextId> = vec![root_id];
        if self.map.borrow_mut().remove(&root_id).is_some() {
            self.dead.borrow_mut().insert(root_id);
        }
        loop {
            let mut to_remove = Vec::new();
            for (id, proxy) in self.map.borrow().iter() {
                let mut ancestor = proxy.parent();
                let mut hops = 0;
                while let Some(parent) = ancestor {
                    if removed.contains(&parent.browsing_context_id()) {
                        to_remove.push(*id);
                        break;
                    }
                    hops += 1;
                    if hops > 64 {
                        break;
                    }
                    ancestor = parent.parent();
                }
            }
            if to_remove.is_empty() {
                break;
            }
            {
                let mut map = self.map.borrow_mut();
                let mut dead = self.dead.borrow_mut();
                for id in &to_remove {
                    if map.remove(id).is_some() {
                        dead.insert(*id);
                    }
                }
            }
            removed.extend(to_remove);
        }
    }

    /// Remove the given browsing context and every proxy whose ancestor chain
    /// passes through it. When a pipeline exits, the constellation closes its
    /// child browsing contexts recursively, so any proxy in this process that
    /// represents the exiting context or one of its descendants — including
    /// dissimilar-origin proxies created for cross-origin embeds — is dead.
    /// Leaving them in the map keeps their strong `parent`/`frame_element`
    /// chains alive, which pins the entire dead window/document object graph
    /// from the garbage collector.
    pub(crate) fn remove_subtree(&self, root_id: BrowsingContextId) {
        let mut removed: Vec<BrowsingContextId> = vec![root_id];
        self.map.borrow_mut().remove(&root_id);
        loop {
            let mut to_remove = Vec::new();
            for (id, proxy) in self.map.borrow().iter() {
                let mut ancestor = proxy.parent();
                let mut hops = 0;
                while let Some(parent) = ancestor {
                    if removed.contains(&parent.browsing_context_id()) {
                        to_remove.push(*id);
                        break;
                    }
                    hops += 1;
                    if hops > 64 {
                        break;
                    }
                    ancestor = parent.parent();
                }
            }
            if to_remove.is_empty() {
                break;
            }
            {
                let mut map = self.map.borrow_mut();
                for id in &to_remove {
                    map.remove(id);
                }
            }
            removed.extend(to_remove);
        }
    }

    // Get the browsing context for a pipeline that may exist in another
    // script thread.  If the browsing context already exists in the
    // `window_proxies` map, we return it, otherwise we recursively
    // get the browsing context for the parent if there is one,
    // construct a new dissimilar-origin browsing context, add it
    // to the `window_proxies` map, and return it.
    pub(crate) fn remote_window_proxy(
        &self,
        cx: &mut js::context::JSContext,
        senders: &ScriptThreadSenders,
        global_to_clone: &GlobalScope,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
        opener: Option<BrowsingContextId>,
    ) -> Option<DomRoot<WindowProxy>> {
        let (browsing_context_id, parent_pipeline_id) =
            self.ask_constellation_for_browsing_context_info(senders, webview_id, pipeline_id)?;
        if let Some(window_proxy) = self.find_window_proxy(browsing_context_id) {
            return Some(window_proxy);
        }

        let parent_browsing_context = parent_pipeline_id.and_then(|parent_id| {
            self.remote_window_proxy(cx, senders, global_to_clone, webview_id, parent_id, opener)
        });

        let opener_browsing_context = opener.and_then(|id| self.find_window_proxy(id));

        let creator = CreatorBrowsingContextInfo::from(
            parent_browsing_context.as_deref(),
            opener_browsing_context.as_deref(),
        );

        let window_proxy = WindowProxy::new_dissimilar_origin(
            cx,
            global_to_clone,
            browsing_context_id,
            webview_id,
            parent_browsing_context.as_deref(),
            opener,
            creator,
        );
        self.insert(browsing_context_id, &window_proxy);
        Some(window_proxy)
    }

    // Get the browsing context for a pipeline that exists in this
    // script thread.  If the browsing context already exists in the
    // `window_proxies` map, we return it, otherwise we recursively
    // get the browsing context for the parent if there is one,
    // construct a new similar-origin browsing context, add it
    // to the `window_proxies` map, and return it.
    #[expect(clippy::too_many_arguments)]
    pub(crate) fn local_window_proxy(
        &self,
        cx: &mut js::context::JSContext,
        senders: &ScriptThreadSenders,
        window: &Window,
        browsing_context_id: BrowsingContextId,
        webview_id: WebViewId,
        parent_info: Option<PipelineId>,
        iframe: Option<&HTMLIFrameElement>,
        opener: Option<BrowsingContextId>,
        pipeline_id: PipelineId,
    ) -> DomRoot<WindowProxy> {
        if let Some(window_proxy) = self.find_window_proxy(browsing_context_id) {
            // Note: we do not set the window to be the currently-active one,
            // this will be done instead when the script-thread handles the `SetDocumentActivity` msg.
            return window_proxy;
        }
        let parent_browsing_context = match (parent_info, iframe.as_ref()) {
            (_, Some(iframe)) => Some(iframe.owner_window().window_proxy()),
            (Some(parent_id), _) => self.remote_window_proxy(
                cx,
                senders,
                window.upcast(),
                webview_id,
                parent_id,
                opener,
            ),
            _ => None,
        };

        let opener_browsing_context = opener.and_then(|id| self.find_window_proxy(id));

        let creator = CreatorBrowsingContextInfo::from(
            parent_browsing_context.as_deref(),
            opener_browsing_context.as_deref(),
        );

        let window_proxy = WindowProxy::new(
            cx,
            window,
            browsing_context_id,
            webview_id,
            iframe.map(Castable::upcast),
            parent_browsing_context.as_deref(),
            opener,
            creator,
            pipeline_id,
        );
        self.insert(browsing_context_id, &window_proxy);
        window_proxy
    }

    fn ask_constellation_for_browsing_context_info(
        &self,
        senders: &ScriptThreadSenders,
        webview_id: WebViewId,
        pipeline_id: PipelineId,
    ) -> Option<(BrowsingContextId, Option<PipelineId>)> {
        let (result_sender, result_receiver) = generic_channel::channel().unwrap();
        let msg = ScriptToConstellationMessage::GetBrowsingContextInfo(pipeline_id, result_sender);
        senders
            .pipeline_to_constellation_sender
            .send((webview_id, pipeline_id, msg))
            .expect("Failed to send to constellation.");
        result_receiver
            .recv()
            .expect("Failed to get browsing context info from constellation.")
    }
}
