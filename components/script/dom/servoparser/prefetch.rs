/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ops::Deref;

use html5ever::buffer_queue::BufferQueue;
use html5ever::tokenizer::states::RawKind;
use html5ever::tokenizer::{
    Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer as HtmlTokenizer,
};
use html5ever::{Attribute, LocalName, local_name};
use js::jsapi::JSTracer;
use markup5ever::TokenizerResult;
use net_traits::request::{
    CorsSettings, CredentialsMode, Destination, ParserMetadata, Referrer, RequestClient,
};
use net_traits::{CoreResourceMsg, FetchChannels, ReferrerPolicy, ResourceThreads};
use script_bindings::root::Dom;
use servo_base::generic_channel::GenericSend;
use servo_base::id::{PipelineId, WebViewId};
use servo_url::ServoUrl;

use crate::dom::bindings::codegen::Bindings::WindowBinding::WindowMethods;
use crate::dom::GlobalScope;
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::trace::{CustomTraceable, JSTraceable};
use crate::dom::document::Document;
use crate::dom::globalscope::GlobalScope;
use crate::url::ensure_blob_referenced_by_url_is_kept_alive;
use crate::dom::html::htmlscriptelement::{SCRIPT_JS_MIMES, script_fetch_request};
use crate::dom::processingoptions::determine_cors_settings_for_token;
use crate::fetch::fetch::create_a_potential_cors_request;
use crate::scripting::fetching_options::{ScriptFetchOptions, ScriptFetchPriority};
use crate::scripting::fetching_options::ScriptFetchOptions;
use crate::url::ensure_blob_referenced_by_url_is_kept_alive;

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
pub(crate) struct Tokenizer {
    #[ignore_malloc_size_of = "Defined in html5ever"]
    inner: TraceableTokenizer,
}

#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct TraceableTokenizer(HtmlTokenizer<PrefetchSink>);

impl Deref for TraceableTokenizer {
    type Target = HtmlTokenizer<PrefetchSink>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

#[expect(unsafe_code)]
unsafe impl JSTraceable for TraceableTokenizer {
    unsafe fn trace(&self, trc: *mut JSTracer) {
        unsafe { CustomTraceable::trace(&self.0, trc) }
    }
}

#[expect(unsafe_code)]
unsafe impl CustomTraceable for PrefetchSink {
    unsafe fn trace(&self, trc: *mut JSTracer) {
        unsafe { <Self as JSTraceable>::trace(self, trc) }
    }
}

impl Tokenizer {
    pub(crate) fn new(document: &Document) -> Self {
        let global = document.global();
        let options = Default::default();
        Tokenizer {
            inner: TraceableTokenizer(HtmlTokenizer::new(
                PrefetchSink {
                    pipeline_id: global.pipeline_id(),
                    webview_id: document.webview_id(),
                    base_url: RefCell::new(None),
                    document_url: document.url(),
                    referrer: global.get_referrer(),
                    referrer_policy: document.get_referrer_policy(),
                    resource_threads: document.loader().resource_threads().clone(),
                    // Initially we set prefetching to false, and only set it
                    // true after the first script tag, since that is what will
                    // block the main parser.
                    prefetching: Cell::new(false),
                    request_client: global.request_client(None),
                    template_depth: Cell::new(0),
                    noscript_depth: Cell::new(0),
                    picture_depth: Cell::new(0),
                    picture_source_matched: Cell::new(false),
                    viewport_width: Cell::new(document.window().InnerWidth()),
                    seen_urls: RefCell::new(HashSet::new()),
                    referrer_policy_cell: RefCell::new(document.get_referrer_policy()),
                    global: global.as_traced(),
                },
                options,
            )),
        }
    }

    pub(crate) fn feed(&self, input: &BufferQueue) {
        while let TokenizerResult::Script(PrefetchHandle) = self.inner.feed(input) {}
    }
}

#[derive(JSTraceable)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct PrefetchSink {
    #[no_trace]
    pipeline_id: PipelineId,
    #[no_trace]
    webview_id: WebViewId,
    #[no_trace]
    document_url: ServoUrl,
    #[no_trace]
    base_url: RefCell<Option<ServoUrl>>,
    #[no_trace]
    referrer: Referrer,
    #[no_trace]
    referrer_policy: ReferrerPolicy,
    #[no_trace]
    resource_threads: ResourceThreads,
    prefetching: Cell<bool>,
    #[no_trace]
    request_client: RequestClient,
    /// Nesting depth of `<template>` — resources inside templates are
    /// inert and must never be prefetched.
    template_depth: Cell<u32>,
    /// Nesting depth of `<picture>` — `<source srcset>` candidates are
    /// only image preloads inside a picture element; in `<video>`/`<audio>`
    /// they are media streams that must never be prefetched.
    picture_depth: Cell<u32>,
    /// Whether a `<source>` in the current `<picture>` already matched.
    /// Real source selection stops at the first source whose media matches
    /// and whose type is supported — prefetching later overlapping
    /// alternatives downloads bytes the picture will never use.
    picture_source_matched: Cell<bool>,
    /// Initial viewport width in px for evaluating simple width-only media
    /// queries on `<source media>`; 0 means unknown (conservatively include).
    viewport_width: Cell<i32>,
    /// Nesting depth of `<noscript>` — with scripting enabled its
    /// contents are never parsed into the DOM, so nothing inside is real.
    noscript_depth: Cell<u32>,
    /// `(destination, url)` pairs already queued — the scanner sees every
    /// tag exactly once, but the same URL legitimately appears on both a
    /// `<link rel="preload">` and the consuming element, which share one
    /// fetch; dedupe here so each pair is queued once.
    #[no_trace]
    seen_urls: RefCell<HashSet<(Destination, ServoUrl, Option<CorsSettings>)>>,
    /// Mutable because `<meta name="referrer">` can rewrite the policy
    /// mid-document, and later preloads must match what the real fetches
    /// will send or the cache keys diverge (double-fetch).
    referrer_policy_cell: RefCell<ReferrerPolicy>,
    global: Dom<GlobalScope>,
}

/// The prefetch tokenizer produces trivial results
#[derive(Clone, Copy, JSTraceable)]
struct PrefetchHandle;

impl TokenSink for PrefetchSink {
    type Handle = PrefetchHandle;
    fn process_token(&self, token: Token, _line_number: u64) -> TokenSinkResult<PrefetchHandle> {
        let tag = match token {
            Token::TagToken(ref tag) => tag,
            _ => return TokenSinkResult::Continue,
        };

        // <template>/<noscript> depth tracking applies whether or not we
        // are prefetching yet — a template opened before the first script
        // still suppresses everything inside it.
        match (tag.kind, &tag.name) {
            (TagKind::StartTag, &local_name!("template")) => {
                self.template_depth.set(self.template_depth.get() + 1);
                return TokenSinkResult::Continue;
            },
            (TagKind::EndTag, &local_name!("template")) => {
                self.template_depth
                    .set(self.template_depth.get().saturating_sub(1));
                return TokenSinkResult::Continue;
            },
            (TagKind::StartTag, &local_name!("noscript")) => {
                self.noscript_depth.set(self.noscript_depth.get() + 1);
                return TokenSinkResult::Continue;
            },
            (TagKind::EndTag, &local_name!("noscript")) => {
                self.noscript_depth
                    .set(self.noscript_depth.get().saturating_sub(1));
                return TokenSinkResult::Continue;
            },
            (TagKind::StartTag, &local_name!("picture")) => {
                self.picture_depth.set(self.picture_depth.get() + 1);
                self.picture_source_matched.set(false);
                return TokenSinkResult::Continue;
            },
            (TagKind::EndTag, &local_name!("picture")) => {
                self.picture_depth
                    .set(self.picture_depth.get().saturating_sub(1));
                return TokenSinkResult::Continue;
            },
            _ => {},
        }

        if tag.kind == TagKind::StartTag {
            // Raw-text containers: without this the scanner tokenizer
            // treats text inside them as markup and prefetches fake tags
            // (e.g. a `<img>` inside an inline <style> or <textarea>).
            match &tag.name {
                &local_name!("style") |
                &local_name!("xmp") |
                &local_name!("iframe") |
                &local_name!("noembed") |
                &local_name!("noframes") => {
                    return TokenSinkResult::RawData(RawKind::Rawtext);
                },
                &local_name!("title") | &local_name!("textarea") => {
                    return TokenSinkResult::RawData(RawKind::Rcdata);
                },
                &local_name!("script") => {
                    if self.prefetching.get() && self.scanning_allowed() {
                        self.maybe_prefetch_script(tag);
                    }
                    return TokenSinkResult::RawData(RawKind::ScriptData);
                },
                &local_name!("meta") => {
                    // <meta name="referrer"> rewrites the document referrer
                    // policy mid-stream; later preloads must match what the
                    // real fetches send or cache keys diverge (double-fetch).
                    if let Some(name) = self.get_attr(tag, local_name!("name")) &&
                        name.value.eq_ignore_ascii_case("referrer") &&
                        let Some(content) = self.get_attr(tag, local_name!("content"))
                    {
                        let policy = ReferrerPolicy::from(&*content.value);
                        if policy != ReferrerPolicy::EmptyString {
                            *self.referrer_policy_cell.borrow_mut() = policy;
                        }
                    }
                    return TokenSinkResult::Continue;
                },
                _ => {},
            }
        }

        match (tag.kind, &tag.name) {
            (TagKind::EndTag, &local_name!("script")) => {
                // After the first script tag, the main parser is blocked, so it's worth prefetching.
                self.prefetching.set(true);
                TokenSinkResult::Script(PrefetchHandle)
            },
            (TagKind::StartTag, &local_name!("base")) => {
                if let Some(url) = self.get_url(tag, local_name!("href")) &&
                    self.base_url.borrow().is_none()
                {
                    debug!("Setting base {}", url);
                    *self.base_url.borrow_mut() = Some(url);
                }
                TokenSinkResult::Continue
            },
            (TagKind::StartTag, &local_name!("img")) if self.scanning_active() => {
                self.maybe_prefetch_img(tag);
                TokenSinkResult::Continue
            },
            (TagKind::StartTag, &local_name!("link")) if self.scanning_active() => {
                self.maybe_prefetch_link(tag);
                TokenSinkResult::Continue
            },
            (TagKind::StartTag, &local_name!("source"))
                if self.scanning_active() && self.picture_depth.get() > 0 =>
            {
                self.maybe_prefetch_picture_source(tag);
                TokenSinkResult::Continue
            },
            _ => TokenSinkResult::Continue,
        }
    }
}

impl PrefetchSink {
    fn get_attr<'a>(&'a self, tag: &'a Tag, name: LocalName) -> Option<&'a Attribute> {
        tag.attrs.iter().find(|attr| attr.name.local == name)
    }

    fn get_url(&self, tag: &Tag, name: LocalName) -> Option<ServoUrl> {
        let attr = self.get_attr(tag, name)?;
        let base_url = self.base_url.borrow();
        let base = base_url.as_ref().unwrap_or(&self.document_url);
        ServoUrl::parse_with_base(Some(base), &attr.value).ok()
    }

    fn get_referrer_policy(&self, tag: &Tag, name: LocalName) -> ReferrerPolicy {
        self.get_attr(tag, name)
            .map(|attr| ReferrerPolicy::from(&*attr.value))
            .unwrap_or_else(|| self.current_referrer_policy())
    }

    fn get_cors_settings(&self, tag: &Tag, name: LocalName) -> Option<CorsSettings> {
        let attr = self.get_attr(tag, name)?;
        // Per HTML spec the attribute's missing/invalid-value default is
        // the ANONYMOUS state: bare `crossorigin` and
        // `crossorigin="anonymous"` are the same mode, and the dedupe key
        // must not separate them.
        Some(determine_cors_settings_for_token(&attr.value).unwrap_or(CorsSettings::Anonymous))
    }

    /// True when the scanner has seen its first blocked script AND is not
    /// inside `<template>`/`<noscript>`.
    fn scanning_active(&self) -> bool {
        self.prefetching.get() && self.scanning_allowed()
    }

    fn scanning_allowed(&self) -> bool {
        self.template_depth.get() == 0 && self.noscript_depth.get() == 0
    }

    fn current_referrer_policy(&self) -> ReferrerPolicy {
        *self.referrer_policy_cell.borrow()
    }

    fn attr_val<'a>(&'a self, tag: &'a Tag, name: LocalName) -> Option<&'a str> {
        self.get_attr(tag, name).map(|attr| &*attr.value)
    }

    /// The dedupe key includes the CORS mode: a `Vary: Origin`/`Cookie`
    /// response cannot satisfy both the anonymous and credentialed variant
    /// of the same URL, so they are distinct fetches and both may preload.
    fn dedupe_and_check(
        &self,
        destination: Destination,
        url: &ServoUrl,
        cors_setting: Option<CorsSettings>,
    ) -> bool {
        self.seen_urls
            .borrow_mut()
            .insert((destination, url.clone(), cors_setting))
    }

    fn send_prefetch(&self, request: net_traits::request::RequestBuilder) {
        let _ = self
            .resource_threads
            .send(CoreResourceMsg::Fetch(request, FetchChannels::Prefetch));
    }

    /// Per HTML spec / Blink HTMLPreloadScanner: skip `nomodule` scripts
    /// (never execute when modules are supported) and non-JS types
    /// (`application/json`, `importmap`, ...). Module scripts fetch with
    /// cors mode Anonymous so the preload cache key matches the real fetch.
    fn maybe_prefetch_script(&self, tag: &Tag) {
        if self.get_attr(tag, local_name!("nomodule")).is_some() {
            return;
        }
        let mut cors_setting = self.get_cors_settings(tag, local_name!("crossorigin"));
        if let Some(type_attr) = self.attr_val(tag, local_name!("type")) {
            let ty = type_attr.trim();
            if ty.eq_ignore_ascii_case("module") {
                // Module fetches are always cors-mode, but
                // `crossorigin="use-credentials"` must survive — the
                // credentialed module fetch depends on cookies.
                if cors_setting.is_none() {
                    cors_setting = Some(CorsSettings::Anonymous);
                }
            } else if !ty.is_empty() &&
                !SCRIPT_JS_MIMES
                    .iter()
                    .any(|mime| ty.eq_ignore_ascii_case(mime))
            {
                return;
            }
        }
        let Some(url) = self.get_url(tag, local_name!("src")) else {
            return;
        };
        if !self.dedupe_and_check(Destination::Script, &url, cors_setting) {
            return;
        }
        debug!("Prefetch script {}", url);
        let integrity_metadata = self
            .attr_val(tag, local_name!("integrity"))
            .unwrap_or_default()
            .to_owned();
        let cryptographic_nonce = self
            .attr_val(tag, local_name!("nonce"))
            .unwrap_or_default()
            .to_owned();
        let fetch_priority = match self.attr_val(tag, local_name!("fetchpriority")) {
            Some(val) if val.eq_ignore_ascii_case("high") => ScriptFetchPriority::High,
            Some(val) if val.eq_ignore_ascii_case("low") => ScriptFetchPriority::Low,
            _ => ScriptFetchPriority::Auto,
        };
        let referrer_policy = self.get_referrer_policy(tag, local_name!("referrerpolicy"));
        let request = script_fetch_request(
            self.webview_id,
            ensure_blob_referenced_by_url_is_kept_alive(&self.global, url),
            cors_setting,
            ScriptFetchOptions {
                referrer_policy,
                integrity_metadata,
                cryptographic_nonce,
                fetch_priority,
                credentials_mode: CredentialsMode::CredentialsSameOrigin,
                parser_metadata: ParserMetadata::ParserInserted,
                // Mirror what the real element will compute: a parser-inserted
                // classic script without async/defer is render-blocking (and
                // the fetch prioritizer tiers it accordingly); anything else
                // is not. The audit (sec-audit-pageload-effectiveness) caught
                // the hardcoded `false` demoting blocking head scripts to Low.
                render_blocking: tag.kind == TagKind::StartTag &&
                    self.attr_val(tag, local_name!("async")).is_none() &&
                    self.attr_val(tag, local_name!("defer")).is_none() &&
                    !self
                        .attr_val(tag, local_name!("type"))
                        .is_some_and(|ty| ty.eq_ignore_ascii_case("module")),
            },
            self.referrer.clone(),
        )
        .client(self.request_client.clone())
        .pipeline_id(Some(self.pipeline_id));
        self.send_prefetch(request);
    }

    /// `<img>`: skip `loading="lazy"` entirely (it must not fetch until
    /// near-viewport), prefer the srcset-selected candidate over `src`.
    fn maybe_prefetch_img(&self, tag: &Tag) {
        if let Some(loading) = self.attr_val(tag, local_name!("loading")) &&
            loading.eq_ignore_ascii_case("lazy")
        {
            return;
        }
        let url = if let Some(srcset) = self.attr_val(tag, local_name!("srcset")) &&
            !srcset.trim().is_empty()
        {
            self.choose_srcset_candidate(srcset)
        } else {
            self.get_url(tag, local_name!("src"))
        };
        let Some(url) = url else {
            return;
        };
        let cors_setting = self.get_cors_settings(tag, local_name!("crossorigin"));
        if !self.dedupe_and_check(Destination::Image, &url, cors_setting) {
            return;
        }
        debug!("Prefetch img {}", url);
        let referrer_policy = self.get_referrer_policy(tag, local_name!("referrerpolicy"));
        let request = create_a_potential_cors_request(
            Some(self.webview_id),
            url,
            Destination::Image,
            cors_setting,
            None,
            self.referrer.clone(),
        )
        .client(self.request_client.clone())
        .pipeline_id(Some(self.pipeline_id))
        .referrer_policy(referrer_policy);
        self.send_prefetch(request);
    }

    /// `<link>`: stylesheet (skipping print-only media), preload with
    /// `as` mapped to the right destination, and modulepreload.
    fn maybe_prefetch_link(&self, tag: &Tag) {
        let Some(rel) = self.attr_val(tag, local_name!("rel")) else {
            return;
        };
        let rels: Vec<&str> = rel.split_whitespace().collect();
        let has_rel = |needle: &str| rels.iter().any(|r| r.eq_ignore_ascii_case(needle));

        let (destination, module) = if has_rel("stylesheet") {
            // print-only stylesheets never apply on screen; other media
            // queries are prefetched conservatively.
            if let Some(media) = self.attr_val(tag, local_name!("media")) &&
                media.trim().eq_ignore_ascii_case("print")
            {
                return;
            }
            (Destination::Style, false)
        } else if has_rel("preload") {
            let destination = match self.attr_val(tag, local_name!("as")) {
                Some(val) if val.eq_ignore_ascii_case("script") => Destination::Script,
                Some(val) if val.eq_ignore_ascii_case("style") => Destination::Style,
                Some(val) if val.eq_ignore_ascii_case("image") => Destination::Image,
                Some(val) if val.eq_ignore_ascii_case("font") => Destination::Font,
                Some(val) if val.eq_ignore_ascii_case("fetch") => Destination::None,
                Some(val) if val.eq_ignore_ascii_case("audio") => Destination::Audio,
                Some(val) if val.eq_ignore_ascii_case("video") => Destination::Video,
                // Unknown/empty `as` — preload is ignored per spec.
                _ => return,
            };
            (destination, false)
        } else if has_rel("modulepreload") {
            (Destination::Script, true)
        } else {
            return;
        };

        let Some(url) = self.get_url(tag, local_name!("href")) else {
            return;
        };
        debug!("Prefetch link {:?} {}", destination, url);
        let mut cors_setting = self.get_cors_settings(tag, local_name!("crossorigin"));
        if (module || destination == Destination::Font) && cors_setting.is_none() {
            // Module fetches are always cors-mode; fonts default to
            // Anonymous even without the crossorigin attribute. Both must
            // match the real fetch or the cache key diverges — but an
            // explicit `crossorigin="use-credentials"` wins.
            cors_setting = Some(CorsSettings::Anonymous);
        }
        if !self.dedupe_and_check(destination, &url, cors_setting) {
            return;
        }
        let referrer_policy = self.get_referrer_policy(tag, local_name!("referrerpolicy"));
        let integrity_metadata = self
            .attr_val(tag, local_name!("integrity"))
            .unwrap_or_default()
            .to_owned();
        let request = create_a_potential_cors_request(
            Some(self.webview_id),
            url,
            destination,
            cors_setting,
            None,
            self.referrer.clone(),
        )
        .client(self.request_client.clone())
        .pipeline_id(Some(self.pipeline_id))
        .referrer_policy(referrer_policy)
        .integrity_metadata(integrity_metadata);
        self.send_prefetch(request);
    }

    /// Minimal srcset selection mirroring the common case: `w` descriptors
    /// are normalized against a 1024px CSS viewport and `x` used directly;
    /// pick the smallest candidate that is >= 1x density, falling back to
    /// the largest available. Data-URLs containing commas are unsupported
    /// in srcset per spec, so naive comma-splitting is correct here.
    /// `<source>` inside `<picture>`: prefetch the srcset-selected candidate,
    /// skipping candidates whose `media` clearly does not match the initial
    /// viewport. Only simple width-only queries are evaluated; anything more
    /// complex is conservatively included — over-prefetching one art-directed
    /// candidate costs bytes, but skipping the correct one defeats the scan.
    fn maybe_prefetch_picture_source(&self, tag: &Tag) {
        let Some(srcset) = self.attr_val(tag, local_name!("srcset")) else {
            return;
        };
        if srcset.trim().is_empty() {
            return;
        }
        if self.picture_source_matched.get() {
            return;
        }
        if let Some(type_) = self.attr_val(tag, local_name!("type")) &&
            !crate::dom::srcset::is_supported_image_mime_type(type_)
        {
            return;
        }
        if let Some(media) = self.attr_val(tag, local_name!("media")) &&
            !self.width_media_matches(media)
        {
            return;
        }
        let Some(url) = self.choose_srcset_candidate(srcset) else {
            return;
        };
        let cors_setting = self.get_cors_settings(tag, local_name!("crossorigin"));
        if !self.dedupe_and_check(Destination::Image, &url, cors_setting) {
            return;
        }
        self.picture_source_matched.set(true);
        debug!("Prefetch picture source {}", url);
        let referrer_policy = self.get_referrer_policy(tag, local_name!("referrerpolicy"));
        let request = create_a_potential_cors_request(
            Some(self.webview_id),
            url,
            Destination::Image,
            cors_setting,
            None,
            self.referrer.clone(),
        )
        .client(self.request_client.clone())
        .pipeline_id(Some(self.pipeline_id))
        .referrer_policy(referrer_policy);
        self.send_prefetch(request);
    }

    /// Minimal width-only media evaluator for `<source media>`: handles the
    /// dominant responsive-image forms `(min-width: Npx)` / `(max-width: Npx)`,
    /// `and`-conjunctions and comma-separated alternatives. Unknown viewport
    /// or any unparseable/non-width feature evaluates to true (include).
    fn width_media_matches(&self, media: &str) -> bool {
        let vw = self.viewport_width.get();
        if vw <= 0 {
            return true;
        }
        // Comma-separated media list: any alternative matching suffices.
        media.split(',').any(|alternative| {
            let alternative = alternative.trim();
            let mut evaluable = false;
            let mut result = true;
            for conjunct in alternative.split("and").map(str::trim) {
                let conjunct = conjunct
                    .strip_prefix('(')
                    .and_then(|c| c.strip_suffix(')'))
                    .unwrap_or(conjunct)
                    .trim()
                    .to_ascii_lowercase();
                let parse_px = |rest: &str| {
                    rest.trim()
                        .strip_suffix("px")
                        .and_then(|n| n.trim().parse::<f64>().ok())
                };
                if let Some(rest) = conjunct.strip_prefix("min-width:") {
                    if let Some(px) = parse_px(rest) {
                        evaluable = true;
                        result &= (vw as f64) >= px;
                        continue;
                    }
                } else if let Some(rest) = conjunct.strip_prefix("max-width:") {
                    if let Some(px) = parse_px(rest) {
                        evaluable = true;
                        result &= (vw as f64) <= px;
                        continue;
                    }
                } else if conjunct.is_empty() || conjunct == "all" || conjunct == "screen" {
                    continue;
                }
                // Non-width or unparseable feature: not evaluable, include.
                return true;
            }
            !evaluable || result
        })
    }

    fn choose_srcset_candidate(&self, srcset: &str) -> Option<ServoUrl> {
        let mut best_adequate: Option<(f64, &str)> = None;
        let mut largest: Option<(f64, &str)> = None;
        for candidate in srcset.split(',') {
            let mut parts = candidate.split_whitespace();
            let Some(url) = parts.next() else {
                continue;
            };
            let density = match parts.next() {
                Some(desc) if desc.ends_with('x') => {
                    desc[..desc.len() - 1].parse::<f64>().unwrap_or(1.0)
                },
                Some(desc) if desc.ends_with('w') => {
                    desc[..desc.len() - 1].parse::<f64>().unwrap_or(1024.0) / 1024.0
                },
                _ => 1.0,
            };
            if density >= 1.0 &&
                best_adequate.is_none_or(|(best, _)| density < best)
            {
                best_adequate = Some((density, url));
            }
            if largest.is_none_or(|(best, _)| density > best) {
                largest = Some((density, url));
            }
        }
        let chosen = best_adequate.or(largest)?.1;
        let base_url = self.base_url.borrow();
        let base = base_url.as_ref().unwrap_or(&self.document_url);
        ServoUrl::parse_with_base(Some(base), chosen).ok()
    }
}
