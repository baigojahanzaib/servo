/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

//! WebView API unit tests.
mod common;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::fmt::Write as _;
use std::rc::Rc;

use accesskit::Role::{self, GenericContainer};
use accesskit::{
    Action, ActionData, ActionRequest, Affine, AriaCurrent, AutoComplete, HasPopup, Invalid, Live, NodeId, Orientation, Rect, TextPosition,
    TextAlign, TextDecorationStyle, TextDirection, TextSelection, Toggled, TreeId, TreeUpdate,
};
use accesskit_consumer::{FilterResult, TreeChangeHandler, common_filter};
use euclid::Scale;
use servo::{
    DiagnosticsLoggingOption, InputEvent, JSValue, Key, KeyState, KeyboardEvent, LoadStatus,
    Modifiers, NamedKey, Opts, Preferences, Scroll, WebView, WebViewBuilder, WebViewPoint,
    WebViewVector,
};
use url::Url;
use webrender_api::units::{DevicePoint, DeviceVector2D};

use crate::common::{ServoTest, WebViewDelegateImpl, evaluate_javascript};

fn assert_js_number(result: Result<JSValue, servo::JavaScriptEvaluationError>, expected: f64) {
    let Ok(JSValue::Number(actual)) = result else {
        panic!("Expected JavaScript number {expected}, got {result:?}");
    };
    assert!(
        (actual - expected).abs() < 0.01,
        "Expected JavaScript number {expected}, got {actual}"
    );
}

struct NoOpChangeHandler;

impl TreeChangeHandler for NoOpChangeHandler {
    fn node_added(&mut self, _: &accesskit_consumer::NodeRef) {}
    fn node_updated(&mut self, _: &accesskit_consumer::NodeRef, _: &accesskit_consumer::NodeRef) {}
    fn focus_moved(
        &mut self,
        _: Option<&accesskit_consumer::NodeRef>,
        _: Option<&accesskit_consumer::NodeRef>,
    ) {
    }
    fn node_removed(&mut self, _: &accesskit_consumer::NodeRef) {}
}

#[test]
fn test_basic_accessibility_update() {
    let servo_test = build_test();

    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(Url::parse("data:text/html,<!DOCTYPE html>").unwrap())
        .build();

    webview.set_accessibility_active(true);

    servo_test.spin(|| webview.load_status() != LoadStatus::Complete);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 3);
    let tree = build_tree(updates);
    let _ = assert_tree_structure_and_get_root_web_area(&tree);
}

#[test]
fn test_activate_accessibility_after_layout() {
    let servo_test = build_test();

    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(Url::parse("data:text/html,<!DOCTYPE html>").unwrap())
        .build();

    servo_test.spin(|| webview.load_status() != LoadStatus::Complete);

    webview.set_accessibility_active(true);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 3);
    let tree = build_tree(updates);
    let _ = assert_tree_structure_and_get_root_web_area(&tree);
}

#[test]
fn test_navigate_creates_new_accessibility_update() {
    let servo_test = build_test();

    let page_1_url = Url::parse("data:text/html,<!DOCTYPE html> page 1").unwrap();
    let page_2_url = Url::parse("data:text/html,<!DOCTYPE html> page 2").unwrap();

    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(page_1_url)
        .build();
    webview.set_accessibility_active(true);

    servo_test.spin(|| webview.load_status() != LoadStatus::Complete);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 3);
    let mut tree = build_tree(updates);
    let root_web_area = assert_tree_structure_and_get_root_web_area(&tree);

    let result = find_first_matching_node(root_web_area, |node| {
        node.role() == accesskit::Role::Label
    });
    let text_node = result.expect("Should be exactly one static text node in the tree");

    assert_eq!(text_node.value().as_deref(), Some("page 1"));

    webview.load(page_2_url.clone());
    servo_test.spin(|| webview.url() != Some(page_2_url.clone()));

    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 2);

    let root_node = tree.state().root();
    let result =
        find_first_matching_node(root_node, |node| node.role() == accesskit::Role::Label);
    let text_node = result.expect("Should be exactly one static text node in the tree");

    assert_eq!(text_node.value().as_deref(), Some("page 2"));
}

// FIXME(accessibility): when clicking back and forward, we currently rely on
// layout and the accessibility tree being rebuilt from scratch, so that the full
// a11y tree can be resent.
// But if bfcache navigations stop redoing layout, or we implement incremental
// a11y tree building, this test will break.
#[test]
fn test_accessibility_after_navigate_and_back() {
    let url_1 = "data:text/html,<!DOCTYPE html> page 1";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url_1);
    let root_web_area = assert_tree_structure_and_get_root_web_area(&tree);

    let result = find_all_matching_nodes_in_tree_order(root_web_area, |node| {
        node.role() == accesskit::Role::Label
    });
    assert_eq!(result.len(), 1);
    let text_node = result[0];

    assert_eq!(text_node.value().as_deref(), Some("page 1"));

    let url_2 = Url::parse("data:text/html,<!DOCTYPE html> page 2").unwrap();
    webview.load(url_2.clone());
    servo_test.spin(|| webview.url() != Some(url_2.clone()));

    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 3);

    let root_node = tree.state().root();
    let result = find_all_matching_nodes_in_tree_order(root_node, |node| {
        node.role() == accesskit::Role::Label
    });
    assert_eq!(result.len(), 1);
    let text_node = result[0];

    assert_eq!(text_node.value().as_deref(), Some("page 2"));

    webview.go_back(1);
    servo_test.spin(|| webview.url() != Some(Url::parse(url_1).unwrap()));

    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 3);

    let root_node = tree.state().root();
    let result = find_all_matching_nodes_in_tree_order(root_node, |node| {
        node.role() == accesskit::Role::Label
    });
    assert_eq!(result.len(), 1);
    let text_node = result[0];

    assert_eq!(text_node.value().as_deref(), Some("page 1"));
}

// TODO(accessibility): write test for resend a11y tree when clicking back or forward

#[test]
fn test_accessibility_basic_mapping() {
    let mut element_role_pairs = VecDeque::from([
        ("article", Role::Article),
        ("aside", Role::Complementary),
        ("footer", Role::ContentInfo),
        ("h1", Role::Heading),
        ("h2", Role::Heading),
        ("h3", Role::Heading),
        ("h4", Role::Heading),
        ("h5", Role::Heading),
        ("h6", Role::Heading),
        ("header", Role::Banner),
        ("hr", Role::Splitter),
        ("main", Role::Main),
        ("nav", Role::Navigation),
        ("p", Role::Paragraph),
    ]);

    let mut url: String = "data:text/html,<!DOCTYPE html>".to_owned();
    for (element, _) in element_role_pairs.iter() {
        write!(url, "<{element}></{element}>").unwrap();
    }

    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url.as_str());
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    assert_eq!(root.children().len(), element_role_pairs.len());
    for child in root.children() {
        let Some((tag, role)) = element_role_pairs.pop_front() else {
            panic!("Number of children of root node should match number of tag/role pairs");
        };
        assert_eq!(child.data().html_tag(), Some(tag));
        assert_eq!(child.role(), role);
    }
    assert!(
        element_role_pairs.is_empty(),
        "Number of children of root node should match number of tag/role pairs"
    );
}

#[test]
fn test_accessibility_basic_role_from_attribute() {
    let url = "data:text/html,<!DOCTYPE html><div role='blockquote'></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let first_child = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_eq!(first_child.role(), Role::Blockquote);
}

#[test]
fn test_accessibility_html_id_from_attribute() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div id='div-id'></div>\
               <h1 id='heading-id'>Servo</h1>\
               <p>No id</p>\
               <div id=''>Empty id</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<_> = root.children().collect();
    assert_eq!(children.len(), 4);
    assert_eq!(children[0].data().html_id(), Some("div-id"));
    assert_eq!(children[1].data().html_id(), Some("heading-id"));
    assert_eq!(children[2].data().html_id(), None);
    // An empty id must be treated the same as no ID.
    assert_eq!(children[3].data().html_id(), None);
}

#[test]
fn test_accessibility_html_id_mutations() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div id='div1'></div>\
               <h1 id='h1'>This is an h1</h1>\
               <p id='p1'></p>\
               <span></span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<_> = root.children().collect();
    assert_eq!(children.len(), 4);
    assert_eq!(children[0].data().html_id(), Some("div1"));
    assert_eq!(children[1].data().html_id(), Some("h1"));
    assert_eq!(children[2].data().html_id(), Some("p1"));
    assert_eq!(children[3].data().html_id(), None);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "div1.id = 'div-new-id';\
        h1.removeAttribute('id');\
        p1.id = '';\
        document.querySelector('span').id = 'span-id';",
    );

    let update = expect_single_update(&servo_test, delegate);
    assert_eq!(update.nodes.len(), 4);
    let div = find_node_matching(&update, |_id, node| node.html_tag() == Some("div"));
    assert_eq!(div.html_id(), Some("div-new-id"));
    let heading = find_node_matching(&update, |_id, node| node.html_tag() == Some("h1"));
    assert_eq!(heading.html_id(), None);
    let paragraph = find_node_matching(&update, |_id, node| node.html_tag() == Some("p"));
    assert_eq!(paragraph.html_id(), None);
    let span = find_node_matching(&update, |_id, node| node.html_tag() == Some("span"));
    assert_eq!(span.html_id(), Some("span-id"));
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<_> = root.children().collect();
    assert_eq!(children.len(), 4);
    assert_eq!(children[0].data().html_id(), Some("div-new-id"));
    assert_eq!(children[1].data().html_id(), None);
    assert_eq!(children[2].data().html_id(), None);
    assert_eq!(children[3].data().html_id(), Some("span-id"));
}

#[test]
fn test_accessibility_basic_name_from_contents() {
    let url = "data:text/html,<!DOCTYPE html><h1>Servo</h1>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let first_child = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_eq!(first_child.role(), Role::Heading);
    assert_eq!(first_child.label(), Some("Servo".to_owned()));
}

#[test]
fn test_accessibility_root_web_area_uses_document_title() {
    let url = "data:text/html,<!DOCTYPE html><title>Root Title</title><h1>Content</h1>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert_eq!(root.label().as_deref(), Some("Root Title"));
}

#[test]
fn test_accessibility_document_title_mutation_updates_root_web_area() {
    let url = "data:text/html,<!DOCTYPE html><title>Original Title</title><h1>Content</h1>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert_eq!(root.label().as_deref(), Some("Original Title"));

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.title = 'Updated Root';");
    let root = apply_single_update(&servo_test, delegate, &mut tree);
    assert_eq!(root.label().as_deref(), Some("Updated Root"));
}

#[test]
fn test_accessibility_name_from_contents_subtree() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1>Servo aims to empower <code>developers</code> with a <em>lightweight</em>, \
               <strong>high-performance</strong> alternative for <span>embedding \
               <span>web technologies</span> in <span>applications</span></span>.</h1>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_eq!(heading.role(), Role::Heading);
    let heading_children: Vec<accesskit_consumer::NodeRef> = heading.children().collect();
    assert_eq!(heading_children.len(), 9);
    assert_eq!(
        heading.label(),
        Some(
            "Servo aims to empower developers with a lightweight, high-performance alternative for \
             embedding web technologies in applications."
                .to_owned()
        ),
        "Heading label should be composed of the text contents of all of its descendant text nodes"
    );
}

#[test]
fn test_accessibility_basic_mutation() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1 id='h1'>This is an h1</h1>\
               <h2 id='h2'>This is an h2</h2>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<_> = root.children().collect();
    assert_eq!(children.len(), 2);
    let h1 = children[0];
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));
    let h2 = children[1];
    assert_eq!(h2.label(), Some("This is an h2".to_owned()));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('h2').remove();",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    // The `<html>` element is also re-sent, because removing the `<h2>` made the document shorter
    // and therefore changed its bounds.
    assert_eq!(update.nodes.len(), 2);
    let root_web_area = find_node_with_role(&update, Role::RootWebArea);
    assert_eq!(root_web_area.children().len(), 1);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<_> = root.children().collect();
    assert_eq!(children.len(), 1);
    let h1 = children[0];
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));
}

#[test]
fn test_accessibility_with_mutation_move_nodes() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div id='div1'></div>\
               <h1 id='h1'>This is an h1</h1>\
               <h2 id='h2'>This is an h2</h2>\
               <div id='div2'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 4);
    let div1 = children[0];
    let h1 = children[1];
    let h2 = children[2];
    let div2 = children[3];
    assert_eq!(div1.role(), Role::GenericContainer);
    assert_eq!(h1.role(), Role::Heading);
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));
    assert_eq!(h2.role(), Role::Heading);
    assert_eq!(h2.label(), Some("This is an h2".to_owned()));
    assert_eq!(div2.role(), Role::GenericContainer);

    // use both moveBefore and appendChild to exercise the different ways nodes move.
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "div1.moveBefore(h1,null); div2.appendChild(h2);",
    );

    let update = expect_single_update(&servo_test, delegate);
    assert_eq!(update.nodes.len(), 3);
    assert_eq!(update.nodes[0].1.role(), Role::GenericContainer);
    assert_eq!(update.nodes[0].1.children().len(), 1);
    assert_eq!(update.nodes[1].1.role(), Role::GenericContainer);
    assert_eq!(update.nodes[1].1.children().len(), 1);
    assert_eq!(update.nodes[2].1.role(), Role::RootWebArea);
    assert_eq!(update.nodes[2].1.children().len(), 2);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert_eq!(root.children().count(), 2);
    let div1 = root.children().nth(0).unwrap();
    let div2 = root.children().nth(1).unwrap();
    assert_eq!(div1.children().count(), 1);
    assert_eq!(div2.children().count(), 1);
    let h1 = div1.children().nth(0).unwrap();
    let h2 = div2.children().nth(0).unwrap();
    assert_eq!(h1.role(), Role::Heading);
    assert_eq!(h1.label().as_deref(), Some("This is an h1"));
    assert_eq!(h2.role(), Role::Heading);
    assert_eq!(h2.label().as_deref(), Some("This is an h2"));
}

#[test]
fn test_accessibility_text_change() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1 id='h1'>This is an h1</h1>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let h1 = children[0];
    assert_eq!(h1.role(), Role::Heading);
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "h1.firstChild.appendData(', now with more text');",
    );
    let update = expect_single_update(&servo_test, delegate);
    // Appending text always re-sends the two nodes whose contents changed
    let _ = find_node_with_role(&update, Role::Label);
    let heading = find_node_with_role(&update, Role::Heading);
    assert_eq!(heading.children().len(), 1);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let h1 = children[0];
    assert_eq!(h1.role(), Role::Heading);
    assert_eq!(
        h1.label(),
        Some("This is an h1, now with more text".to_owned())
    );
}

#[test]
fn test_accessibility_role_mutations() {
    let url = "data:text/html,<!DOCTYPE html>\
        <div id='div1' role='emphasis'>Servo</div>\
        <aside id='aside'>Aside</aside>\
        <main id='main' role='status'>Main</main>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 3);
    let div = children[0];
    assert_eq!(
        div.role(),
        Role::Emphasis,
        "<div> should respect author's override"
    );
    let aside = children[1];
    assert_eq!(
        aside.role(),
        Role::Complementary,
        "<aside> should default to implicit ARIA role"
    );
    let main = children[2];
    assert_eq!(
        main.role(),
        Role::Status,
        "<main> should respect author's override"
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "\
            div1.role = 'blockquote';\
            aside.role = 'presentation';\
            main.role = null;\
        ",
    );

    let update = expect_single_update(&servo_test, delegate);
    assert_eq!(update.nodes.len(), 3);
    assert_eq!(
        update.nodes[0].1.role(),
        Role::Main,
        "<main> should fallback to implicit role when explicit role is removed"
    );
    assert_eq!(
        update.nodes[1].1.role(),
        Role::Blockquote,
        "<div> should have the new explicit role"
    );
    assert_eq!(
        update.nodes[2].1.role(),
        Role::GenericContainer,
        "<aside> should use the explicit role instead of the implicit role"
    );
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 3);
    assert_eq!(children[0].role(), Role::Blockquote);
    assert_eq!(children[1].role(), Role::GenericContainer);
    assert_eq!(children[2].role(), Role::Main);
}

#[test]
fn test_accessibility_partial_subtree_move_and_delete() {
    let url = "data:text/html,<!DOCTYPE html>\
               <header id='header'>\
                 <div id='div'>\
                   <h1 id='h1'>This is an h1</h1>\
                   <p id='p'>This is a paragraph</p>\
                 </div>\
               </header>\
               <article id='article'><h2 id='h2'>This is an h2</h2></article>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 2);
    let header = children[0];
    assert_eq!(header.role(), Role::Banner);
    let h1 = find_all_matching_nodes_in_tree_order(header, |node| node.role() == Role::Heading)[0];
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));
    let _p = find_all_matching_nodes_in_tree_order(header, |node| node.role() == Role::Paragraph)
        .pop()
        .expect("Should be exactly one Paragraph node");

    let article = children[1];
    assert_eq!(article.role(), Role::Article);
    let h2 = find_all_matching_nodes_in_tree_order(article, |node| node.role() == Role::Heading)[0];
    assert_eq!(h2.label(), Some("This is an h2".to_owned()));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "article.moveBefore(div, h2);\
         article.moveBefore(h1, div);\
         p.remove();\
         header.remove();",
    );

    let root = apply_single_update(&servo_test, delegate, &mut tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let article = children[0];
    assert_eq!(article.role(), Role::Article);
    let children: Vec<accesskit_consumer::NodeRef> = article.children().collect();
    assert_eq!(children.len(), 3);
    let h1 = children[0];
    assert_eq!(h1.role(), Role::Heading);
    assert_eq!(h1.label(), Some("This is an h1".to_owned()));
    let div = children[1];
    assert_eq!(div.role(), Role::GenericContainer);
    let h2 = children[2];
    assert_eq!(h2.role(), Role::Heading);
    assert_eq!(h2.label(), Some("This is an h2".to_owned()));
}

#[test]
fn test_accessibility_children_of_heading_change() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h2>Activating accessibility for a <code>WebView</code></h2>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let heading = children[0];
    assert_eq!(heading.role(), Role::Heading);
    assert_eq!(
        heading.label(),
        Some("Activating accessibility for a WebView".to_owned())
    );
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 2);
    assert_eq!(heading_children[0].role(), Role::Label);
    assert_eq!(heading_children[1].role(), Role::Code);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('code').remove();",
    );

    let root = apply_single_update(&servo_test, delegate, &mut tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Heading should still be in the tree");
    assert_eq!(
        heading.label(),
        Some("Activating accessibility for a".to_owned())
    );
}

#[test]
fn test_accessibility_descendants_of_heading_change() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1>We really <em>really <strong>really</strong></em> like owls</h1>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let heading = children[0];
    assert_eq!(heading.role(), Role::Heading);
    assert_eq!(
        heading.label(),
        Some("We really really really like owls".to_owned())
    );
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 3);
    assert_eq!(heading_children[0].role(), Role::Label);
    assert_eq!(heading_children[1].role(), Role::Emphasis);
    assert_eq!(heading_children[2].role(), Role::Label);

    let em = heading_children[1];
    assert_eq!(em.children().collect::<Vec<_>>().len(), 2);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('strong').remove();",
    );

    let root = apply_single_update(&servo_test, delegate, &mut tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Heading should still be in the tree");
    assert_eq!(
        heading.label(),
        Some("We really really like owls".to_owned())
    );
}

#[test]
fn test_accessibility_bounds() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div id='box' style='position:absolute;left:10px;top:20px;\
               width:100px;height:50px'></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let scroll_view = find_first_matching_node(tree.state().root(), |node| {
        node.role() == Role::ScrollView
    })
    .expect(
        "Tree should include a scroll view corresponding to the WebView. (covers whole viewport)",
    );
    assert_rect_eq(
        scroll_view
            .raw_bounds()
            .expect("WebView node should have bounds"),
        Rect::new(0.0, 0.0, TEST_VIEWPORT_SIZE, TEST_VIEWPORT_SIZE),
    );

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_eq!(div.data().html_tag(), Some("div"));

    // No transforms between div and container; bounds are viewport-relative CSS pixels
    let expected = Rect::new(10.0, 20.0, 110.0, 70.0);
    assert_rect_eq(div.raw_bounds().expect("div should have bounds"), expected);
    assert_rect_eq(
        div.bounding_box().expect("div should have a bounding box"),
        expected,
    );
}

#[test]
fn test_accessibility_display_contents_bounds_union_rendered_children() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='host' style='display:contents'>                   <div style='position:absolute;left:10px;top:20px;width:30px;height:40px'></div>                   <div style='position:absolute;left:50px;top:10px;width:20px;height:20px'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("display contents host should union rendered child bounds"),
        Rect::new(10.0, 10.0, 70.0, 60.0),
    );
}

#[test]
fn test_accessibility_display_contents_bounds_include_generated_content() {
    let url = "data:text/html,<!DOCTYPE html>               <style>%23host::before{content:'x';position:absolute;left:10px;top:20px;width:30px;height:40px}</style>               <body style='margin:0'><div id='host' style='display:contents'><div style='position:absolute;left:0;top:0;width:10px;height:10px'></div></div></body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("display contents host should include generated geometry"),
        Rect::new(0.0, 0.0, 40.0, 60.0),
    );
}

#[test]
fn test_accessibility_display_contents_generated_only_host_is_exposed() {
    let url = "data:text/html,<!DOCTYPE html>               <style>%23host::before{content:'x';position:absolute;left:10px;top:20px;width:30px;height:40px}</style>               <body style='margin:0'><div id='host' style='display:contents'></div></body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("generated-only display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("generated-only host should use generated geometry"),
        Rect::new(10.0, 20.0, 40.0, 60.0),
    );
}

#[test]
fn test_accessibility_display_contents_bounds_include_nested_generated_content() {
    let url = "data:text/html,<!DOCTYPE html>               <style>%23inner::before{content:'x';position:absolute;left:100px;top:100px;width:20px;height:30px}</style>               <body style='margin:0'>                 <div id='outer' style='display:contents'>                   <div id='inner' style='position:absolute;left:0;top:0;width:10px;height:10px'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("outer display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("outer host should include nested generated geometry"),
        Rect::new(0.0, 0.0, 120.0, 130.0),
    );
}

#[test]
fn test_accessibility_display_contents_bounds_include_nested_out_of_flow_descendants() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='outer' style='display:contents'>                   <div id='inner' style='position:absolute;left:0;top:0;width:10px;height:10px'>                     <div style='position:absolute;left:100px;top:100px;width:20px;height:30px'></div>                   </div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("outer display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("outer host should include nested out-of-flow descendants"),
        Rect::new(0.0, 0.0, 120.0, 130.0),
    );
}

#[test]
fn test_accessibility_display_contents_bounds_update_for_descendant_geometry() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='outer' style='display:contents'>                   <div id='inner' style='position:absolute;left:0;top:0;width:10px;height:10px'>                     <div id='grandchild' style='position:absolute;left:0;top:0;width:10px;height:10px'></div>                   </div>                 </div>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const grandchild=document.getElementById('grandchild');grandchild.style.left='100px';grandchild.style.top='100px';grandchild.style.width='20px';grandchild.style.height='30px'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("outer display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("outer host should update for descendant geometry"),
        Rect::new(0.0, 0.0, 120.0, 130.0),
    );
}

#[test]
fn test_accessibility_display_contents_bounds_update_for_generated_geometry() {
    let url = "data:text/html,<!DOCTYPE html>               <style>.one::before{content:'x';position:absolute;left:0;top:0;width:10px;height:10px}.two::before{content:'x';position:absolute;left:100px;top:100px;width:20px;height:30px}</style>               <body style='margin:0'>                 <div id='outer' style='display:contents'>                   <div id='inner' class='one' style='position:absolute;left:0;top:0;width:10px;height:10px'></div>                 </div>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('inner').className='two';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let host = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("outer display contents host should be exposed");

    assert_rect_eq(
        host.bounding_box()
            .expect("outer host should update for generated geometry"),
        Rect::new(0.0, 0.0, 120.0, 130.0),
    );
}

#[test]
fn test_accessibility_css_transform_translation() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='position:absolute;left:10px;top:20px;                 width:100px;height:50px;transform:translate(30px, 40px)'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_rect_eq(
        div.raw_bounds().expect("div should have raw bounds"),
        Rect::new(10.0, 20.0, 110.0, 70.0),
    );
    assert_eq!(
        div.direct_transform(),
        Affine::translate((30.0, 40.0))
    );
    assert_rect_eq(
        div.bounding_box().expect("div should have transformed bounds"),
        Rect::new(40.0, 60.0, 140.0, 110.0),
    );
}

#[test]
fn test_accessibility_css_transform_origin() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='position:absolute;left:100px;top:200px;                 width:100px;height:50px;transform:rotate(90deg)'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_rect_eq(
        div.raw_bounds().expect("div should have raw bounds"),
        Rect::new(100.0, 200.0, 200.0, 250.0),
    );
    assert_rect_eq(
        div.bounding_box().expect("div should have rotated bounds"),
        Rect::new(125.0, 175.0, 175.0, 275.0),
    );
}

#[test]
fn test_accessibility_rotate_x_transform_projects_to_affine_bounds() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='position:absolute;left:10px;top:20px;                 width:100px;height:50px;transform-origin:0 0;transform:rotateX(60deg)'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_rect_eq(
        div.bounding_box()
            .expect("rotateX should project to affine accessibility bounds"),
        Rect::new(10.0, 20.0, 110.0, 45.0),
    );
}

#[test]
fn test_accessibility_rotate_y_transform_projects_to_affine_bounds() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='position:absolute;left:10px;top:20px;                 width:100px;height:50px;transform-origin:0 0;transform:rotateY(60deg)'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_rect_eq(
        div.bounding_box()
            .expect("rotateY should project to affine accessibility bounds"),
        Rect::new(10.0, 20.0, 60.0, 70.0),
    );
}

#[test]
fn test_accessibility_constant_perspective_transform_scales_affine_bounds() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='position:absolute;left:10px;top:20px;                 width:100px;height:50px;transform-origin:0 0;                 transform:perspective(3px) translateZ(1px)'></div>               </body>";
    let (servo_test, _delegate, webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_rect_eq(
        div.bounding_box()
            .expect("constant-denominator perspective should produce affine bounds"),
        Rect::new(10.0, 20.0, 160.0, 95.0),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('box').getBoundingClientRect().width",
        ),
        150.0,
    );
}

#[test]
fn test_accessibility_parent_perspective_scales_translate_z_child() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='host' style='width:100px;height:100px;perspective:3px'>                   <div id='box' style='width:100px;height:50px;transform:translateZ(1px)'></div>                 </div>               </body>";
    let (servo_test, _delegate, webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");

    assert_rect_eq(
        child
            .bounding_box()
            .expect("parent perspective should scale the translated child"),
        Rect::new(-25.0, -25.0, 125.0, 50.0),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.querySelector('#host > div').getBoundingClientRect().width",
        ),
        150.0,
    );
}

#[test]
fn test_accessibility_parent_perspective_uses_host_perspective_origin() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='host' style='position:absolute;left:10px;top:20px;width:200px;height:150px;perspective:5px'>                   <div id='box' style='margin-left:20px;margin-top:30px;width:40px;height:20px;transform:translateZ(1px)'></div>                 </div>               </body>";
    let (servo_test, _delegate, webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");

    assert_rect_eq(
        child
            .bounding_box()
            .expect("parent perspective should scale around the host perspective origin"),
        Rect::new(10.0, 38.75, 60.0, 63.75),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.querySelector('#host > div').getBoundingClientRect().x",
        ),
        10.0,
    );
}

#[test]
fn test_accessibility_parent_perspective_keeps_untransformed_child_flat() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div style='width:100px;height:100px;perspective:3px'>                   <div id='box' style='width:100px;height:50px'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");

    assert_eq!(child.direct_transform(), Affine::IDENTITY);
    assert_rect_eq(
        child.bounding_box().expect("untransformed child should remain flat"),
        Rect::new(0.0, 0.0, 100.0, 50.0),
    );
}

#[test]
fn test_accessibility_dynamic_parent_perspective_updates_child_bounds() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='host' style='width:100px;height:100px'>                   <div id='box' style='width:100px;height:50px;transform:translateZ(1px)'></div>                 </div>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");
    assert_rect_eq(
        child.bounding_box().expect("child should initially be flat"),
        Rect::new(0.0, 0.0, 100.0, 50.0),
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "host.style.perspective = '3px'",
    );
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");
    assert_rect_eq(
        child
            .bounding_box()
            .expect("dynamic parent perspective should scale child bounds"),
        Rect::new(-25.0, -25.0, 125.0, 50.0),
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "host.style.perspective = 'none'",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");
    assert_rect_eq(
        child
            .bounding_box()
            .expect("removing parent perspective should restore flat bounds"),
        Rect::new(0.0, 0.0, 100.0, 50.0),
    );
}

#[test]
fn test_accessibility_parent_perspective_does_not_cross_flattening_transform() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div style='width:100px;height:100px;perspective:3px'>                   <div style='width:50px;height:50px;transform:translate(10px,20px)'>                     <div id='box' style='width:20px;height:10px;transform:translateZ(1px)'></div>                   </div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(2).expect("nested child container should be exposed");

    assert_rect_eq(
        child
            .bounding_box()
            .expect("flattening intermediate transform should block parent perspective"),
        Rect::new(10.0, 20.0, 30.0, 30.0),
    );
}

#[test]
fn test_accessibility_parent_perspective_rotate_x_is_projective() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div style='width:100px;height:100px;perspective:300px'>                   <div id='box' style='width:100px;height:50px;transform:rotateX(60deg)'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let child = containers.get(1).expect("child container should be exposed");

    assert_eq!(child.direct_transform(), Affine::IDENTITY);
}

#[test]
fn test_accessibility_nonaffine_projective_transform_remains_omitted() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='width:100px;height:50px;                 transform:matrix3d(1,0,0,0.001,0,1,0,0,0,0,1,0,0,0,0,1)'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_eq!(div.direct_transform(), Affine::IDENTITY);
}

#[test]
fn test_accessibility_nested_css_transforms_compose() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='outer' style='position:absolute;left:100px;top:100px;                 width:100px;height:100px;transform:translate(10px, 20px)'>                   <div id='inner' style='width:50px;height:50px;                   transform:translate(5px, 7px)'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let outer = containers.first().expect("outer container should be exposed");
    let inner = containers.get(1).expect("inner container should be exposed");

    assert_rect_eq(
        outer
            .bounding_box()
            .expect("outer should have transformed bounds"),
        Rect::new(110.0, 120.0, 210.0, 220.0),
    );
    assert_eq!(inner.direct_transform(), Affine::translate((5.0, 7.0)));
    assert_rect_eq(
        inner
            .bounding_box()
            .expect("inner should have transformed bounds"),
        Rect::new(115.0, 127.0, 165.0, 177.0),
    );
}

#[test]
fn test_accessibility_untransformed_child_does_not_reapply_parent_transform() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='outer' style='position:absolute;left:100px;top:100px;                 width:100px;height:100px;transform:translate(10px, 20px)'>                   <div id='inner' style='width:50px;height:50px'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let inner = containers.get(1).expect("inner container should be exposed");

    assert_eq!(inner.direct_transform(), Affine::IDENTITY);
    assert_rect_eq(
        inner
            .bounding_box()
            .expect("inner should inherit only its parent's transform"),
        Rect::new(110.0, 120.0, 160.0, 170.0),
    );
}

#[test]
fn test_accessibility_inline_transform_does_not_apply() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <span id='inline' style='transform:translate(30px, 40px)'>text</span>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let span = find_first_matching_node(root, |node| node.data().html_tag() == Some("span"))
        .expect("Document should contain a span");

    assert_eq!(span.direct_transform(), Affine::IDENTITY);
}

#[test]
fn test_accessibility_individual_transform_properties() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='width:100px;height:50px;                 translate:30px 40px'></div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");

    assert_eq!(div.direct_transform(), Affine::translate((30.0, 40.0)));
    assert_rect_eq(
        div.bounding_box().expect("div should have translated bounds"),
        Rect::new(30.0, 40.0, 130.0, 90.0),
    );
}

#[test]
fn test_accessibility_nested_rotation_and_translation_compose() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='outer' style='position:absolute;left:100px;top:100px;                 width:100px;height:100px;transform:rotate(90deg);transform-origin:0 0'>                   <div id='inner' style='width:50px;height:50px;                   transform:translate(10px, 20px)'></div>                 </div>               </body>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let containers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::GenericContainer
    });
    let inner = containers.get(1).expect("inner container should be exposed");

    assert_rect_eq(
        inner
            .bounding_box()
            .expect("inner should compose parent rotation and local translation"),
        Rect::new(30.0, 110.0, 80.0, 160.0),
    );
}

#[test]
fn test_accessibility_dynamic_css_transform_updates() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='box' style='width:100px;height:50px'></div>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "box.style.transform = 'translate(30px, 40px)'",
    );
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");
    assert_rect_eq(
        div.bounding_box().expect("div should have translated bounds"),
        Rect::new(30.0, 40.0, 130.0, 90.0),
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "box.style.transform = 'none'",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = find_first_matching_node(root, |node| node.data().html_tag() == Some("div"))
        .expect("Document should contain a div");
    assert_eq!(div.direct_transform(), Affine::IDENTITY);
    assert_rect_eq(
        div.bounding_box().expect("div should have untransformed bounds"),
        Rect::new(0.0, 0.0, 100.0, 50.0),
    );
}

#[test]
fn test_accessibility_css_transform_composes_with_scroll() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <article style='width:80px;height:50px;transform:scale(2);transform-origin:0 0'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("article should have transformed bounds"),
        Rect::new(0.0, 0.0, 160.0, 100.0),
    );

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 500);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("article should compose CSS and scroll transforms"),
        Rect::new(0.0, -500.0, 160.0, -400.0),
    );
}

#[test]
fn test_accessibility_sticky_position_composes_with_scroll() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <div style='height:50px'></div>                   <article style='position:sticky;top:0;width:80px;height:20px'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article.bounding_box().expect("article should have initial bounds"),
        Rect::new(0.0, 50.0, 80.0, 70.0),
    );

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky article should remain at the scrollport top"),
        Rect::new(0.0, 0.0, 80.0, 20.0),
    );

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 0);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky article should return to its unstuck position"),
        Rect::new(0.0, 50.0, 80.0, 70.0),
    );
}

#[test]
fn test_accessibility_dynamic_sticky_position_updates() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <div style='height:50px'></div>                   <article id='sticky' style='width:80px;height:20px'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("static article should scroll normally"),
        Rect::new(0.0, -50.0, 80.0, -30.0),
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "sticky.style.position = 'sticky'; sticky.style.top = '0px';",
    );
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("newly sticky article should move to the scrollport top"),
        Rect::new(0.0, 0.0, 80.0, 20.0),
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "sticky.style.position = 'static';",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("newly static article should scroll normally again"),
        Rect::new(0.0, -50.0, 80.0, -30.0),
    );
}

#[test]
fn test_accessibility_sticky_owner_survives_spatial_tree_rebuild() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <div id='before' style='width:10px;height:10px'></div>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <article style='position:sticky;top:0;width:80px;height:20px'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "before.style.transform = 'translate(1px, 0)';",
    );
    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky article should resolve its owner after a spatial rebuild"),
        Rect::new(0.0, 10.0, 80.0, 30.0),
    );
}

#[test]
fn test_accessibility_sticky_position_composes_with_own_css_transform() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <article style='position:sticky;top:0;width:80px;height:20px;                   transform:translate(10px, 0)'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("transformed sticky article should remain at the scrollport top"),
        Rect::new(10.0, 0.0, 90.0, 20.0),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.querySelector('article').getBoundingClientRect().y -              main.getBoundingClientRect().y",
        ),
        0.0,
    );
}

#[test]
fn test_accessibility_sticky_compensation_composes_outside_own_rotation() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <article style='position:sticky;top:0;width:80px;height:20px;                   transform-origin:0 0;transform:rotate(90deg)'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky compensation should compose outside the rotated element"),
        Rect::new(-20.0, 0.0, 0.0, 80.0),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.querySelector('article').getBoundingClientRect().y -              main.getBoundingClientRect().y",
        ),
        0.0,
    );
}

#[test]
fn test_accessibility_sticky_position_composes_inside_transformed_container() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll'>                   <div style='height:50px'></div>                   <div style='transform:translate(0, 100px)'>                     <article style='position:sticky;top:0;width:80px;height:20px'></article>                     <div style='height:500px'></div>                   </div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky compensation should compose inside the transformed container"),
        Rect::new(0.0, 100.0, 80.0, 120.0),
    );
    assert_js_number(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.querySelector('article').getBoundingClientRect().y -              main.getBoundingClientRect().y",
        ),
        100.0,
    );
}

#[test]
fn test_accessibility_sticky_position_composes_with_transformed_scroller() {
    let url = "data:text/html,<!DOCTYPE html>               <body style='margin:0'>                 <main id='main' style='width:100px;height:100px;overflow:scroll;                 transform:translate(10px, 0)'>                   <article style='position:sticky;top:0;width:80px;height:20px'></article>                   <div style='height:1000px'></div>                 </main>               </body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 100);");
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article
            .bounding_box()
            .expect("sticky article should compose scroller CSS, sticky, and scroll transforms"),
        Rect::new(10.0, 0.0, 90.0, 20.0),
    );
}

#[test]
fn test_accessibility_webview_bounds_updated_after_hidpi_change() {
    let (servo_test, delegate, webview, mut tree) =
        build_webview_and_tree("data:text/html,<!DOCTYPE html>");

    webview.set_hidpi_scale_factor(Scale::new(2.0));

    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let scroll_view =
        find_first_matching_node(tree.state().root(), |node| node.role() == Role::ScrollView)
            .expect("Tree should include a scroll view corresponding to the WebView");
    assert_rect_eq(
        scroll_view
            .raw_bounds()
            .expect("WebView node should have bounds"),
        Rect::new(0.0, 0.0, TEST_VIEWPORT_SIZE / 2.0, TEST_VIEWPORT_SIZE / 2.0),
    );
}

#[test]
fn test_accessibility_text_run_bounds() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1 style='position:absolute;left:0;top:0;margin:0;\
               width:300px;height:40px'>Servo</h1>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_eq!(heading.role(), Role::Heading);
    assert_rect_eq(
        heading.raw_bounds().expect("heading should have bounds"),
        Rect::new(0.0, 0.0, 300.0, 40.0),
    );

    let text_run = find_first_matching_node(heading, |node| {
        matches!(node.role(), Role::TextRun | Role::Label)
    })
    .expect("Heading should contain static text");
    let bounds = text_run
        .raw_bounds()
        .expect("Static text should expose bounds");
    assert!(
        bounds.x0 >= 0.0 && bounds.y0 >= 0.0 && bounds.x1 > bounds.x0 &&
            bounds.y1 > bounds.y0 && bounds.x1 <= 300.0 && bounds.y1 <= 40.0,
        "Static text bounds {bounds:?} should be nonempty and inside the heading"
    );
}

#[test]
fn test_accessibility_wrapped_text_run_bounds_union() {
    let url = "data:text/html,<!DOCTYPE html>               <div style='position:absolute;left:0;top:0;margin:0;width:50px;               font:20px/20px serif'>mm mm mm mm mm mm mm mm</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text_run = find_first_matching_node(root, |node| {
        matches!(node.role(), Role::TextRun | Role::Label)
    })
    .expect("Document should contain static text");
    let bounds = text_run
        .raw_bounds()
        .expect("Wrapped static text should expose bounds");
    assert!(
        bounds.y1 - bounds.y0 >= 40.0,
        "Wrapped text bounds {bounds:?} should span multiple line fragments"
    );
    assert!(
        bounds.x1 - bounds.x0 <= 50.1,
        "Wrapped text bounds {bounds:?} should stay inside the container width"
    );
}

#[test]
fn test_accessibility_bounds_for_display_contents() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div style='position:absolute;left:0;top:0;width:200px;height:30px'>\
               <span style='display:contents'>hello</span></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = root
        .children()
        .next()
        .expect("Root web area should have at least one child.");
    assert_rect_eq(
        div.raw_bounds().expect("div should have bounds"),
        Rect::new(0.0, 0.0, 200.0, 30.0),
    );

    let span = find_first_matching_node(root, |node| node.data().html_tag() == Some("span"))
        .expect("Document should contain the `display: contents` span");
    let span_bounds = span
        .raw_bounds()
        .expect("`display: contents` should expose descendant union bounds");
    let text_run = find_first_matching_node(span, |node| {
        matches!(node.role(), Role::TextRun | Role::Label)
    })
    .expect("The `display: contents` span should contain static text");
    let text_bounds = text_run
        .raw_bounds()
        .expect("The `display: contents` text should expose bounds");
    assert_rect_eq(span_bounds, text_bounds);
}

#[test]
fn test_accessibility_bounds_omitted_for_display_none() {
    // display: none: no geometry, text must not inherit ancestor bounds
    let url = "data:text/html,<!DOCTYPE html>\
               <div style='position:absolute;left:0;top:0;width:200px;height:30px'>\
               <span id='hidden' style='display:none'>hidden</span></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for node in find_all_matching_nodes_in_tree_order(root, |node| {
        node.data().html_tag() == Some("span") || node.role() == Role::TextRun
    }) {
        assert!(
            node.raw_bounds().is_none(),
            "`display: none` content should have no bounds, but {:?} had {:?}",
            node.role(),
            node.raw_bounds()
        );
    }
}

#[test]
fn test_accessibility_bounds_updated_after_relayout() {
    let url = "data:text/html,<!DOCTYPE html>\
               <div id='box' style='position:absolute;left:10px;top:20px;\
               width:100px;height:50px'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = root.children().next().expect("Should have a div child");
    let div_id = div.locate().0; // Maps to layout's NodeId
    assert_rect_eq(
        div.raw_bounds().expect("div should have bounds"),
        Rect::new(10.0, 20.0, 110.0, 70.0),
    );

    // Relayout with geometry changes auto-refreshes accessibility tree
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const box = document.getElementById('box');\
         box.style.left = '30px'; box.style.width = '200px';",
    );

    let update = expect_single_update(&servo_test, delegate);
    assert_eq!(update.nodes.len(), 1);
    let (updated_node_id, updated_node) = &update.nodes[0];
    assert_eq!(*updated_node_id, div_id);
    let expected = Rect::new(30.0, 20.0, 230.0, 70.0);
    assert_rect_eq(updated_node.bounds().expect("div have bounds"), expected);

    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let div = root.children().next().expect("Should have a div child");
    assert_rect_eq(div.raw_bounds().expect("div should have bounds"), expected);
}

#[test]
fn test_accessibility_bounds_updated_after_renderer_scroll() {
    let url = "data:text/html,<!DOCTYPE html>\
               <main style='position:absolute;left:10px;top:100px;\
               width:100px;height:50px'>Target</main>\
               <div style='width:2000px;height:2000px'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    assert_rect_eq(
        main.raw_bounds().expect("main should have bounds"),
        Rect::new(10.0, 100.0, 110.0, 150.0),
    );

    // A positive delta reveals more content at the bottom and right, so this is equivalent to
    // `window.scrollTo(20, 40)`.
    webview.notify_scroll_event(
        Scroll::Delta(WebViewVector::Device(DeviceVector2D::new(20.0, 40.0))),
        WebViewPoint::Device(DevicePoint::new(250.0, 250.0)),
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    let expected = Rect::new(-10.0, 60.0, 90.0, 110.0);
    assert_rect_eq(
        main.bounding_box().expect("main should have bounds"),
        expected,
    );
}

#[test]
fn test_accessibility_bounds_updated_after_script_scroll() {
    let url = "data:text/html,<!DOCTYPE html>\
               <main style='position:absolute;left:10px;top:100px;\
               width:100px;height:50px'>Target</main>\
               <div style='width:2000px;height:2000px'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    assert_rect_eq(
        main.raw_bounds().expect("main should have bounds"),
        Rect::new(10.0, 100.0, 110.0, 150.0),
    );

    // Scrolling the viewport down and to the right shifts every viewport-relative bound up and to
    // the left by the same amount, mirroring `..._after_renderer_scroll` but driven from script.
    let _ = evaluate_javascript(&servo_test, webview.clone(), "window.scrollTo(20, 40);");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    let expected = Rect::new(-10.0, 60.0, 90.0, 110.0);
    assert_rect_eq(
        main.bounding_box().expect("main should have bounds"),
        expected,
    );
}

#[test]
fn test_accessibility_build_initial_tree_after_scroll() {
    let servo_test = build_test();
    let url = "data:text/html,<!DOCTYPE html>\
               <main style='position:absolute;left:10px;top:100px;\
               width:100px;height:50px'>Target</main>\
               <div style='width:2000px;height:2000px'></div>";
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(Url::parse(url).unwrap())
        .build();
    servo_test.spin(|| webview.load_status() != LoadStatus::Complete);

    // A scroll injected before the scene is built is silently dropped, and the
    // tree asserted below would be the one built without it.
    wait_for_webview_scene_to_be_up_to_date(&servo_test, &webview);
    webview.notify_scroll_event(
        Scroll::Delta(WebViewVector::Device(DeviceVector2D::new(20.0, 40.0))),
        WebViewPoint::Device(DevicePoint::new(250.0, 250.0)),
    );
    wait_for_webview_scene_to_be_up_to_date(&servo_test, &webview);

    webview.set_accessibility_active(true);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 2);
    let tree = build_tree(updates);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    let expected = Rect::new(-10.0, 60.0, 90.0, 110.0);
    assert_rect_eq(
        main.bounding_box().expect("main should have bounds"),
        expected,
    );
}

#[test]
fn test_accessibility_unchanged_bounds_are_not_resent() {
    // Absolutely positioned elements; resizing one doesn't affect the other
    let url = "data:text/html,<!DOCTYPE html>\
               <section id='a' style='position:absolute;left:0;top:0;width:10px;height:10px'>\
                 <article id='c'></article>\
               </section>\
               <footer id='b' style='position:absolute;left:100px;top:100px;\
               width:10px;height:10px'></footer>";
    let (servo_test, delegate, webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 2);
    let (node_a, node_b) = (children[0], children[1]);
    assert_rect_eq(
        node_a.raw_bounds().expect("a should have bounds"),
        Rect::new(0.0, 0.0, 10.0, 10.0),
    );
    assert_rect_eq(
        node_b.raw_bounds().expect("b should have bounds"),
        Rect::new(100.0, 100.0, 110.0, 110.0),
    );
    let node_b_id = node_b.locate().0;

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('a').style.width = '50px';",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    let resent_ids: Vec<NodeId> = update.nodes.iter().map(|(id, _)| *id).collect();
    assert!(
        !resent_ids.contains(&node_b_id),
        "A node whose bounds did not change should not be re-serialized, but got {resent_ids:?}"
    );
}

#[test]
fn test_accessibility_bounds_are_computed_for_inline_elements() {
    let url = "data:text/html,<!DOCTYPE html>\
               <h1>We really <em>really <strong>really</strong></em> like owls</h1>";

    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Should be exactly one heading");
    assert_eq!(
        heading.label(),
        Some("We really really really like owls".to_owned())
    );
    assert!(heading.has_bounds());

    let em = find_first_matching_node(heading, |node| node.role() == Role::Emphasis)
        .expect("Heading should have one Emphasis child");
    assert!(em.has_bounds());

    let strong = find_first_matching_node(em, |node| node.role() == Role::Strong)
        .expect("<em> should have one Strong child");
    assert!(strong.has_bounds());
}

#[test]
fn test_accessibility_update_failed_layout_from_layout_root() {
    // Absolutely positioned elements create layout roots during incremental update.
    let url = "data:text/html,<!DOCTYPE html>\
               <section id='a' style='position:absolute;left:0;top:0;width:10px;height:10px'>\
                 <article id='b' style='position:absolute;top:20px;left:20px;\
                                        width:20px;height:20px;'></article>\
               </section>\
               <footer id='c' style='position:absolute;left:100px;top:100px;\
                                     width:10px;height:10px'></footer>";
    let (servo_test, delegate, webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 2);
    let (node_a, node_c) = (children[0], children[1]);
    assert_rect_eq(
        node_a.raw_bounds().expect("a should have bounds"),
        Rect::new(0.0, 0.0, 10.0, 10.0),
    );
    assert_rect_eq(
        node_c.raw_bounds().expect("c should have bounds"),
        Rect::new(100.0, 100.0, 110.0, 110.0),
    );
    let node_a_id = node_a.locate().0;

    let a_children: Vec<_> = node_a.children().collect();
    let node_b = a_children[0];
    assert_rect_eq(
        node_b.raw_bounds().expect("b should have bounds"),
        Rect::new(20.0, 20.0, 40.0, 40.0),
    );
    let node_b_id = node_b.locate().0;

    // Making `b` position: fixed will cause layout from the layout root at `a` to fail, triggering
    // relayout from the root.
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "b.style.position = 'fixed'; \
         b.style.width = '30px'; \
         a.style.width = '50px';",
    );

    let update = expect_single_update(&servo_test, delegate.clone());

    // This test really passes if:
    // a) there's no hang because the accessibility tree never updates, and
    // b) the integrity checks in the accessibility tree pass,
    // but let's check the new bounds anyway.

    assert_eq!(update.nodes.len(), 2);

    let node_a = find_node_matching(&update, |&id, _node| id == node_a_id);
    let node_a_bounds = node_a.bounds().expect("a should have bounds after update");
    assert_rect_eq(node_a_bounds, Rect::new(0.0, 0.0, 50.0, 10.0));

    let node_b = find_node_matching(&update, |&id, _node| id == node_b_id);
    let node_b_bounds = node_b.bounds().expect("b should have bounds after update");
    assert_rect_eq(node_b_bounds, Rect::new(20.0, 20.0, 50.0, 40.0));
}

#[test]
fn test_accessibility_bounds_changed_by_sibling() {
    let url = "data:text/html,<!DOCTYPE HTML>\
               <body style='margin:0;'>\
               <main id=main style='width:100px;height:100px;'></main>\
               <footer id=footer style='width:100px;height:100px;'>Hello</footer>\
               </body>";

    let (servo_test, delegate, webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 2);
    let (main, footer) = (children[0], children[1]);
    assert_rect_eq(
        main.raw_bounds().expect("main should have bounds"),
        Rect::new(0.0, 0.0, 100.0, 100.0),
    );
    assert_rect_eq(
        footer.raw_bounds().expect("footer should have bounds"),
        Rect::new(0.0, 100.0, 100.0, 200.0),
    );
    let main_id = main.locate().0;
    let footer_id = footer.locate().0;

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.style.height = '200px';");

    let update = expect_single_update(&servo_test, delegate.clone());

    let main = find_node_matching(&update, |&id, _node| id == main_id);
    let main_bounds = main.bounds().expect("main should have bounds after update");
    assert_rect_eq(main_bounds, Rect::new(0.0, 0.0, 100.0, 200.0));

    let footer = find_node_matching(&update, |&id, _node| id == footer_id);
    let footer_bounds = footer
        .bounds()
        .expect("footer should have bounds after update");
    assert_rect_eq(footer_bounds, Rect::new(0.0, 200.0, 100.0, 300.0));
}

#[test]
fn test_accessibility_layout_root_node_also_changed() {
    // Absolutely positioned divs create layout roots; if the DOM content of a layout root also
    // changes, we need to make sure both types of damage are handled.
    let url = "data:text/html,<!DOCTYPE html>\
               <article id='a' style='margin:0;position:absolute;left:0;top:0;width:10px;height:10px'>\
                 <p id='c' style='margin:0;width:10px;height:10px'>c</p>\
               </article>\
               <footer id='b' style='position:absolute;left:100px;top:100px;\
                                     width:10px;height:10px'></footer>";

    let (servo_test, delegate, webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 2);
    let (node_a, node_b) = (children[0], children[1]);
    assert_rect_eq(
        node_a.raw_bounds().expect("a should have bounds"),
        Rect::new(0.0, 0.0, 10.0, 10.0),
    );
    let node_a_id = node_a.locate().0;

    assert_rect_eq(
        node_b.raw_bounds().expect("b should have bounds"),
        Rect::new(100.0, 100.0, 110.0, 110.0),
    );

    let node_a_children: Vec<accesskit_consumer::NodeRef> = node_a.children().collect();
    assert_eq!(node_a_children.len(), 1);
    let node_c = node_a_children[0];
    assert_rect_eq(
        node_c.raw_bounds().expect("c should have bounds"),
        Rect::new(0.0, 0.0, 10.0, 10.0),
    );
    let node_c_id = node_c.locate().0;

    // Change a's role, and also c's width. This should mean a has damage both from the DOM change
    // (adding the role attribute), and from layout (as a layout root when layout is changing, due
    // to the change in c).
    let js = "a.setAttribute('role', 'main'); \
         c.style.width = '20px';";
    let _ = evaluate_javascript(&servo_test, webview.clone(), js);

    let update = expect_single_update(&servo_test, delegate);

    // Should be node a (new role), node c (bounds updated).
    assert_eq!(update.nodes.len(), 2);

    // Check that node a's role was indeed changed.
    let node_a_update = find_node_matching(&update, |&id, _node| id == node_a_id);
    assert_eq!(node_a_update.role(), Role::Main);

    // Check that node c's bounds were indeed updated.
    let node_c_update = find_node_matching(&update, |&id, _node| id == node_c_id);
    let node_c_bounds = node_c_update
        .bounds()
        .expect("Node c should have bounds after update");
    assert_rect_eq(node_c_bounds, Rect::new(0.0, 0.0, 20.0, 10.0));
}

#[test]
fn test_accessibility_display_none_change() {
    let url = "data:text/html,<!DOCTYPE html>\
               <style>section.subdued em { display: none }</style>
               <section class='subdued'><h1>We <em>really</em> love the web</h1></section>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Should have a heading");
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 3);
    let em = heading_children[1];
    assert_eq!(em.is_hidden(), true);
    assert_eq!(heading.label(), Some("We love the web".to_owned()));

    // Test that making previously-hidden content visible works correctly.
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('section').removeAttribute('class');",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Heading should still be in the tree");
    // Un-hiding the <em> should change the computed text of the heading
    assert_eq!(heading.label(), Some("We really love the web".to_owned()));
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 3);
    let em = heading_children[1];
    assert_eq!(em.is_hidden(), false);

    // Test that changing a node in a hidden subtree is picked up, even though the node is hidden.
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('section').className = 'subdued';\
         document.querySelector('em').firstChild.appendData(', really');",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Heading should still be in the tree");
    // Hiding the <em> should change the computed text of the heading
    assert_eq!(heading.label(), Some("We love the web".to_owned()));
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 3);
    let em = heading_children[1];
    assert_eq!(em.is_hidden(), true);

    // Make the previously added text content visible to ensure it was added correctly.
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('section').removeAttribute('class');",
    );

    let mut updates = wait_for_min_updates(&servo_test, delegate, 1);
    assert_eq!(updates.len(), 1);
    let update = updates.pop().expect("Guaranteed by assert above");
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let heading = find_first_matching_node(root, |node| node.role() == Role::Heading)
        .expect("Heading should still be in the tree");
    // Un-hiding the <em> should change the computed text of the heading, and the new text should be
    // present
    assert_eq!(
        heading.label(),
        Some("We really, really love the web".to_owned())
    );
    let heading_children: Vec<_> = heading.children().collect();
    assert_eq!(heading_children.len(), 3);
    let em = heading_children[1];
    assert_eq!(em.is_hidden(), false);
}

#[test]
fn test_accessibility_display_none_change_scroll() {
    let url = "data:text/html,<!DOCTYPE html>\
               <body style='margin:0;'>\
                  <main id='main' style='width:1000px;height:100px;\
                                         overflow:scroll'>\
                    <article style='width:1000px;height:50px;'></article>\
                    <div style='width:1000px;height:2000px'></div>\
                    <aside id='aside' style='width:1000px;height:50px;'></aside>\
                  </main>\
               </body>";

    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let main = find_first_matching_node(root, |node| node.role() == Role::Main)
        .expect("Document should contain a main element");
    let main_id = main.locate().0;
    assert_rect_eq(
        main.bounding_box().expect("main should have bounds"),
        Rect::new(0.0, 0.0, 1000.0, 100.0),
    );

    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    let article_id = article.locate().0;
    assert_rect_eq(
        article.bounding_box().expect("article should have bounds"),
        Rect::new(0.0, 0.0, 1000.0, 50.0),
    );

    let div = find_first_matching_node(root, |node| node.role() == Role::GenericContainer)
        .expect("Document should contain a div");
    let div_id = div.locate().0;

    let aside = find_first_matching_node(root, |node| node.role() == Role::Complementary)
        .expect("Document should contain an aside");
    assert_rect_eq(
        aside.bounding_box().expect("aside should have bounds"),
        Rect::new(0.0, 2050.0, 1000.0, 2100.0),
    );
    let aside_id = aside.locate().0;

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "aside.style.display = 'none';",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    assert_eq!(
        update.nodes.len(),
        2,
        "<aside> and the scroller range should be updated"
    );
    let _ = find_node_matching(&update, |id, _node| id == &aside_id);
    let main_data = find_node_matching(&update, |id, _node| id == &main_id);
    assert_eq!(main_data.scroll_y_min(), Some(0.0));
    assert_eq!(main_data.scroll_y_max(), Some(1950.0));

    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let aside = find_first_matching_node(root, |node| node.role() == Role::Complementary)
        .expect("Aside should stil be present");
    assert_eq!(aside.is_hidden(), true);
    assert_eq!(aside.bounding_box(), None);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "main.scrollTo(0, 500);");

    let update = expect_single_update(&servo_test, delegate.clone());
    assert_eq!(
        update.nodes.len(),
        3,
        "only the scroller, <article>, and <div> should be updated"
    );
    let main_data = find_node_matching(&update, |id, _node| id == &main_id);
    assert_eq!(main_data.scroll_x(), Some(0.0));
    assert_eq!(main_data.scroll_y(), Some(500.0));
    assert_eq!(main_data.scroll_y_min(), Some(0.0));
    assert_eq!(main_data.scroll_y_max(), Some(1950.0));
    let transform = Affine::translate((0.0, -500.0));
    let article_data = find_node_matching(&update, |id, _node| id == &article_id);
    assert_eq!(article_data.transform(), Some(&transform));
    let div_data = find_node_matching(&update, |id, _node| id == &div_id);
    assert_eq!(div_data.transform(), Some(&transform));

    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let article = find_first_matching_node(root, |node| node.role() == Role::Article)
        .expect("Document should contain an article");
    assert_rect_eq(
        article.bounding_box().expect("article should have bounds"),
        Rect::new(0.0, -500.0, 1000.0, -450.0),
    );
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "aside.style.removeProperty('display');",
    );

    let update = expect_single_update(&servo_test, delegate);
    assert_eq!(
        update.nodes.len(),
        2,
        "<aside> and the scroller range should be updated"
    );
    let main_data = find_node_matching(&update, |id, _node| id == &main_id);
    assert_eq!(main_data.scroll_y_max(), Some(2000.0));
    let aside_data = find_node_matching(&update, |id, _node| id == &aside_id);
    assert_eq!(aside_data.transform(), Some(&transform));

    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let aside = find_first_matching_node(root, |node| node.role() == Role::Complementary)
        .expect("Document should contain an aside");
    assert_eq!(aside.is_hidden(), false);
    assert_rect_eq(
        aside.bounding_box().expect("aside should have bounds"),
        Rect::new(0.0, 1550.0, 1000.0, 1600.0),
    );
}

#[test]
fn test_accessibility_clips_children() {
    let url = "data:text/html,<!DOCTYPE html><main id='clipped' style='overflow-x:hidden'><div>content</div></main>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_clips = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let main = find_first_matching_node(root, |node| node.role() == Role::Main)
            .expect("Main should be exposed");
        assert_eq!(main.data().clips_children(), expected);
    };
    assert_clips(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('clipped').style.overflowX='visible';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_clips(&tree, false);
}

#[test]
fn test_accessibility_scroll_ranges() {
    let url = "data:text/html,<!DOCTYPE html><body style='margin:0'><main id='scroller' style='width:200px;height:100px;overflow-y:scroll'><div id='content' style='height:1000px'></div></main></body>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_range = |tree: &accesskit_consumer::Tree, maximum| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let scroller = find_first_matching_node(root, |node| node.role() == Role::Main)
            .expect("Scroller should be exposed");
        assert_eq!(scroller.data().scroll_y(), Some(0.0));
        assert_eq!(scroller.data().scroll_y_min(), Some(0.0));
        assert_eq!(scroller.data().scroll_y_max(), Some(maximum));
    };
    assert_range(&tree, 900.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('content').style.height='500px';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_range(&tree, 400.0);
}

#[test]
fn test_accessibility_clickable_roles_and_actions() {
    let url = "data:text/html,<!DOCTYPE html>               <a href='%23target'>Example link</a><button>Press me</button>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let link = find_first_matching_node(root.clone(), |node| node.role() == Role::Link)
        .expect("Tree should include the link");
    assert_eq!(link.label(), Some("Example link".to_owned()));
    assert!(link.data().supports_action(Action::Click));

    let button = find_first_matching_node(root, |node| node.role() == Role::Button)
        .expect("Tree should include the button");
    assert_eq!(button.label(), Some("Press me".to_owned()));
    assert!(button.data().supports_action(Action::Click));
}

#[test]
fn test_accessibility_focus_actions_for_focusable_elements() {
    let url = "data:text/html,<!DOCTYPE html><a href='%23target' aria-label='Link focus'>link</a><button aria-label='Button focus'>button</button><input type='checkbox' aria-label='Checkbox focus'><select aria-label='Select focus'></select><textarea aria-label='Area focus'></textarea><div role='button' tabindex='0' aria-label='Tab focus'>tab</div><div role='button' tabindex='-1' aria-label='Negative focus'>negative</div><div contenteditable='true' aria-label='Edit focus'>edit</div><button id='disabled' aria-label='Disabled focus' disabled>disabled</button><fieldset disabled><button aria-label='Inherited disabled focus'>inherited</button></fieldset><div role='button' tabindex='0' aria-disabled='true' aria-label='ARIA disabled focus'>aria</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    macro_rules! find_by_label {
        ($tree:expr, $label:expr) => {{
            let root = assert_tree_structure_and_get_root_web_area($tree);
            find_first_matching_node(root, |node| node.label().as_deref() == Some($label))
                .expect("Control should be exposed")
        }};
    }
    for label in [
        "Link focus",
        "Button focus",
        "Checkbox focus",
        "Select focus",
        "Area focus",
        "Tab focus",
        "Negative focus",
        "Edit focus",
    ] {
        assert!(
            find_by_label!(&tree, label).data().supports_action(Action::Focus),
            "{label} should support accessibility focus"
        );
    }
    for label in ["Disabled focus", "Inherited disabled focus", "ARIA disabled focus"] {
        assert!(
            find_by_label!(&tree, label).data().is_disabled(),
            "{label} should expose disabled state"
        );
    }
    assert!(
        !find_by_label!(&tree, "Disabled focus")
            .data()
            .supports_action(Action::Focus)
    );
    assert!(
        !find_by_label!(&tree, "Inherited disabled focus")
            .data()
            .supports_action(Action::Focus)
    );
    assert!(
        find_by_label!(&tree, "ARIA disabled focus")
            .data()
            .supports_action(Action::Focus),
        "aria-disabled alone should not remove DOM focusability"
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('disabled').removeAttribute('disabled');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let disabled_node = find_by_label!(&tree, "Disabled focus");
    assert!(disabled_node.data().supports_action(Action::Focus));
    assert!(!disabled_node.data().is_disabled());
}

#[test]
fn test_accessibility_aria_hidden() {
    let url = "data:text/html,<!DOCTYPE html><div id='region' aria-hidden='true'><button>Hidden</button></div><button>Visible</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_region_hidden = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let region = find_first_matching_node(root, |node| {
            node.data().html_tag() == Some("div")
        })
        .expect("Region should be exposed");
        assert_eq!(region.is_hidden(), expected);
    };
    assert_region_hidden(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('region').removeAttribute('aria-hidden');",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.data().html_tag() == Some("div") && !node.is_hidden()
        })
        .is_some()
    });
    assert_region_hidden(&tree, false);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('region').setAttribute('aria-hidden','true');",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.data().html_tag() == Some("div") && node.is_hidden()
        })
        .is_some()
    });
    assert_region_hidden(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#region button').textContent='Updated';",
    );
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('region').removeAttribute('aria-hidden');",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = tree.state().root();
        let region_visible = find_first_matching_node(root, |node| {
            node.data().html_tag() == Some("div") && !node.is_hidden()
        })
        .is_some();
        let updated = find_first_matching_node(root, |node| {
            node.role() == Role::Button && node.label().as_deref() == Some("Updated")
        })
        .is_some();
        region_visible && updated
    });
    assert_region_hidden(&tree, false);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let updated = find_first_matching_node(root, |node| {
        node.role() == Role::Button && node.label().as_deref() == Some("Updated")
    });
    assert!(updated.is_some(), "Hidden-subtree text should refresh when unhidden");
}

#[test]
fn test_accessibility_heading_level_overrides() {
    let url = "data:text/html,<!DOCTYPE html><h1 id='native'>Native</h1><h3 aria-level='5'>Override</h3><div id='custom' role='heading'>Custom</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_heading_level = |tree: &accesskit_consumer::Tree, label, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let heading = find_first_matching_node(root, |node| {
            node.role() == Role::Heading && node.label().as_deref() == Some(label)
        })
        .unwrap_or_else(|| panic!("Heading {label} should be exposed"));
        assert_eq!(heading.level(), expected);
    };
    assert_heading_level(&tree, "Native", Some(0));
    assert_heading_level(&tree, "Override", Some(4));
    assert_heading_level(&tree, "Custom", Some(1));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('native').setAttribute('aria-level','6');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_heading_level(&tree, "Native", Some(4));
}

#[test]
fn test_accessibility_aria_current() {
    let url = "data:text/html,<!DOCTYPE html><a id='current' href='%23a' aria-current='page'>Current</a><a href='%23b' aria-current='unknown'>Fallback</a>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_link_current = |tree: &accesskit_consumer::Tree, label, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let link = find_first_matching_node(root, |node| {
            node.role() == Role::Link && node.label().as_deref() == Some(label)
        })
        .unwrap_or_else(|| panic!("Link {label} should be exposed"));
        assert_eq!(link.aria_current(), expected);
    };
    assert_link_current(&tree, "Current", Some(AriaCurrent::Page));
    assert_link_current(&tree, "Fallback", Some(AriaCurrent::True));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('current').setAttribute('aria-current','step');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_link_current(&tree, "Current", Some(AriaCurrent::Step));
}

#[test]
fn test_accessibility_aria_haspopup() {
    let url = "data:text/html,<!DOCTYPE html><button id='popup' aria-haspopup='true'>Menu</button><button aria-haspopup='dialog'>Dialog</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_button_popup = |tree: &accesskit_consumer::Tree, label, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let button = find_first_matching_node(root, |node| {
            node.role() == Role::Button && node.label().as_deref() == Some(label)
        })
        .unwrap_or_else(|| panic!("Button {label} should be exposed"));
        assert_eq!(button.has_popup(), expected);
    };
    assert_button_popup(&tree, "Menu", Some(HasPopup::Menu));
    assert_button_popup(&tree, "Dialog", Some(HasPopup::Dialog));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('popup').setAttribute('aria-haspopup','listbox');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_button_popup(&tree, "Menu", Some(HasPopup::Listbox));
}

#[test]
fn test_accessibility_aria_keyshortcuts() {
    let url = "data:text/html,<!DOCTYPE html><button id='save' aria-keyshortcuts='Control+S'>Save</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_shortcut = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let button = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(button.data().keyboard_shortcut(), expected);
    };
    assert_shortcut(&tree, Some("Control+S"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('save').setAttribute('aria-keyshortcuts','Meta+S');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_shortcut(&tree, Some("Meta+S"));
}

#[test]
fn test_accessibility_accesskey() {
    let url = "data:text/html,<!DOCTYPE html><button id='save' accesskey='s'>Save</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_access_key = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let button = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(button.data().access_key(), expected);
    };
    assert_access_key(&tree, Some("s"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('save').setAttribute('accesskey','Control+Alt+S');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_access_key(&tree, Some("Control+Alt+S"));
}

#[test]
fn test_accessibility_in_page_link_target() {
    let url = "data:text/html,<!DOCTYPE html><a id='jump' href='%23target'>Jump</a><h2 id='target'>Target</h2>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_target = |tree: &accesskit_consumer::Tree, expect_target: bool| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let link = find_first_matching_node(root, |node| node.role() == Role::Link)
            .expect("Link should be exposed");
        let target = find_first_matching_node(root, |node| node.role() == Role::Heading)
            .expect("Heading should be exposed");
        assert_eq!(
            link.data().in_page_link_target(),
            expect_target.then(|| target.locate().0)
        );
    };
    assert_target(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('jump').setAttribute('href','#missing');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_target(&tree, false);
}

#[test]

fn test_accessibility_aria_autocomplete() {
    let url = "data:text/html,<!DOCTYPE html><input id='box' aria-autocomplete='both'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_autocomplete = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let input = find_first_matching_node(root, |node| node.role() == Role::TextInput)
            .expect("Input should be exposed");
        assert_eq!(input.data().auto_complete(), expected);
    };
    assert_autocomplete(&tree, Some(AutoComplete::Both));
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('box').setAttribute('aria-autocomplete','list');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_autocomplete(&tree, Some(AutoComplete::List));
}

#[test]
fn test_accessibility_datalist_combobox() {
    let url = "data:text/html,<!DOCTYPE html><datalist id='cities'><option value='Paris'>Paris</option></datalist><div id='notdatalist'></div><input id='text' type='text' list='cities'><input id='search' type='search' list='cities'><input id='tel' type='tel' list='cities'><input id='url' type='url' list='cities'><input id='email' type='email' list='cities'><input id='bogus' type='bogus' list='cities'><input id='number' type='number' list='cities'><input id='missing' type='text' list='late'><input id='nondata' type='text' list='notdatalist'><input id='plain' type='text'><input id='explicit' type='text' list='cities' aria-autocomplete='both'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    fn input_node<'tree>(
        tree: &'tree accesskit_consumer::Tree,
        id: &str,
    ) -> accesskit_consumer::NodeRef<'tree> {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.data().html_id() == Some(id))
            .unwrap_or_else(move || panic!("input {id} should be exposed"))
    }
    for id in ["text", "search", "tel", "url", "email", "bogus"] {
        let input = input_node(&tree, id);
        assert_eq!(input.role(), Role::ComboBox, "{id}");
        assert_eq!(
            input.data().auto_complete(),
            Some(AutoComplete::List),
            "{id}"
        );
        assert_eq!(input.data().has_popup(), Some(HasPopup::Listbox), "{id}");
    }
    for (id, role) in [
        ("number", Role::SpinButton),
        ("missing", Role::TextInput),
        ("nondata", Role::TextInput),
        ("plain", Role::TextInput),
    ] {
        let input = input_node(&tree, id);
        assert_eq!(input.role(), role, "{id}");
        assert_eq!(input.data().auto_complete(), None, "{id}");
    }
    assert_eq!(
        input_node(&tree, "explicit").data().auto_complete(),
        Some(AutoComplete::Both)
    );
    assert_eq!(input_node(&tree, "text").data().is_expanded(), Some(false));
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let datalist = find_first_matching_node(root.clone(), |node| {
        node.data().html_id() == Some("cities")
    })
    .expect("hidden datalist should be serialized");
    assert_eq!(datalist.role(), Role::ListBox);
    let option = find_first_matching_node(datalist.clone(), |node| {
        node.data().html_tag() == Some("option")
    })
    .expect("hidden option should be serialized");
    assert_eq!(option.role(), Role::ListBoxOption);
    assert_eq!(option.data().is_selected(), Some(false));
    assert_eq!(option.label().as_deref(), Some("Paris"));
    assert_eq!(
        input_node(&tree, "text").data().controls(),
        &[datalist.locate().0]
    );
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#cities option').selected = true;",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let option = find_first_matching_node(root, |node| {
        node.data().html_tag() == Some("option")
    })
    .expect("hidden option should remain serialized");
    assert_eq!(option.data().is_selected(), Some(true));

    let assert_option_label = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let option = find_first_matching_node(root, |node| {
            node.data().html_tag() == Some("option")
        })
        .expect("hidden option should remain serialized");
        assert_eq!(option.label().as_deref(), Some(expected));
    };
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#cities option').setAttribute('label','City of Paris');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_option_label(&tree, "City of Paris");
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#cities option').removeAttribute('label');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_option_label(&tree, "Paris");
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#cities option').textContent = 'Lyon';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_option_label(&tree, "Lyon");

    let assert_text_state = |tree: &accesskit_consumer::Tree, role, autocomplete| {
        let input = input_node(tree, "text");
        assert_eq!(input.role(), role);
        assert_eq!(input.data().auto_complete(), autocomplete);
    };
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').removeAttribute('list');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_text_state(&tree, Role::TextInput, None);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').setAttribute('list','cities'); document.getElementById('text').setAttribute('type','number');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_text_state(&tree, Role::SpinButton, None);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').setAttribute('type','bogus');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_text_state(&tree, Role::ComboBox, Some(AutoComplete::List));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('missing').insertAdjacentHTML('afterend','<datalist id=\"late\"><option value=\"Oslo\"></option></datalist>');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let input = input_node(&tree, "missing");
    assert_eq!(input.role(), Role::ComboBox);
    assert_eq!(input.data().auto_complete(), Some(AutoComplete::List));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('late').setAttribute('id','renamed');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let input = input_node(&tree, "missing");
    assert_eq!(input.role(), Role::TextInput);
    assert_eq!(input.data().auto_complete(), None);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('renamed').setAttribute('id','late');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let input = input_node(&tree, "missing");
    assert_eq!(input.role(), Role::ComboBox);
    assert_eq!(input.data().auto_complete(), Some(AutoComplete::List));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('late').remove();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let input = input_node(&tree, "missing");
    assert_eq!(input.role(), Role::TextInput);
    assert_eq!(input.data().auto_complete(), None);
}

#[test]
fn test_accessibility_datalist_combobox_shadow_root() {
    let url = "data:text/html,<!DOCTYPE html><datalist id='late'><option value='Light'></option></datalist><div id='host'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    fn input_node<'tree>(
        tree: &'tree accesskit_consumer::Tree,
    ) -> accesskit_consumer::NodeRef<'tree> {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.data().html_id() == Some("shadow-input"))
            .expect("shadow input should be exposed")
    }
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('host').attachShadow({mode:'open'}).innerHTML = '<input id=shadow-input type=text list=late>';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(input_node(&tree).role(), Role::TextInput);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('host').shadowRoot.getElementById('shadow-input').insertAdjacentHTML('afterend','<datalist id=\"late\"><option value=\"Oslo\"></option></datalist>');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let input = input_node(&tree);
    assert_eq!(input.role(), Role::ComboBox);
    assert_eq!(input.data().auto_complete(), Some(AutoComplete::List));
}

#[test]
fn test_accessibility_aria_multiselectable() {
    let url = "data:text/html,<!DOCTYPE html><div id='list' role='listbox' aria-multiselectable='true'><div role='option'>One</div></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_multi = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let list = find_first_matching_node(root, |node| node.role() == Role::ListBox).expect("Listbox should exist");
        assert_eq!(list.is_multiselectable(), expected);
    };
    assert_multi(&tree, true);
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('list').setAttribute('aria-multiselectable','false');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_multi(&tree, false);
}

#[test]
fn test_accessibility_aria_valuetext() {
    let url = "data:text/html,<!DOCTYPE html><input id='range' type='range' aria-valuetext='Medium'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_value = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let slider = find_first_matching_node(root, |node| node.role() == Role::Slider).expect("Slider should exist");
        assert_eq!(slider.value().as_deref(), expected);
    };
    assert_value(&tree, Some("Medium"));
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('range').setAttribute('aria-valuetext','High');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_value(&tree, Some("High"));
}

#[test]
fn test_accessibility_table_metadata() {
    let url = "data:text/html,<!DOCTYPE html><div id='cell' aria-rowindex='3' aria-colindex='2' aria-rowspan='2' aria-colspan='3' aria-rowcount='8' aria-colcount='4'>Cell</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_metadata = |tree: &accesskit_consumer::Tree, expected_row| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let cell = find_first_matching_node(root, |node| node.data().html_tag() == Some("div")).expect("Cell should exist");
        assert_eq!(cell.data().row_index(), expected_row);
        assert_eq!(cell.data().column_index(), Some(1));
        assert_eq!(cell.data().row_span(), Some(2));
        assert_eq!(cell.data().column_span(), Some(3));
        assert_eq!(cell.data().row_count(), Some(8));
        assert_eq!(cell.data().column_count(), Some(4));
    };
    assert_metadata(&tree, Some(2));
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('cell').setAttribute('aria-rowindex','4');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_metadata(&tree, Some(3));
}

#[test]
fn test_accessibility_aria_controls_relationship() {
    let url = "data:text/html,<!DOCTYPE html><button aria-controls='panel'>Control</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let button = find_first_matching_node(root, |node| node.role() == Role::Button).expect("Button should exist");
    assert!(button.data().controls().is_empty());
    let _ = evaluate_javascript(&servo_test, webview.clone(), "const panel=document.createElement('div');panel.id='panel';panel.textContent='Panel';document.body.appendChild(panel);");
    let update = expect_single_update(&servo_test, delegate.clone());
    let source = find_node_with_role(&update, Role::Button);
    let (target_id, _) = update.nodes.iter().find(|(_, node)| node.html_tag() == Some("div")).expect("New panel should be serialized");
    assert_eq!(source.controls(), &[*target_id]);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('panel').remove();");
    let update = expect_single_update(&servo_test, delegate.clone());
    let source = find_node_with_role(&update, Role::Button);
    assert!(source.controls().is_empty());
}
#[test]
fn test_accessibility_popup_for_reverse_relationship() {
    let url = "data:text/html,<!DOCTYPE html><button id='trigger' aria-haspopup='listbox' aria-controls='choices'>Open</button>";
    let (servo_test, delegate, webview, _tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(&servo_test, webview.clone(), "const choices=document.createElement('div');choices.id='choices';choices.setAttribute('role','listbox');choices.textContent='Choices';document.body.appendChild(choices);");
    let update = expect_single_update(&servo_test, delegate.clone());
    let source = find_node_with_role(&update, Role::Button);
    let (target_id, target) = update
        .nodes
        .iter()
        .find(|(_, node)| node.html_id() == Some("choices"))
        .expect("Popup target should be serialized");
    let (source_id, _) = update
        .nodes
        .iter()
        .find(|(_, node)| node.html_id() == Some("trigger"))
        .expect("Popup source should be serialized");
    assert_eq!(source.controls(), &[*target_id]);
    assert_eq!(target.popup_for(), Some(*source_id));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('trigger').removeAttribute('aria-controls');",
    );
    let update = expect_single_update(&servo_test, delegate.clone());
    let target = find_node_matching(&update, |_id, node| node.html_id() == Some("choices"));
    assert_eq!(target.popup_for(), None);
}

#[test]
fn test_accessibility_index_text() {
    let url = "data:text/html,<!DOCTYPE html><div id='cell' aria-rowindextext='Row three' aria-colindextext='Column B'>Cell</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_text = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let cell = find_first_matching_node(root, |node| node.data().html_tag() == Some("div")).expect("Cell should exist");
        assert_eq!(cell.data().row_index_text(), expected);
        assert_eq!(cell.data().column_index_text(), Some("Column B"));
    };
    assert_text(&tree, Some("Row three"));
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('cell').setAttribute('aria-rowindextext','Row four');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_text(&tree, Some("Row four"));
}
#[test]
fn test_accessibility_grid_roles_sort_and_posinset() {
    let url = "data:text/html,<!DOCTYPE html><div role='grid'><div role='row'><div id='header' role='columnheader' aria-sort='ascending'>Name</div><div role='gridcell' aria-posinset='2'>Alpha</div></div></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(find_first_matching_node(root, |node| node.role() == Role::Grid).is_some());
    let header = find_first_matching_node(root, |node| node.role() == Role::ColumnHeader)
        .expect("Column header should be exposed");
    assert_eq!(header.data().sort_direction(), Some(accesskit::SortDirection::Ascending));
    let cell = find_first_matching_node(root, |node| node.role() == Role::GridCell)
        .expect("Grid cell should be exposed");
    assert_eq!(cell.data().position_in_set(), Some(1));

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('header').setAttribute('aria-sort','other');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let header = find_first_matching_node(root, |node| node.role() == Role::ColumnHeader)
        .expect("Column header should remain exposed");
    assert_eq!(header.data().sort_direction(), Some(accesskit::SortDirection::Other));
}

#[test]
fn test_accessibility_range_widget_values() {
    let url = "data:text/html,<!DOCTYPE html><div id='slider' role='slider' aria-valuenow='25' aria-valuemin='10' aria-valuemax='90' aria-valuetext='25 percent'>Volume</div><div role='scrollbar' aria-valuenow='30'></div><progress value='0.25'></progress><meter min='0.2' max='0.8' value='0.5'></meter>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let slider = find_first_matching_node(root, |node| node.role() == Role::Slider)
        .expect("Slider should be exposed");
    assert_eq!(slider.data().numeric_value(), Some(25.0));
    assert_eq!(slider.data().min_numeric_value(), Some(10.0));
    assert_eq!(slider.data().max_numeric_value(), Some(90.0));
    assert_eq!(slider.data().value(), Some("25 percent"));
    let scrollbar = find_first_matching_node(root, |node| node.role() == Role::ScrollBar)
        .expect("Scrollbar should be exposed");
    assert_eq!(scrollbar.data().numeric_value(), Some(30.0));
    assert_eq!(scrollbar.data().min_numeric_value(), Some(0.0));
    assert_eq!(scrollbar.data().max_numeric_value(), Some(100.0));
    let progress = find_first_matching_node(root, |node| node.role() == Role::ProgressIndicator)
        .expect("Progress should be exposed");
    assert_eq!(progress.data().numeric_value(), Some(0.25));
    assert_eq!(progress.data().max_numeric_value(), Some(1.0));
    assert_eq!(progress.children().count(), 0);
    let meter = find_first_matching_node(root, |node| node.role() == Role::Meter)
        .expect("Meter should be exposed");
    assert_eq!(meter.data().numeric_value(), Some(0.5));
    assert_eq!(meter.data().min_numeric_value(), Some(0.2));
    assert_eq!(meter.data().max_numeric_value(), Some(0.8));
    assert_eq!(meter.children().count(), 0);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('slider').setAttribute('aria-valuenow','40');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let slider = find_first_matching_node(root, |node| node.role() == Role::Slider)
        .expect("Slider should remain exposed");
    assert_eq!(slider.data().numeric_value(), Some(40.0));
}

#[test]
fn test_accessibility_widget_names_from_contents() {
    let url = "data:text/html,<!DOCTYPE html><div role='menu'><div id='item' role='menuitem'><span>Save</span></div></div><div role='tree'><div role='treeitem'>Folder</div></div><table><tr><td>Alpha</td></tr></table>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let menu_item = find_first_matching_node(root, |node| node.role() == Role::MenuItem)
        .expect("Menu item should be exposed");
    assert_eq!(menu_item.data().label(), Some("Save"));
    let tree_item = find_first_matching_node(root, |node| node.role() == Role::TreeItem)
        .expect("Tree item should be exposed");
    assert_eq!(tree_item.data().label(), Some("Folder"));
    let cell = find_first_matching_node(root, |node| node.role() == Role::Cell)
        .expect("Table cell should be exposed");
    assert_eq!(cell.data().label(), Some("Alpha"));

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.querySelector('#item span').textContent='Save as';");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let menu_item = find_first_matching_node(root, |node| node.role() == Role::MenuItem)
        .expect("Menu item should remain exposed");
    assert_eq!(menu_item.data().label(), Some("Save as"));
}

#[test]
fn test_accessibility_list_tree_and_menu_roles() {
    let url = "data:text/html,<!DOCTYPE html><div role='tree'><div role='treeitem'>Tree item</div></div><div role='menu'><div role='menuitemcheckbox' aria-checked='mixed'>Menu item</div></div><div role='radiogroup'><div role='radio'>Choice</div></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(find_first_matching_node(root, |node| node.role() == Role::Tree).is_some());
    assert!(find_first_matching_node(root, |node| node.role() == Role::TreeItem).is_some());
    assert!(find_first_matching_node(root, |node| node.role() == Role::Menu).is_some());
    let menu_item = find_first_matching_node(root, |node| node.role() == Role::MenuItemCheckBox)
        .expect("Menu item checkbox should be exposed");
    assert_eq!(menu_item.data().toggled(), Some(accesskit::Toggled::Mixed));
    assert!(find_first_matching_node(root, |node| node.role() == Role::RadioGroup).is_some());
}

#[test]
fn test_accessibility_setsize_propagates_to_container() {
    let url = "data:text/html,<!DOCTYPE html><div role='listbox'><div role='option' aria-posinset='1' aria-setsize='2'>One</div><div role='option' aria-posinset='2' aria-setsize='2'>Two</div></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("Listbox should be exposed");
    assert_eq!(listbox.data().size_of_set(), Some(2));

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.querySelectorAll('[aria-setsize]').forEach(element => element.removeAttribute('aria-setsize'));");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("Listbox should remain exposed");
    assert_eq!(listbox.data().size_of_set(), None);
}

#[test]
fn test_accessibility_idref_relationships() {
    let url = "data:text/html,<!DOCTYPE html><input id='source' aria-controls='panel' aria-details='details' aria-flowto='flow1 flow2' aria-owns='owned1 owned2' aria-describedby='description' aria-labelledby='label1 label2' aria-activedescendant='item' aria-errormessage='error'>";
    let (servo_test, delegate, webview, _tree, _updates) = build_webview_tree_and_updates(url);

    let _ = evaluate_javascript(&servo_test, webview.clone(), "for (const id of ['panel','details','flow1','flow2','owned1','owned2','description','label1','label2','item','error']) { const element=document.createElement('div'); element.id=id; element.textContent=id; document.body.appendChild(element); }");
    let update = expect_single_update(&servo_test, delegate.clone());
    let source = update
        .nodes
        .iter()
        .find(|(_, node)| node.html_id() == Some("source"))
        .map(|(_, node)| node)
        .expect("Relationship source should be serialized");
    let target_id = |html_id| {
        update
            .nodes
            .iter()
            .find(|(_, node)| node.html_id() == Some(html_id))
            .map(|(id, _)| *id)
            .unwrap_or_else(|| panic!("Missing target {html_id}"))
    };
    let panel = target_id("panel");
    let details = target_id("details");
    let flow1 = target_id("flow1");
    let flow2 = target_id("flow2");
    let owned1 = target_id("owned1");
    let owned2 = target_id("owned2");
    let description = target_id("description");
    let label1 = target_id("label1");
    let label2 = target_id("label2");
    let item = target_id("item");
    let error = target_id("error");

    assert_eq!(source.controls(), &[panel]);
    assert_eq!(source.details(), &[details]);
    assert_eq!(source.flow_to(), &[flow1, flow2]);
    assert_eq!(source.owns(), &[owned1, owned2]);
    assert_eq!(source.described_by(), &[description]);
    assert_eq!(source.labelled_by(), &[label1, label2]);
    assert_eq!(source.active_descendant(), Some(item));
    assert_eq!(source.error_message(), Some(error));

    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('item').remove(); document.getElementById('owned1').remove();");
    let update = expect_single_update(&servo_test, delegate);
    let source = update
        .nodes
        .iter()
        .find(|(_, node)| node.html_id() == Some("source"))
        .map(|(_, node)| node)
        .expect("Relationship source should be serialized after target removal");
    assert_eq!(source.active_descendant(), None);
    assert_eq!(source.owns(), &[owned2]);
}

#[test]
fn test_accessibility_basic_table_structure() {
    let url = "data:text/html,<!DOCTYPE html><table><tr><td>Alpha</td></tr></table>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let table = find_first_matching_node(root, |node| node.role() == Role::Table)
        .expect("Table should be exposed");
    let rowgroup = find_first_matching_node(table, |node| node.role() == Role::RowGroup)
        .expect("Implicit table body should be a row group");
    let row = find_first_matching_node(rowgroup, |node| node.role() == Role::Row)
        .expect("Table row should be exposed");
    assert_eq!(row.label(), None);
    let cell = find_first_matching_node(row, |node| node.role() == Role::Cell)
        .expect("Table cell should be exposed");
    assert!(cell.children().any(|child| child.value().as_deref() == Some("Alpha")));
}

#[test]
fn test_accessibility_native_table_counts() {
    let url = "data:text/html,<!DOCTYPE html><table><tr><th>A</th><th>B</th></tr><tr><td>C</td><td>D</td></tr></table><table aria-rowcount='9' aria-colcount='7' aria-label='explicit'><tr><td>E</td></tr></table>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let native = find_first_matching_node(root, |node| {
        node.role() == Role::Table && node.label() == None
    })
    .expect("native table should be exposed");
    assert_eq!(native.data().row_count(), Some(2));
    assert_eq!(native.data().column_count(), Some(2));
    let explicit = find_first_matching_node(root, |node| {
        node.role() == Role::Table && node.label() == Some("explicit".to_owned())
    })
    .expect("explicit-count table should be exposed");
    assert_eq!(explicit.data().row_count(), Some(9));
    assert_eq!(explicit.data().column_count(), Some(7));
}

#[test]
fn test_accessibility_native_table_cell_indexes() {
    let url = "data:text/html,<!DOCTYPE html><table><tr><th>A</th><th>B</th></tr><tr><td>C</td><td>D</td></tr><tr><td aria-rowindex='5' aria-colindex='3'>E</td></tr></table>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let native = find_first_matching_node(root, |node| {
        node.role() == Role::Cell && node.label() == Some("D".to_owned())
    })
    .expect("native cell should be exposed");
    assert_eq!(native.data().row_index(), Some(1));
    assert_eq!(native.data().column_index(), Some(1));
    let explicit = find_first_matching_node(root, |node| {
        node.role() == Role::Cell && node.label() == Some("E".to_owned())
    })
    .expect("explicit-index cell should be exposed");
    assert_eq!(explicit.data().row_index(), Some(4));
    assert_eq!(explicit.data().column_index(), Some(2));
}

#[test]
fn test_accessibility_table_header_roles() {
    let url = "data:text/html,<!DOCTYPE html><table><thead><tr><th>Name</th></tr></thead><tbody><tr><th>Alpha</th><td>1</td></tr><tr><th scope='col'>Beta</th><td>2</td></tr></tbody></table>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let column_headers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ColumnHeader
    });
    let row_headers = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::RowHeader
    });
    assert_eq!(column_headers.len(), 2);
    assert_eq!(row_headers.len(), 1);
}

#[test]
fn test_accessibility_list_item_marker_style() {
    let url = "data:text/html,<!DOCTYPE html><ul><li id='item' style='list-style-type:square'>Item</li></ul>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_marker = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let item = find_first_matching_node(root, |node| node.role() == Role::ListItem)
            .expect("List item should be exposed");
        assert_eq!(item.data().list_style(), expected);
    };
    assert_marker(&tree, Some(accesskit::ListStyle::Square));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('item').style.listStyleType='decimal';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_marker(&tree, Some(accesskit::ListStyle::Numeric));
}

#[test]
fn test_accessibility_select_listbox_option_positions() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' multiple size='5' aria-label='Choices'>",
        "<option>One</option>",
        "<optgroup label='Group'><option>Two</option><option>Three</option></optgroup>",
        "<hr><option>Four</option>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_positions = |tree: &accesskit_consumer::Tree,
                            expected_size,
                            expected: &[(&str, Option<usize>)]| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
            .expect("Listbox should be exposed");
        assert_eq!(listbox.data().size_of_set(), expected_size);
        let options = find_all_matching_nodes_in_tree_order(root, |node| {
            node.role() == Role::ListBoxOption
        });
        assert_eq!(options.len(), expected.len());
        for (option, (label, position)) in options.iter().zip(expected) {
            assert_eq!(option.data().label().as_deref(), Some(*label));
            assert_eq!(option.data().position_in_set(), *position);
        }
    };
    assert_positions(
        &tree,
        Some(4),
        &[
            ("One", Some(0)),
            ("Two", Some(1)),
            ("Three", Some(2)),
            ("Four", Some(3)),
        ],
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const option=document.createElement('option'); option.textContent='Five'; document.getElementById('select').appendChild(option);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_positions(
        &tree,
        Some(5),
        &[
            ("One", Some(0)),
            ("Two", Some(1)),
            ("Three", Some(2)),
            ("Four", Some(3)),
            ("Five", Some(4)),
        ],
    );
}

#[test]
fn test_accessibility_list_item_position_and_set_size() {
    let url = "data:text/html,<!DOCTYPE html><ul id='list'><li>One</li><li>Two</li><li>Three</li></ul>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_positions = |tree: &accesskit_consumer::Tree, expected_size, expected_positions: &[Option<usize>]| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let list = find_first_matching_node(root, |node| node.role() == Role::List)
            .expect("List should be exposed");
        assert_eq!(list.data().size_of_set(), expected_size);
        let items = find_all_matching_nodes_in_tree_order(root, |node| {
            node.role() == Role::ListItem
        });
        assert_eq!(items.len(), expected_positions.len());
        for (item, expected) in items.iter().zip(expected_positions) {
            assert_eq!(item.data().position_in_set(), *expected);
        }
    };
    assert_positions(&tree, Some(3), &[Some(0), Some(1), Some(2)]);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const item=document.createElement('li'); item.textContent='Four'; document.getElementById('list').appendChild(item);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_positions(&tree, Some(4), &[Some(0), Some(1), Some(2), Some(3)]);
}

#[test]
fn test_accessibility_list_item_level() {
    let url = "data:text/html,<!DOCTYPE html><ul><li>Outer<ul><li>Inner</li></ul></li><li aria-level='4'>Explicit</li></ul>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let items = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListItem
    });
    assert_eq!(items.len(), 3);
    assert_eq!(
        items
            .iter()
            .map(|item| item.data().level())
            .collect::<Vec<_>>(),
        vec![Some(0), Some(1), Some(3)],
    );
}

#[test]
fn test_accessibility_native_dialog_modal_state() {
    let url = "data:text/html,<!DOCTYPE html><dialog id='dialog'><p>Dialog contents</p></dialog>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_modal = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let dialog = find_first_matching_node(root, |node| node.role() == Role::Dialog)
            .expect("Dialog should be exposed");
        assert_eq!(dialog.data().is_modal(), expected);
    };
    assert_modal(&tree, false);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('dialog').showModal();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_modal(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('dialog').close();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_modal(&tree, false);
}

#[test]
fn test_accessibility_aria_modal_state() {
    let url = "data:text/html,<!DOCTYPE html><dialog id='dialog' aria-modal='true'>Dialog</dialog>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_modal = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let dialog = find_first_matching_node(root, |node| node.role() == Role::Dialog)
            .expect("ARIA dialog should be exposed");
        assert_eq!(dialog.data().is_modal(), expected);
    };
    assert_modal(&tree, true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('dialog').removeAttribute('aria-modal');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_modal(&tree, false);
}

#[test]
fn test_accessibility_aria_dialog_roles() {
    let url = "data:text/html,<!DOCTYPE html><div role='dialog' aria-label='Settings'>Dialog</div><div role='alertdialog' aria-label='Warning'>Alert</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let dialog = find_first_matching_node(root.clone(), |node| node.role() == Role::Dialog)
        .expect("ARIA dialog should be exposed");
    assert_eq!(dialog.label(), Some("Settings".to_owned()));
    let alert_dialog = find_first_matching_node(root, |node| node.role() == Role::AlertDialog)
        .expect("ARIA alert dialog should be exposed");
    assert_eq!(alert_dialog.label(), Some("Warning".to_owned()));
}

#[test]
fn test_accessibility_aria_text_entry_roles() {
    let url = "data:text/html,<!DOCTYPE html><div role='textbox' aria-label='Plain'>Text</div><div role='searchbox' aria-label='Search'>Search</div><div id='multi' role='textbox' aria-multiline='true' aria-label='Multi'>Multi</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_role = |tree: &accesskit_consumer::Tree, label: &str, role| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let control = find_first_matching_node(root, |node| {
            node.label() == Some(label.to_owned())
        })
        .expect("Text-entry control should be exposed");
        assert_eq!(control.role(), role);
    };
    assert_role(&tree, "Plain", Role::TextInput);
    assert_role(&tree, "Search", Role::SearchInput);
    assert_role(&tree, "Multi", Role::MultilineTextInput);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('multi').removeAttribute('aria-multiline');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_role(&tree, "Multi", Role::TextInput);
}

#[test]
fn test_accessibility_aria_combobox_roles() {
    let url = "data:text/html,<!DOCTYPE html><input role='combobox' aria-label='Editable'><button role='combobox' aria-label='Select only'>Choices</button><div role='combobox' contenteditable='true' aria-label='Editable region'>Text</div><div role='combobox' contenteditable='plaintext-only' aria-label='Plaintext editable'>Plaintext</div><div role='combobox' contenteditable=' true ' aria-label='Invalid editable'>Invalid</div><div contenteditable='false' aria-label='False host'>Fixed</div><div contenteditable=' true ' aria-label='Invalid whitespace'>Invalid</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let assert_role = |label: &str, role| {
        let control = find_first_matching_node(root.clone(), |node| {
            node.label() == Some(label.to_owned())
        })
        .expect("Combobox should be exposed");
        assert_eq!(control.role(), role);
    };
    assert_role("Editable", Role::EditableComboBox);
    assert_role("Select only", Role::ComboBox);
    assert_role("Editable region", Role::EditableComboBox);
    assert_role("Plaintext editable", Role::EditableComboBox);
    assert_role("Invalid editable", Role::ComboBox);
    let editable_region = find_first_matching_node(root, |node| {
        node.label() == Some("Editable region".to_owned())
    })
    .expect("Editable combobox region should be exposed");
    assert_eq!(editable_region.data().is_content_editable(), Some(true));
    let select_only = find_first_matching_node(root, |node| {
        node.label() == Some("Select only".to_owned())
    })
    .expect("Select-only combobox should be exposed");
    assert_eq!(select_only.data().is_content_editable(), None);
    let false_host = find_first_matching_node(root, |node| {
        node.label() == Some("False host".to_owned())
    })
    .expect("False contenteditable host should be exposed");
    assert_eq!(false_host.data().is_content_editable(), Some(false));
    let invalid_whitespace = find_first_matching_node(root, |node| {
        node.label() == Some("Invalid whitespace".to_owned())
    })
    .expect("Whitespace-invalid contenteditable element should be exposed");
    assert_eq!(invalid_whitespace.data().is_content_editable(), None);
}

#[test]
fn test_accessibility_native_disclosure_state() {
    let url = "data:text/html,<!DOCTYPE html><details id='details'><summary>More information</summary><p>Details content</p></details>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_disclosure = |tree: &accesskit_consumer::Tree, expanded| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let details = find_first_matching_node(root.clone(), |node| node.role() == Role::Details)
            .expect("Details should be exposed");
        assert_eq!(details.data().is_expanded(), Some(expanded));
        let summary = find_first_matching_node(root, |node| {
            node.role() == Role::DisclosureTriangle
        })
        .expect("Summary should be exposed as a disclosure triangle");
        assert_eq!(summary.label(), Some("More information".to_owned()));
        assert_eq!(summary.data().is_expanded(), Some(expanded));
    };
    assert_disclosure(&tree, false);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('details').setAttribute('open','');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_disclosure(&tree, true);
}

#[test]
fn test_accessibility_named_section_region() {
    let url = "data:text/html,<!DOCTYPE html><section id='section'><p>Section contents</p></section><section aria-labelledby='heading'><h2 id='heading'>Labelled section</h2></section>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let count_regions = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let mut count = 0;
        let mut stack = vec![root];
        while let Some(node) = stack.pop() {
            count += usize::from(node.role() == Role::Region);
            stack.extend(node.children());
        }
        count
    };
    assert_eq!(count_regions(&tree), 1);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('section').setAttribute('aria-label','Named section');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(count_regions(&tree), 2);
}

#[test]
fn test_accessibility_media_embed_roles() {
    let url = "data:text/html,<!DOCTYPE html><audio controls aria-label='Audio player'></audio><video aria-label='Video player'></video><svg aria-label='Chart' width='100' height='100'></svg>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (label, role) in [
        ("Audio player", Role::Audio),
        ("Video player", Role::Video),
        ("Chart", Role::SvgRoot),
    ] {
        let node = find_first_matching_node(root.clone(), |node| {
            node.label() == Some(label.to_owned())
        })
        .unwrap_or_else(|| panic!("{label} should be exposed"));
        assert_eq!(node.role(), role);
    }
}

#[test]
fn test_accessibility_remaining_aria_roles() {
    let url = "data:text/html,<!DOCTYPE html>               <div role='application' aria-label='Application'></div>               <div role='comment' aria-label='Comment'></div>               <div role='form' aria-label='Form'></div>               <div role='img' aria-label='Image'></div>               <div role='mark' aria-label='Mark'></div>               <div role='marquee' aria-label='Marquee'></div>               <div role='region' aria-label='Region'></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (label, role) in [
        ("Application", Role::Application),
        ("Comment", Role::Comment),
        ("Form", Role::Form),
        ("Image", Role::Image),
        ("Mark", Role::Mark),
        ("Marquee", Role::Marquee),
        ("Region", Role::Region),
    ] {
        let node = find_first_matching_node(root.clone(), |node| {
            node.label() == Some(label.to_owned())
        })
        .unwrap_or_else(|| panic!("{label} should be exposed"));
        assert_eq!(node.role(), role);
    }
}

#[test]
fn test_accessibility_native_disclosure_expand_action() {
    let url = "data:text/html,<!DOCTYPE html><details id='details'><summary>More information</summary><p>Details content</p></details>";
    let (servo_test, delegate, _webview, mut tree) = build_webview_and_tree(url);
    let assert_disclosure = |tree: &accesskit_consumer::Tree, expanded, expand, collapse| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let summary = find_first_matching_node(root, |node| {
            node.role() == Role::DisclosureTriangle
        })
        .expect("Summary should be exposed as a disclosure triangle");
        assert_eq!(summary.data().is_expanded(), Some(expanded));
        assert_eq!(summary.data().supports_action(Action::Expand), expand);
        assert_eq!(summary.data().supports_action(Action::Collapse), collapse);
    };
    assert_disclosure(&tree, false, true, false);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let summary = find_first_matching_node(root, |node| {
        node.role() == Role::DisclosureTriangle
    })
    .expect("Summary should be exposed as a disclosure triangle");
    let (target_node, target_tree) = summary.locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Expand,
        target_tree,
        target_node,
        data: None,
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 2);
    assert_disclosure(&tree, true, false, true);
}

#[test]
fn test_accessibility_form_structure_roles() {
    let url = "data:text/html,<!DOCTYPE html><form><fieldset><legend>Shipping</legend><input aria-label='Address'></fieldset><output aria-label='Result'>Total</output></form>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(find_first_matching_node(root.clone(), |node| node.role() == Role::Form).is_some());
    assert!(find_first_matching_node(root.clone(), |node| node.role() == Role::Group).is_some());
    let legend = find_first_matching_node(root.clone(), |node| node.role() == Role::Legend)
        .expect("Legend should be exposed");
    assert_eq!(legend.label(), Some("Shipping".to_owned()));
    let output = find_first_matching_node(root, |node| node.role() == Role::Status)
        .expect("Output should be exposed as status");
    assert_eq!(output.label(), Some("Result".to_owned()));
}

#[test]
fn test_accessibility_canvas_role() {
    let url = "data:text/html,<!DOCTYPE html><canvas aria-label='Sales chart' width='100' height='100'></canvas>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let canvas = find_first_matching_node(root, |node| node.role() == Role::Canvas)
        .expect("Canvas should be exposed");
    assert_eq!(canvas.label(), Some("Sales chart".to_owned()));
}

#[test]
fn test_accessibility_fieldset_legend_name() {
    let url = "data:text/html,<!DOCTYPE html><fieldset><legend id='legend'>Shipping</legend><input aria-label='Address'></fieldset>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_name = |tree: &accesskit_consumer::Tree, expected: &str| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let fieldset = find_first_matching_node(root, |node| node.role() == Role::Group)
            .expect("Fieldset should be exposed as a group");
        assert_eq!(fieldset.label(), Some(expected.to_owned()));
    };
    assert_name(&tree, "Shipping");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('legend').textContent='Billing';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_name(&tree, "Billing");
}

#[test]
fn test_accessibility_embedded_container_roles() {
    let url = "data:text/html,<!DOCTYPE html>        <blockquote aria-label='Quote'>quoted</blockquote>        <iframe title='Embedded frame'></iframe>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let blockquote = find_first_matching_node(root, |node| node.role() == Role::Blockquote)
        .expect("blockquote should be exposed");
    assert_eq!(blockquote.label(), Some("Quote".to_owned()));
    let iframe = find_first_matching_node(root, |node| node.role() == Role::Iframe)
        .expect("iframe element should be exposed");
    assert_eq!(iframe.label(), Some("Embedded frame".to_owned()));
}

#[test]
fn test_accessibility_native_text_semantic_roles() {
    let url = "data:text/html,<!DOCTYPE html><p>        <abbr>ABBR</abbr><code>code</code><del>deleted</del><em>emphasis</em>        <ins>inserted</ins><kbd>key</kbd><mark>marked</mark><ruby>ruby</ruby>        <strong>strong</strong><time>today</time></p>        <search>search</search><menu><li>item</li></menu>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for role in [
        Role::Abbr,
        Role::Code,
        Role::ContentDeletion,
        Role::Emphasis,
        Role::ContentInsertion,
        Role::Keyboard,
        Role::Mark,
        Role::Ruby,
        Role::Strong,
        Role::Time,
        Role::Search,
    ] {
        assert!(
            find_first_matching_node(root, |node| node.role() == role).is_some(),
            "missing native semantic role {role:?}"
        );
    }
    assert!(
        find_first_matching_node(root, |node| {
            node.role() == Role::List && node.data().html_tag() == Some("menu")
        })
        .is_some(),
        "menu should be exposed as a list"
    );
}

#[test]
fn test_accessibility_native_semantic_container_roles() {
    let url = "data:text/html,<!DOCTYPE html><dfn>term</dfn><address>contact</address><hgroup><h1>heading</h1></hgroup><s>removed</s>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let role_for_tag = |tag| {
        find_first_matching_node(root, |node| node.data().html_tag() == Some(tag))
            .unwrap_or_else(|| panic!("{tag} should be exposed"))
            .role()
    };
    assert_eq!(role_for_tag("dfn"), Role::Term);
    assert_eq!(role_for_tag("address"), Role::Group);
    assert_eq!(role_for_tag("hgroup"), Role::Group);
    assert_eq!(role_for_tag("s"), Role::ContentDeletion);
}

#[test]
fn test_accessibility_dpub_roles() {
    let url = "data:text/html,<!DOCTYPE html>        <div role='doc-abstract' aria-label='abstract'></div>        <div role='doc-bibliography' aria-label='bibliography'></div>        <div role='doc-pagebreak' aria-label='pagebreak'></div>        <div role='doc-pullquote' aria-label='pullquote'></div>        <div role='doc-toc' aria-label='contents'></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (role, label) in [
        (Role::DocAbstract, "abstract"),
        (Role::DocBibliography, "bibliography"),
        (Role::DocPageBreak, "pagebreak"),
        (Role::DocPullquote, "pullquote"),
        (Role::DocToc, "contents"),
    ] {
        let node = find_first_matching_node(root, |node| node.role() == role)
            .expect("DPUB role should be exposed");
        assert_eq!(node.label(), Some(label.to_owned()));
    }
}

#[test]
fn test_accessibility_graphics_roles() {
    let url = "data:text/html,<!DOCTYPE html><svg>        <g role='graphics-document' aria-label='document'></g>        <g role='graphics-object' aria-label='object'></g>        <g role='graphics-symbol' aria-label='symbol'></g>        </svg>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (role, label) in [
        (Role::GraphicsDocument, "document"),
        (Role::GraphicsObject, "object"),
        (Role::GraphicsSymbol, "symbol"),
    ] {
        let node = find_first_matching_node(root, |node| node.role() == role)
            .expect("graphics role should be exposed");
        assert_eq!(node.label(), Some(label.to_owned()));
    }
}

#[test]
fn test_accessibility_toolbar_terminal_and_ruby_annotation() {
    let url = "data:text/html,<!DOCTYPE html>        <div role='toolbar' aria-label='tools'></div>        <div role='terminal' aria-label='terminal'></div>        <ruby>base<rt>annotation</rt></ruby>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (role, label) in [
        (Role::Toolbar, Some("tools")),
        (Role::Terminal, Some("terminal")),
        (Role::RubyAnnotation, None),
    ] {
        let node = find_first_matching_node(root, |node| node.role() == role)
            .expect("semantic role should be exposed");
        if let Some(label) = label {
            assert_eq!(node.label(), Some(label.to_owned()));
        }
    }
}

#[test]
fn test_accessibility_embedded_object_and_figure_caption_roles() {
    let url = "data:text/html,<!DOCTYPE html>        <object data='about:blank'></object><embed src='about:blank'>        <figure><figcaption>caption</figcaption></figure>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for role in [Role::EmbeddedObject, Role::PluginObject, Role::FigureCaption] {
        find_first_matching_node(root, |node| node.role() == role)
            .expect("embedded content role should be exposed");
    }
}

#[test]
fn test_accessibility_native_cell_spans() {
    let url = "data:text/html,<!DOCTYPE html><table>        <tr><td rowspan='2'>row span</td><th colspan='3'>column span</th></tr>        <tr><td>after span</td></tr>        </table>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let row_span = find_first_matching_node(root, |node| {
        node.role() == Role::Cell && node.data().row_span() == Some(2)
    })
    .expect("native rowspan should be exposed");
    assert_eq!(row_span.label(), Some("row span".to_owned()));
    assert_eq!(row_span.data().row_index(), Some(0));
    assert_eq!(row_span.data().column_index(), Some(0));
    let table = find_first_matching_node(root, |node| node.role() == Role::Table)
        .expect("span table should be exposed");
    assert_eq!(table.data().row_count(), Some(2));
    assert_eq!(table.data().column_count(), Some(4));
    let column_span = find_first_matching_node(root, |node| {
        node.role() == Role::ColumnHeader && node.data().column_span() == Some(3)
    })
    .expect("native colspan should be exposed");
    assert_eq!(column_span.label(), Some("column span".to_owned()));
    assert_eq!(column_span.data().row_index(), Some(0));
    assert_eq!(column_span.data().column_index(), Some(1));
    let after_span = find_first_matching_node(root, |node| {
        node.role() == Role::Cell && node.label() == Some("after span".to_owned())
    })
    .expect("cell after spanning row should be exposed");
    assert_eq!(after_span.data().row_index(), Some(1));
    assert_eq!(after_span.data().column_index(), Some(1));
}

#[test]
fn test_accessibility_scoped_header_footer_roles() {
    let url = "data:text/html,<!DOCTYPE html>        <header aria-label='page header'></header><footer aria-label='page footer'></footer>        <article><header aria-label='article header'></header><footer aria-label='article footer'></footer></article>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for (role, label) in [
        (Role::Banner, "page header"),
        (Role::ContentInfo, "page footer"),
        (Role::SectionHeader, "article header"),
        (Role::SectionFooter, "article footer"),
    ] {
        let node = find_first_matching_node(root, |node| node.role() == role)
            .expect("scoped header/footer role should be exposed");
        assert_eq!(node.label(), Some(label.to_owned()));
    }
}

#[test]
fn test_accessibility_spelling_grammar_error_flags() {
    let url = "data:text/html,<!DOCTYPE html>        <div id='spelling' aria-invalid='spelling'>misspelled</div>        <div id='grammar' aria-invalid='grammar'>grammar</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let spelling = find_first_matching_node(root, |node| {
        node.data().invalid() == Some(Invalid::Spelling)
    })
    .expect("spelling-invalid node should be exposed");
    assert!(spelling.data().is_spelling_error());
    assert!(!spelling.data().is_grammar_error());
    let grammar = find_first_matching_node(root, |node| {
        node.data().invalid() == Some(Invalid::Grammar)
    })
    .expect("grammar-invalid node should be exposed");
    assert!(grammar.data().is_grammar_error());
    assert!(!grammar.data().is_spelling_error());
}

#[test]
fn test_accessibility_region_flags() {
    let url = "data:text/html,<!DOCTYPE html><div id='status' role='status' aria-live='polite' aria-busy='true' aria-atomic='true' aria-relevant='additions text'>Ready</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_flags = |tree: &accesskit_consumer::Tree, busy, atomic| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let status = find_first_matching_node(root, |node| node.role() == Role::Status)
            .expect("Status should be exposed");
        assert_eq!(status.data().is_busy(), busy);
        assert_eq!(status.data().is_live_atomic(), atomic);
    };
    assert_flags(&tree, Some(true), Some(true));
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let status = find_first_matching_node(root, |node| node.role() == Role::Status)
            .expect("Status should be exposed");
        assert_eq!(status.data().live_relevant(), Some("additions text"));
    }
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('status').setAttribute('aria-busy','false');document.getElementById('status').removeAttribute('aria-atomic');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_flags(&tree, Some(false), None);
}

#[test]
fn test_accessibility_selection_roles() {

    let url = "data:text/html,<!DOCTYPE html><div role='tablist'><div id='tab' role='tab' aria-label='First' aria-selected='false'>One</div></div><div role='listbox'><div role='option' aria-label='Choice' aria-selected='true'>Choice text</div></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_selected = |tree: &accesskit_consumer::Tree, role, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let control = find_first_matching_node(root, |node| node.role() == role)
            .expect("Selection role should be exposed");
        assert_eq!(control.data().is_selected(), expected);
        assert!(control.data().supports_action(Action::Click));
    };
    assert_selected(&tree, Role::Tab, Some(false));
    assert_selected(&tree, Role::ListBoxOption, Some(true));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('tab').setAttribute('aria-selected','true');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_selected(&tree, Role::Tab, Some(true));
}

#[test]
fn test_accessibility_aria_live() {
    let url = "data:text/html,<!DOCTYPE html><div id='status' role='status' aria-live='polite'>Ready</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_live = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let status = find_first_matching_node(root, |node| node.role() == Role::Status)
            .expect("Status should be exposed");
        assert_eq!(status.data().live(), expected);
    };
    assert_live(&tree, Some(Live::Polite));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('status').setAttribute('aria-live','assertive');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_live(&tree, Some(Live::Assertive));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('status').removeAttribute('aria-live');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_live(&tree, None);
}

#[test]
fn test_accessibility_checkbox_indeterminate() {
    let url = "data:text/html,<!DOCTYPE html><input id='check' type='checkbox' aria-label='Check'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_toggled = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let checkbox = find_first_matching_node(root, |node| node.role() == Role::CheckBox)
            .expect("Checkbox should be exposed");
        assert_eq!(checkbox.data().toggled(), expected);
    };
    assert_toggled(&tree, Some(Toggled::False));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('check').indeterminate=true;",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_toggled(&tree, Some(Toggled::Mixed));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('check').indeterminate=false;",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_toggled(&tree, Some(Toggled::False));
}

#[test]
fn test_accessibility_native_input_click_actions() {
    let url = "data:text/html,<!DOCTYPE html><input type='button' aria-label='Native button'><input type='checkbox' aria-label='Native checkbox'><input type='radio' aria-label='Native radio'><input id='disabled' type='checkbox' aria-label='Disabled checkbox' disabled><input type='text' aria-label='Text input'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    macro_rules! find_by_label {
        ($tree:expr, $label:expr) => {{
            let root = assert_tree_structure_and_get_root_web_area($tree);
            find_first_matching_node(root, |node| node.label().as_deref() == Some($label))
                .expect("Input should be exposed")
        }};
    }
    for label in ["Native button", "Native checkbox", "Native radio"] {
        assert!(find_by_label!(&tree, label).data().supports_action(Action::Click));
    }
    assert!(!find_by_label!(&tree, "Disabled checkbox").data().supports_action(Action::Click));
    assert!(!find_by_label!(&tree, "Text input").data().supports_action(Action::Click));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('disabled').removeAttribute('disabled');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert!(find_by_label!(&tree, "Disabled checkbox").data().supports_action(Action::Click));
}

#[test]
fn test_accessibility_braille_metadata() {
    let url = "data:text/html,<!DOCTYPE html><div id='widget' role='button' aria-label='Play' aria-braillelabel='pl' aria-brailleroledescription='media button'>Play</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_braille = |tree: &accesskit_consumer::Tree, label, role_description| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let widget = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(widget.data().braille_label(), label);
        assert_eq!(widget.data().braille_role_description(), role_description);
    };
    assert_braille(&tree, Some("pl"), Some("media button"));
    let _ = evaluate_javascript(&servo_test, webview.clone(), "document.getElementById('widget').removeAttribute('aria-braillelabel');document.getElementById('widget').setAttribute('aria-brailleroledescription','audio button');");
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_braille(&tree, None, Some("audio button"));
}

#[test]
fn test_accessibility_interactive_aria_roles() {
    let url = "data:text/html,<!DOCTYPE html><div role='button' aria-label='Press'>button text</div><div role='checkbox' aria-label='Check' aria-checked='mixed'>checkbox text</div><div role='radio' aria-label='Choose'>radio text</div><div role='switch' aria-label='Power' aria-checked='true'>switch text</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    for (role, label, toggled) in [
        (Role::Button, "Press", None),
        (Role::CheckBox, "Check", Some(Toggled::Mixed)),
        (Role::RadioButton, "Choose", None),
        (Role::Switch, "Power", Some(Toggled::True)),
    ] {
        let control = find_first_matching_node(root.clone(), |node| node.role() == role)
            .expect("Interactive ARIA role should be exposed");
        assert_eq!(control.label().as_deref(), Some(label));
        assert_eq!(control.data().toggled(), toggled);
        assert!(control.data().supports_action(Action::Click));
    }
}

#[test]
fn test_accessibility_link_href_mutation_updates_click_action() {
    let url = "data:text/html,<!DOCTYPE html><a id='link'>Example link</a>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(find_first_matching_node(root, |node| node.role() == Role::Link).is_none());

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('link').setAttribute('href', '#target');",
    );

    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let link = find_first_matching_node(root, |node| node.role() == Role::Link)
        .expect("Adding href should expose the anchor as a link");
    assert!(link.data().supports_action(Action::Click));
}

#[test]
fn test_accessibility_form_control_roles() {
    let url = "data:text/html,<!DOCTYPE html>\
               <input aria-label='Name field'>\
               <input type='checkbox' aria-label='Check me'>\
               <input type='range' aria-label='Volume'>\
               <textarea aria-label='Comments'>hello</textarea>\
               <select aria-label='Choices'><option>One</option></select>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    for role in [
        Role::TextInput,
        Role::CheckBox,
        Role::Slider,
        Role::MultilineTextInput,
        Role::ComboBox,
    ] {
        assert!(
            find_first_matching_node(root.clone(), |node| node.role() == role).is_some(),
            "Tree should include a {role:?}"
        );
    }
}

#[test]
fn test_accessibility_form_control_state_and_dynamic_updates() {
    let url = "data:text/html,<!DOCTYPE html>\
               <input id='text' aria-label='Name field' placeholder='Your name' required readonly>\
               <input id='check' type='checkbox' aria-label='Check me' checked>\
               <input aria-label='Disabled field' disabled>\
               <textarea aria-label='Comments'>hello</textarea>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let text = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
            .expect("Tree should include the text input");
        assert_eq!(text.label(), Some("Name field".to_owned()));
        assert_eq!(text.data().placeholder(), Some("Your name"));
        assert_eq!(text.value().as_deref(), Some(""));
        assert!(text.is_required());
        assert!(text.is_read_only());

        let disabled = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::TextInput && node.label() == Some("Disabled field".to_owned())
        })
        .expect("Tree should include the disabled input");
        assert!(disabled.is_disabled());

        let checkbox = find_first_matching_node(root.clone(), |node| node.role() == Role::CheckBox)
            .expect("Tree should include the checkbox");
        assert_eq!(checkbox.label(), Some("Check me".to_owned()));
        assert_eq!(checkbox.toggled(), Some(Toggled::True));

        let textarea = find_first_matching_node(root, |node| {
            node.role() == Role::MultilineTextInput
        })
        .expect("Tree should include the textarea");
        assert_eq!(textarea.label(), Some("Comments".to_owned()));
        assert_eq!(textarea.value().as_deref(), Some("hello"));
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').value = 'xyz';\
         document.getElementById('check').checked = false;\
         document.querySelector('textarea').value = 'bye';",
    );

    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
        .expect("Tree should still include the text input");
    assert_eq!(text.value().as_deref(), Some("xyz"));
    let checkbox = find_first_matching_node(root.clone(), |node| node.role() == Role::CheckBox)
        .expect("Tree should still include the checkbox");
    assert_eq!(checkbox.toggled(), Some(Toggled::False));
    let textarea = find_first_matching_node(root, |node| {
        node.role() == Role::MultilineTextInput
    })
    .expect("Tree should still include the textarea");
    assert_eq!(textarea.value().as_deref(), Some("bye"));
}

#[test]
fn test_accessibility_form_control_accessible_names() {
    let url = "data:text/html,<!DOCTYPE html>\
               <span id='name-ref'>Labelled by text</span>\
               <label for='explicit'>Explicit label</label>\
               <input id='explicit'>\
               <label>Implicit label <input id='implicit'></label>\
               <input aria-labelledby='name-ref' aria-label='Ignored label'>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    for expected_label in [
        "Explicit label",
        "Implicit label",
        "Labelled by text",
    ] {
        assert!(
            find_first_matching_node(root.clone(), |node| {
                node.role() == Role::TextInput &&
                    node.label() == Some(expected_label.to_owned())
            })
            .is_some(),
            "Tree should include a text input labelled {expected_label:?}"
        );
    }
}

#[test]
fn test_accessibility_label_text_mutation_updates_control_name() {
    let url = "data:text/html,<!DOCTYPE html>\
               <label for='explicit'>Original label</label><input id='explicit'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        assert!(
            find_first_matching_node(root, |node| {
                node.role() == Role::TextInput &&
                    node.label() == Some("Original label".to_owned())
            })
            .is_some()
        );
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('label').textContent = 'Updated label';",
    );

    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root, |node| {
            node.role() == Role::TextInput &&
                node.label() == Some("Updated label".to_owned())
        })
        .is_some()
    );
}

#[test]
fn test_accessibility_aria_labelledby_target_mutation_updates_dependents() {
    let url = "data:text/html,<!DOCTYPE html>               <span id='name-ref'>Original dependent name</span>               <input aria-labelledby='name-ref'>               <img src='missing.png' width='32' height='32' aria-labelledby='name-ref' alt='Ignored image'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        for role in [Role::TextInput, Role::Image] {
            assert!(
                find_first_matching_node(root.clone(), |node| {
                    node.role() == role &&
                        node.label() == Some("Original dependent name".to_owned())
                })
                .is_some(),
                "Tree should include a {role:?} using the original dependent name"
            );
        }
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('name-ref').textContent = 'Updated dependent name';",
    );

    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    for role in [Role::TextInput, Role::Image] {
        assert!(
            find_first_matching_node(root.clone(), |node| {
                node.role() == role &&
                    node.label() == Some("Updated dependent name".to_owned())
            })
            .is_some(),
            "Tree should include a {role:?} using the updated dependent name"
        );
    }
}

#[test]
fn test_accessibility_image_alt_name_and_mutation() {
    let url = "data:text/html,<!DOCTYPE html>\
               <img id='image' src='missing.png' width='32' height='32' alt='Original image'>\
               <span id='image-name'>ARIA image</span><img src='missing.png' width='32' height='32' aria-labelledby='image-name' alt='Ignored image'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let image = find_first_matching_node(root.clone(), |node| node.role() == Role::Image)
            .expect("Tree should include the image");
        assert_eq!(image.label(), Some("Original image".to_owned()));
        let aria_image = find_first_matching_node(root, |node| {
            node.role() == Role::Image && node.label() == Some("ARIA image".to_owned())
        })
        .expect("Tree should include the ARIA-labelled image");
        assert_eq!(aria_image.role(), Role::Image);
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('image').setAttribute('alt', 'Updated image');",
    );

    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let image = find_first_matching_node(root, |node| node.role() == Role::Image)
        .expect("Tree should still include the image");
    assert_eq!(image.label(), Some("Updated image".to_owned()));
}

#[test]
fn test_accessibility_static_text_is_exposed() {
    let url = "data:text/html,<!DOCTYPE html><p>Visible paragraph text</p>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| {
        node.role() == Role::Label && node.value().as_deref() == Some("Visible paragraph text")
    })
    .expect("Paragraph text should be exposed as a label");
    assert_eq!(common_filter(&text), FilterResult::Include);
}

#[test]
fn test_accessibility_empty_alt_image_is_presentational() {
    let url = "data:text/html,<!DOCTYPE html><img id='image' src='missing.png' width='32' height='32' alt=''>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        assert!(find_first_matching_node(root, |node| node.role() == Role::Image).is_none());
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('image').setAttribute('alt', 'Now meaningful');",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let image = find_first_matching_node(root, |node| node.role() == Role::Image)
        .expect("A nonempty alt attribute should expose the image");
    assert_eq!(image.label(), Some("Now meaningful".to_owned()));
}

#[test]
fn test_accessibility_text_character_lengths() {
    let url = "data:text/html,<!DOCTYPE html>               <input aria-label='Unicode input' value='aé🦀'>               <p>aé🦀</p>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let input_text = find_first_matching_node(root.clone(), |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("aé🦀")
    })
    .expect("Input text should be exposed as a text run");
    assert_eq!(input_text.data().character_lengths(), &[1, 2, 4]);

    let static_text = find_first_matching_node(root, |node| {
        node.role() == Role::Label && node.value().as_deref() == Some("aé🦀")
    })
    .expect("Static text should be exposed as a label");
    assert_eq!(static_text.data().character_lengths(), &[1, 2, 4]);
}

#[test]
fn test_accessibility_text_input_selection() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' value='e&%23769;&%23129408;'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const input = document.getElementById('text');         input.focus();         input.setSelectionRange(0, 2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
        .expect("Input should be exposed as a text input");
    let text_run = find_first_matching_node(root.clone(), |node| node.role() == Role::TextRun)
        .expect("Input should expose its text run");
    let selection = input
        .data()
        .text_selection()
        .expect("Focused input should expose its selection");
    assert_eq!(selection.anchor.node, text_run.locate().0);
    assert_eq!(selection.focus.node, text_run.locate().0);
    assert_eq!(selection.anchor.character_index, 0);
    assert_eq!(
        selection.focus.character_index, 1,
        "The first two UTF-16 code units form one grapheme cluster"
    );
}

#[test]
fn test_accessibility_text_word_starts() {
    let url = "data:text/html,<!DOCTYPE html><p>one two</p>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| {
        node.role() == Role::Label && node.value().as_deref() == Some("one two")
    })
    .expect("Static text should be exposed");
    assert_eq!(text.data().word_starts(), &[4]);
}

#[test]
fn test_accessibility_slider_orientation() {
    let url = "data:text/html,<!DOCTYPE html>               <input id='horizontal' type='range' aria-label='Horizontal'>               <input type='range' aria-label='Vertical' aria-orientation='vertical'>               <input type='number' aria-label='Number'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let horizontal = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::Slider && node.label() == Some("Horizontal".to_owned())
        })
        .expect("Tree should include the horizontal slider");
        assert_eq!(horizontal.orientation(), Some(Orientation::Horizontal));
        let vertical = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::Slider && node.label() == Some("Vertical".to_owned())
        })
        .expect("Tree should include the vertical slider");
        assert_eq!(vertical.orientation(), Some(Orientation::Vertical));
        let number = find_first_matching_node(root, |node| node.role() == Role::SpinButton)
            .expect("Tree should include the number input");
        assert_eq!(number.orientation(), None);
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('horizontal').setAttribute('aria-orientation', 'vertical');",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let horizontal = find_first_matching_node(root, |node| {
        node.role() == Role::Slider && node.label() == Some("Horizontal".to_owned())
    })
    .expect("Tree should still include the slider");
    assert_eq!(horizontal.orientation(), Some(Orientation::Vertical));
}

#[test]
fn test_accessibility_widget_orientation_defaults() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<div role='menu' aria-label='Menu'></div>",
        "<div role='menubar' aria-label='Menu bar'></div>",
        "<div role='tablist' aria-label='Tabs'></div>",
        "<div role='toolbar' aria-label='Toolbar'></div>",
        "<div role='tree' aria-label='Tree'></div>",
        "<div role='treegrid' aria-label='Tree grid'></div>",
        "<div role='separator' aria-label='Separator'></div>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let node_by_label = |label: &str| {
        find_first_matching_node(root.clone(), |node| node.label().as_deref() == Some(label))
            .unwrap_or_else(move || panic!("{label} should be exposed"))
    };
    assert_eq!(node_by_label("Menu").orientation(), Some(Orientation::Vertical));
    assert_eq!(
        node_by_label("Menu bar").orientation(),
        Some(Orientation::Horizontal)
    );
    assert_eq!(
        node_by_label("Tabs").orientation(),
        Some(Orientation::Horizontal)
    );
    assert_eq!(
        node_by_label("Toolbar").orientation(),
        Some(Orientation::Horizontal)
    );
    assert_eq!(node_by_label("Tree").orientation(), Some(Orientation::Vertical));
    assert_eq!(node_by_label("Tree grid").orientation(), None);
    assert_eq!(
        node_by_label("Separator").orientation(),
        Some(Orientation::Horizontal)
    );
}

#[test]
fn test_accessibility_numeric_and_nontext_input_values() {
    let url = "data:text/html,<!DOCTYPE html>               <input id='range' type='range' aria-label='Volume' min='10' max='90' step='5' value='25'>               <input type='number' aria-label='Count' min='1' max='9' value='7'>               <input type='date' aria-label='Day' value='2024-01-02'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let range = find_first_matching_node(root.clone(), |node| node.role() == Role::Slider)
            .expect("Tree should include the range input");
        assert_eq!(range.numeric_value(), Some(25.0));
        assert_eq!(range.min_numeric_value(), Some(10.0));
        assert_eq!(range.max_numeric_value(), Some(90.0));
        assert_eq!(range.numeric_value_step(), Some(5.0));
        assert_eq!(range.value(), None);

        let number = find_first_matching_node(root.clone(), |node| node.role() == Role::SpinButton)
            .expect("Tree should include the number input");
        assert_eq!(number.numeric_value(), Some(7.0));
        assert_eq!(number.min_numeric_value(), Some(1.0));
        assert_eq!(number.max_numeric_value(), Some(9.0));

        let date = find_first_matching_node(root, |node| node.role() == Role::DateInput)
            .expect("Tree should include the date input");
        assert_eq!(date.value().as_deref(), Some("2024-01-02"));
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('range').value = '75'; document.getElementById('range').step = '10';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let range = find_first_matching_node(root, |node| node.role() == Role::Slider)
        .expect("Tree should still include the range input");
    assert_eq!(range.numeric_value(), Some(75.0));
    assert_eq!(range.numeric_value_step(), Some(10.0));
}

#[test]
fn test_accessibility_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' value='e&%23769;&%23129408;'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let (target_node, target_tree, text_run_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let input = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
            .expect("Input should be exposed as a text input");
        assert!(input.data().supports_action(Action::SetTextSelection));
        let text_run = find_first_matching_node(root, |node| node.role() == Role::TextRun)
            .expect("Input should expose its text run");
        let (target_node, target_tree) = input.locate();
        (target_node, target_tree, text_run.locate().0)
    };

    let position = |character_index| TextPosition {
        node: text_run_node,
        character_index,
    };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor: position(2),
            focus: position(1),
        })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "const input = document.getElementById('text'); [input.selectionStart, input.selectionEnd, input.selectionDirection].join(',')",
        ),
        Ok(JSValue::String("2,4,backward".to_owned())),
        "Grapheme positions 1 and 2 are UTF-16 offsets 2 and 4"
    );
}

#[test]
fn test_accessibility_contenteditable_selection_mutation_updates_tree() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>initial</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); getSelection().collapse(editable.firstChild, 2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    assert_eq!(editable.role(), Role::MultilineTextInput);
    let text_run = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("initial")
    })
    .expect("Editable text should be exposed as a text run");
    let selection = editable
        .data()
        .text_selection()
        .expect("Contenteditable caret should be exposed");
    assert_eq!(selection.anchor.node, text_run.locate().0);
    assert_eq!(selection.focus.node, text_run.locate().0);
    assert_eq!(selection.anchor.character_index, 2);
    assert_eq!(selection.focus.character_index, 2);
}

#[test]
fn test_accessibility_contenteditable_backward_selection_direction() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='true'>initial</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); getSelection().setBaseAndExtent(editable.firstChild, 5, editable.firstChild, 1);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let selection = editable
        .data()
        .text_selection()
        .expect("Backward contenteditable selection should be exposed");
    assert_eq!(selection.anchor.character_index, 5);
    assert_eq!(selection.focus.character_index, 1);
}

#[test]
fn test_accessibility_contenteditable_cross_node_selection() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='true'>one<strong>two</strong>three</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); getSelection().setBaseAndExtent(editable.firstChild, 1, editable.lastChild, 2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let one = find_first_matching_node(root.clone(), |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("one")
    })
    .expect("First editable text run should be exposed");
    let three = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("three")
    })
    .expect("Last editable text run should be exposed");
    let selection = editable
        .data()
        .text_selection()
        .expect("Cross-node contenteditable selection should be exposed");
    assert_eq!(selection.anchor.node, one.locate().0);
    assert_eq!(selection.anchor.character_index, 1);
    assert_eq!(selection.focus.node, three.locate().0);
    assert_eq!(selection.focus.character_index, 2);
}

#[test]
fn test_accessibility_contenteditable_element_boundary_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='true'><em>one</em><strong>two</strong></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); getSelection().collapse(editable, 1);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let two = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("two")
    })
    .expect("Following editable text run should be exposed");
    let selection = editable
        .data()
        .text_selection()
        .expect("Element-boundary contenteditable caret should be exposed");
    assert_eq!(selection.anchor.node, two.locate().0);
    assert_eq!(selection.focus.node, two.locate().0);
    assert_eq!(selection.anchor.character_index, 0);
    assert_eq!(selection.focus.character_index, 0);
}

#[test]
fn test_accessibility_contenteditable_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>e&%23769;&%23129408;</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let (target_node, target_tree, text_run_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        assert!(editable.data().supports_action(Action::SetTextSelection));
        let text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("e\u{301}🦀")
        })
        .expect("Editable text should be exposed as a text run");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, text_run.locate().0)
    };

    let position = |character_index| TextPosition {
        node: text_run_node,
        character_index,
    };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor: position(2),
            focus: position(1),
        })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "const selection = getSelection(); [selection.anchorNode.textContent, selection.anchorOffset, selection.focusNode.textContent, selection.focusOffset].join(',')",
        ),
        Ok(JSValue::String("e\u{301}🦀,4,e\u{301}🦀,2".to_owned()))
    );
}

#[test]
fn test_accessibility_dynamic_contenteditable_text_roles() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable'>editable text</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        assert!(
            find_first_matching_node(root, |node| {
                node.role() == Role::Label && node.value().as_deref() == Some("editable text")
            })
            .is_some()
        );
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').setAttribute('contenteditable', 'true');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Dynamic contenteditable host should be exposed");
    assert_eq!(editable.role(), Role::MultilineTextInput);
    assert!(
        find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("editable text")
        })
        .is_some(),
        "Existing text descendants must become editable text runs"
    );
}

#[test]
fn test_accessibility_empty_contenteditable_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); editable.focus(); getSelection().collapse(editable, 0);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Empty contenteditable host should be exposed");
    let empty_text_run = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("")
    })
    .expect("Empty contenteditable host should expose an empty editable text run");
    let selection = editable
        .data()
        .text_selection()
        .expect("Empty contenteditable caret should be exposed");
    assert_eq!(selection.anchor.node, empty_text_run.locate().0);
    assert_eq!(selection.focus.node, empty_text_run.locate().0);
    assert_eq!(selection.anchor.character_index, 0);
    assert_eq!(selection.focus.character_index, 0);
    let bounds = empty_text_run
        .data()
        .bounds()
        .expect("Empty editable text run should expose insertion-point bounds");
    assert_eq!(bounds.width(), 0.0);
    assert!(bounds.height() > 0.0);
    assert_eq!(empty_text_run.data().character_positions(), Some(&[][..]));
    assert_eq!(empty_text_run.data().character_widths(), Some(&[][..]));
}

#[test]
fn test_accessibility_empty_contenteditable_insertion_point_geometry() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='border:5px solid black;padding:10px 20px;font-size:20px;line-height:30px'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); editable.focus(); getSelection().collapse(editable, 0);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let assert_geometry = |tree: &accesskit_consumer::Tree, expected_x_offset: f64, expected_height: f64| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Empty contenteditable host should be exposed");
        let empty_text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .expect("Empty contenteditable host should expose an empty editable text run");
        let host_bounds = editable.data().bounds().expect("Host should have bounds");
        let caret_bounds = empty_text_run
            .data()
            .bounds()
            .expect("Empty editable text run should have insertion-point bounds");
        assert_eq!(caret_bounds.width(), 0.0);
        assert_eq!(caret_bounds.height(), expected_height);
        assert_eq!(caret_bounds.x0, host_bounds.x0 + expected_x_offset);
        assert_eq!(caret_bounds.y0, host_bounds.y0 + 15.0);
    };
    assert_geometry(&tree, 25.0, 30.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const editable=document.getElementById('editable'); editable.style.paddingLeft='40px'; editable.style.lineHeight='40px'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_geometry(&tree, 45.0, 40.0);
}

#[test]
fn test_accessibility_empty_contenteditable_text_alignment_geometry() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='width:200px;border:5px solid black;padding:10px 20px;font-size:20px;line-height:30px;text-align:center'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); editable.focus(); getSelection().collapse(editable, 0);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let assert_x_offset = |tree: &accesskit_consumer::Tree, expected_x_offset: f64| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Empty contenteditable host should be exposed");
        let empty_text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .expect("Empty contenteditable host should expose an empty editable text run");
        let host_bounds = editable.data().bounds().expect("Host should have bounds");
        let caret_bounds = empty_text_run
            .data()
            .bounds()
            .expect("Empty editable text run should have insertion-point bounds");
        assert_eq!(caret_bounds.width(), 0.0);
        assert_eq!(caret_bounds.x0, host_bounds.x0 + expected_x_offset);
    };

    // The fixed 200px content box starts 25px inside the host border box.
    // Center and end alignment move the zero-length line within that content box.
    assert_x_offset(&tree, 125.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{document.getElementById('editable').style.textAlign='right'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_x_offset(&tree, 225.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const editable=document.getElementById('editable'); editable.style.textAlign='center'; editable.style.textIndent='40px'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_x_offset(&tree, 145.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const editable=document.getElementById('editable'); editable.style.textIndent='0px'; editable.style.textAlignLast='end'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_x_offset(&tree, 225.0);
}

#[test]
fn test_accessibility_empty_contenteditable_vertical_insertion_point_geometry() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='writing-mode:vertical-rl;border:5px solid black;padding:10px 20px;font-size:20px;line-height:30px'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); editable.focus(); getSelection().collapse(editable, 0);",
    );
    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "getComputedStyle(document.getElementById('editable')).getPropertyValue('writing-mode')",
        ),
        Ok(JSValue::String("vertical-rl".to_owned()))
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root.clone(), |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Empty contenteditable host should be exposed");
    let empty_text_run = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("")
    })
    .expect("Empty contenteditable host should expose an empty editable text run");
    let host_bounds = editable.data().bounds().expect("Host should have bounds");
    let caret_bounds = empty_text_run
        .data()
        .bounds()
        .expect("Empty editable text run should have insertion-point bounds");
    assert_eq!(caret_bounds.width(), 30.0);
    assert_eq!(caret_bounds.height(), 0.0);
    assert_eq!(caret_bounds.x1, host_bounds.x1 - 25.0);
    assert_eq!(caret_bounds.y0, host_bounds.y0 + 15.0);
}

#[test]
fn test_accessibility_empty_contenteditable_vertical_text_alignment_geometry() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='writing-mode:vertical-rl;height:200px;border:5px solid black;padding:10px 20px;font-size:20px;line-height:30px;text-align:center'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable = document.getElementById('editable'); editable.focus(); getSelection().collapse(editable, 0);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let assert_y_offset = |tree: &accesskit_consumer::Tree, expected_y_offset: f64| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Empty contenteditable host should be exposed");
        let empty_text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .expect("Empty contenteditable host should expose an empty editable text run");
        let host_bounds = editable.data().bounds().expect("Host should have bounds");
        let caret_bounds = empty_text_run
            .data()
            .bounds()
            .expect("Empty editable text run should have insertion-point bounds");
        assert_eq!(caret_bounds.height(), 0.0);
        assert_eq!(caret_bounds.y0, host_bounds.y0 + expected_y_offset);
    };

    // The fixed 200px vertical inline content box starts 15px inside the host border box.
    assert_y_offset(&tree, 115.0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{document.getElementById('editable').style.textAlignLast='end'})()",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_y_offset(&tree, 215.0);
}

#[test]
fn test_accessibility_empty_contenteditable_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let (target_node, target_tree, empty_text_run_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Empty contenteditable host should be exposed");
        let empty_text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .expect("Empty contenteditable host should expose an empty editable text run");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, empty_text_run.locate().0)
    };

    let position = TextPosition {
        node: empty_text_run_node,
        character_index: 0,
    };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection {
            anchor: position,
            focus: position,
        })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "const selection = getSelection(); [selection.anchorNode === document.getElementById('editable'), selection.anchorOffset, selection.isCollapsed].join(',')",
        ),
        Ok(JSValue::String("true,0,true".to_owned()))
    );
}

#[test]
fn test_accessibility_empty_contenteditable_text_run_lifecycle() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        assert!(
            find_first_matching_node(root, |node| {
                node.role() == Role::TextRun && node.value().as_deref() == Some("")
            })
            .is_some(),
            "Initially empty contenteditable host should expose an empty text run"
        );
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').textContent = 'x';",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("x")
        })
        .is_some()
    });
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        assert!(
            find_first_matching_node(root.clone(), |node| {
                node.role() == Role::TextRun && node.value().as_deref() == Some("x")
            })
            .is_some(),
            "Inserted editable text should replace the synthetic empty text run"
        );
        assert!(
            find_first_matching_node(root, |node| {
                node.role() == Role::TextRun && node.value().as_deref() == Some("")
            })
            .is_none(),
            "Synthetic empty text run should be removed once real content exists"
        );
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').textContent = '';",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .is_some()
    });
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("")
        })
        .is_some(),
        "Deleting all editable content should recreate the synthetic empty text run"
    );
}

#[test]
fn test_accessibility_contenteditable_line_break_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<br></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable=document.getElementById('editable'); editable.focus(); getSelection().collapse(editable,2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let line_break = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.value().as_deref() == Some("\n")
    })
    .expect("Editable line break should be exposed as a newline text run");
    let editable = find_first_matching_node(root, |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let selection = editable.data().text_selection().expect("Caret should be exposed");
    assert_eq!(selection.anchor.node, line_break.locate().0);
    assert_eq!(selection.focus.node, line_break.locate().0);
    assert_eq!(selection.anchor.character_index, 1);
    assert_eq!(selection.focus.character_index, 1);
}

#[test]
fn test_accessibility_contenteditable_line_break_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<br></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let (target_node, target_tree, line_break_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let line_break = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("\n")
        })
        .expect("Editable line break should be exposed as a newline text run");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, line_break.locate().0)
    };
    for (character_index, expected) in [(0, 1), (1, 2)] {
        let position = TextPosition { node: line_break_node, character_index };
        servo_test.servo.forward_accessibility_action(ActionRequest {
            action: Action::SetTextSelection,
            target_tree,
            target_node,
            data: Some(ActionData::SetTextSelection(TextSelection { anchor: position, focus: position })),
        });
        let expected = Ok(JSValue::String(format!("true,{expected},true")));
        let mut actual = None;
        // Translating the action into a script selection update requires a layout/script
        // round trip. Wait for that result rather than assuming the first accessibility
        // update is already the post-action update.
        for _ in 0..8 {
            update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
            actual = Some(evaluate_javascript(
                &servo_test,
                webview.clone(),
                "(()=>{const selection=getSelection(); return [selection.anchorNode===document.getElementById('editable'),selection.anchorOffset,selection.isCollapsed].join(',')})()",
            ));
            if actual == Some(expected.clone()) {
                break;
            }
        }
        assert_eq!(actual, Some(expected));
    }
}

#[test]
fn test_accessibility_nested_contenteditable_line_break_selection() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<span id='wrap'><br></span></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable=document.getElementById('editable'); editable.focus(); getSelection().collapse(editable,2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let (target_node, target_tree, line_break_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let line_break = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("\n")
        })
        .expect("Nested editable line break should be exposed as a newline text run");
        let editable = find_first_matching_node(root, |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let selection = editable.data().text_selection().expect("Caret should be exposed");
        assert_eq!(selection.anchor.node, line_break.locate().0);
        assert_eq!(selection.anchor.character_index, 1);
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, line_break.locate().0)
    };

    let position = TextPosition { node: line_break_node, character_index: 1 };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection { anchor: position, focus: position })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "(()=>{const selection=getSelection(); return [selection.anchorNode===document.getElementById('wrap'),selection.anchorOffset,selection.isCollapsed].join(',')})()",
        ),
        Ok(JSValue::String("true,1,true".to_owned()))
    );
}

#[test]
fn test_accessibility_contenteditable_embedded_object_selection_endpoints() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<canvas id='object' width='20' height='10'></canvas>two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    for (dom_offset, expected_character_index) in [(1, 0), (2, 1)] {
        let _ = evaluate_javascript(
            &servo_test,
            webview.clone(),
            &format!(
                "(()=>{{const editable=document.getElementById('editable'); getSelection().collapse(editable,{dom_offset})}})()",
            ),
        );
        update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let object = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::Canvas &&
                node.data().is_embedded_object_text_unit() == Some(true)
        })
        .expect("Editable canvas should be exposed as an embedded object text unit");
        assert_eq!(object.data().character_lengths(), &[3]);
        let editable = find_first_matching_node(root, |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let selection = editable.data().text_selection().expect("Caret should be exposed");
        assert_eq!(selection.anchor.node, object.locate().0);
        assert_eq!(selection.focus.node, object.locate().0);
        assert_eq!(selection.anchor.character_index, expected_character_index);
        assert_eq!(selection.focus.character_index, expected_character_index);
    }
}

#[test]
fn test_accessibility_contenteditable_embedded_object_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<canvas id='object' width='20' height='10'></canvas>two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let (target_node, target_tree, object_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let object = find_first_matching_node(root, |node| {
            node.role() == Role::Canvas &&
                node.data().is_embedded_object_text_unit() == Some(true)
        })
        .expect("Editable canvas should be exposed as an embedded object text unit");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, object.locate().0)
    };
    for (character_index, expected) in [(0, 1), (1, 2)] {
        let position = TextPosition { node: object_node, character_index };
        servo_test.servo.forward_accessibility_action(ActionRequest {
            action: Action::SetTextSelection,
            target_tree,
            target_node,
            data: Some(ActionData::SetTextSelection(TextSelection { anchor: position, focus: position })),
        });
        let expected = Ok(JSValue::String(format!("true,{expected},true")));
        let mut actual = None;
        // Forwarding an action only schedules the layout pass that translates it into a
        // script selection action. Wait for the resulting selection across the small
        // layout/script round trip rather than assuming that one accessibility update
        // is already the post-action update.
        for _ in 0..8 {
            update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
            actual = Some(evaluate_javascript(
                &servo_test,
                webview.clone(),
                "(()=>{const selection=getSelection(); return [selection.anchorNode===document.getElementById('editable'),selection.anchorOffset,selection.isCollapsed].join(',')})()",
            ));
            if actual == Some(expected.clone()) {
                break;
            }
        }
        assert_eq!(actual, Some(expected));
    }
}

#[test]
fn test_accessibility_contenteditable_block_replaced_object_is_text_unit() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<canvas id='object' width='20' height='10' style='display:block'></canvas>two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let object = find_first_matching_node(root, |node| {
        node.role() == Role::Canvas &&
            node.data().is_embedded_object_text_unit() == Some(true)
    })
    .expect("Block-level canvas should still be exposed as an embedded object text unit");
    assert_eq!(object.data().character_lengths(), &[3]);
}

#[test]
fn test_accessibility_contenteditable_form_control_is_platform_leaf_text_unit() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>a<button id='object'>label</button>b</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let object = find_first_matching_node(root.clone(), |node| {
        node.role() == Role::Button &&
            node.data().is_embedded_object_text_unit() == Some(true)
    })
    .expect("Editable button should be exposed as an embedded object text unit");
    assert_eq!(object.data().character_lengths(), &[3]);
    let editable = find_first_matching_node(root, |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    assert_eq!(editable.document_range().text(), "a\u{fffc}b");
}

#[test]
fn test_accessibility_contenteditable_selection_crossing_host_is_clamped() {
    let url = "data:text/html,<!DOCTYPE html><div id='before'>before</div><div id='editable' contenteditable='plaintext-only'>inside</div><div id='after'>after</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    for (script, expected) in [
        (
            "before.firstChild,1,editable.firstChild,2",
            Some((0, 2)),
        ),
        (
            "editable.firstChild,2,after.firstChild,2",
            Some((2, 6)),
        ),
        (
            "before.firstChild,1,after.firstChild,2",
            Some((0, 6)),
        ),
        (
            "editable.firstChild,2,before.firstChild,1",
            Some((2, 0)),
        ),
        (
            "after.firstChild,1,after.firstChild,2",
            None,
        ),
    ] {
        let _ = evaluate_javascript(
            &servo_test,
            webview.clone(),
            &format!(
                "(()=>{{const before=document.getElementById('before'); const editable=document.getElementById('editable'); const after=document.getElementById('after'); getSelection().setBaseAndExtent({script})}})()",
            ),
        );
        let selection_matches = |tree: &accesskit_consumer::Tree| {
            let root = assert_tree_structure_and_get_root_web_area(tree);
            let Some(editable) = find_first_matching_node(root, |node| {
                node.data().is_content_editable() == Some(true)
            }) else {
                return false;
            };
            match (editable.data().text_selection(), expected) {
                (Some(selection), Some((expected_anchor, expected_focus))) => {
                    selection.anchor.character_index == expected_anchor &&
                        selection.focus.character_index == expected_focus
                },
                (None, None) => true,
                _ => false,
            }
        };
        update_tree_until(&servo_test, &delegate, &mut tree, selection_matches);
    }
}

#[test]
fn test_accessibility_contenteditable_selection_spanning_multiple_hosts() {
    let url = "data:text/html,<!DOCTYPE html><div id='before'>before</div><div id='first' contenteditable='plaintext-only'>one</div><div>separator</div><div id='second' contenteditable='plaintext-only'>two</div><div id='after'>after</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const before=document.getElementById('before'); const after=document.getElementById('after'); getSelection().setBaseAndExtent(before.firstChild,1,after.firstChild,1)})()",
    );

    let host_selection_matches = |tree: &accesskit_consumer::Tree, expected: Option<(usize, usize)>| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let hosts = find_all_matching_nodes_in_tree_order(root, |node| {
            node.data().is_content_editable() == Some(true)
        });
        if hosts.len() != 2 {
            return false;
        }
        hosts.iter().all(|host| {
            match (host.data().text_selection(), expected) {
                (Some(selection), Some((expected_anchor, expected_focus))) => {
                    selection.anchor.character_index == expected_anchor &&
                        selection.focus.character_index == expected_focus
                },
                (None, None) => true,
                _ => false,
            }
        })
    };
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        host_selection_matches(tree, Some((0, 3)))
    });

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "(()=>{const after=document.getElementById('after'); getSelection().setBaseAndExtent(after.firstChild,1,after.firstChild,2)})()",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        host_selection_matches(tree, None)
    });
}

#[test]
fn test_accessibility_contenteditable_empty_element_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one<span id='empty'></span>two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus(); getSelection().collapse(document.getElementById('empty'),0);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root, |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let selection = editable.data().text_selection().expect("Caret in empty element should be exposed");
    assert_eq!(selection.anchor.character_index, 3);
    assert_eq!(selection.focus.character_index, 3);
}

#[test]
fn test_accessibility_contenteditable_collapsed_whitespace_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one  two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable=document.getElementById('editable'); editable.focus(); getSelection().collapse(editable.firstChild,5);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root, |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let selection = editable.data().text_selection().expect("Caret should be exposed");
    assert_eq!(selection.anchor.character_index, 4);
    assert_eq!(selection.focus.character_index, 4);
}

#[test]
fn test_accessibility_contenteditable_collapsed_whitespace_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>one  two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let (target_node, target_tree, text_run_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("one two")
        })
        .expect("Collapsed rendered text should be exposed");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, text_run.locate().0)
    };
    let position = TextPosition { node: text_run_node, character_index: 4 };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection { anchor: position, focus: position })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "(()=>{const selection=getSelection(); return [selection.anchorNode===document.getElementById('editable').firstChild,selection.anchorOffset,selection.isCollapsed].join(',')})()",
        ),
        Ok(JSValue::String("true,5,true".to_owned()))
    );
}

#[test]
fn test_accessibility_contenteditable_expanding_text_transform_caret() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='text-transform:uppercase'>a%C3%9Fb</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const editable=document.getElementById('editable'); editable.focus(); getSelection().collapse(editable.firstChild,2);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let editable = find_first_matching_node(root, |node| {
        node.data().is_content_editable() == Some(true)
    })
    .expect("Contenteditable host should be exposed");
    let selection = editable.data().text_selection().expect("Caret should be exposed");
    assert_eq!(selection.anchor.character_index, 3);
    assert_eq!(selection.focus.character_index, 3);
}

#[test]
fn test_accessibility_contenteditable_expanding_text_transform_set_text_selection_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only' style='text-transform:uppercase'>a%C3%9Fb</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('editable').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let (target_node, target_tree, text_run_node) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root.clone(), |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should be exposed");
        let text_run = find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.value().as_deref() == Some("ASSB")
        })
        .expect("Uppercase transformed text should be exposed");
        let (target_node, target_tree) = editable.locate();
        (target_node, target_tree, text_run.locate().0)
    };
    let position = TextPosition { node: text_run_node, character_index: 3 };
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetTextSelection,
        target_tree,
        target_node,
        data: Some(ActionData::SetTextSelection(TextSelection { anchor: position, focus: position })),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "(()=>{const selection=getSelection(); return [selection.anchorNode===document.getElementById('editable').firstChild,selection.anchorOffset,selection.isCollapsed].join(',')})()",
        ),
        Ok(JSValue::String("true,2,true".to_owned()))
    );
}

#[test]
fn test_accessibility_contenteditable_value_action() {
    let url = "data:text/html,<!DOCTYPE html><div id='editable' contenteditable='plaintext-only'>initial</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let (target_node, target_tree) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let editable = find_first_matching_node(root, |node| {
            node.data().is_content_editable() == Some(true)
        })
        .expect("Contenteditable host should expose its direct state");
        assert!(editable.data().supports_action(Action::Focus));
        assert!(editable.data().supports_action(Action::SetValue));
        assert!(editable.data().supports_action(Action::ReplaceSelectedText));
        editable.locate()
    };

    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::SetValue,
        target_tree,
        target_node,
        data: Some(ActionData::Value("replacement".into())),
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    assert_eq!(
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('editable').textContent",
        ),
        Ok(JSValue::String("replacement".to_owned()))
    );
}

#[test]
fn test_accessibility_color_input_value() {
    let url = "data:text/html,<!DOCTYPE html><input id='color' type='color' value='%23ff0000' aria-label='Color'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_color = |tree: &accesskit_consumer::Tree, red, green, blue| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let input = find_first_matching_node(root, |node| node.role() == Role::ColorWell)
            .expect("Color input should be exposed");
        let color = input.data().color_value().expect("Color value should be exposed");
        assert_eq!((color.red, color.green, color.blue, color.alpha), (red, green, blue, 255));
    };
    assert_color(&tree, 255, 0, 0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('color').value='#00ff00';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_color(&tree, 0, 255, 0);
}

#[test]
fn test_accessibility_form_control_placeholder_title_names() {
    let url = "data:text/html,<!DOCTYPE html>               <input id='placeholder' placeholder='  Your   name  '>               <input id='title' title='Title name'>               <input id='label' placeholder='Placeholder name' aria-label='ARIA name'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_name = |tree: &accesskit_consumer::Tree, index: usize, expected: &str| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let inputs: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
            node.role() == Role::TextInput
        });
        assert_eq!(inputs[index].label(), Some(expected.to_owned()));
    };
    assert_name(&tree, 0, "Your name");
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let inputs: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::TextInput
    });
    assert_eq!(inputs[1].label(), None);
    assert_eq!(inputs[1].data().tooltip(), Some("Title name"));
    assert_name(&tree, 2, "ARIA name");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('placeholder').setAttribute('placeholder', 'New name');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_name(&tree, 0, "New name");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('title').removeAttribute('title');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let inputs: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::TextInput
    });
    assert_eq!(inputs[1].label(), None);
    assert_eq!(inputs[1].data().tooltip(), None);
}

#[test]
fn test_accessibility_link_url() {
    let url = "data:text/html,<!DOCTYPE html>               <a id='link' href='https://example.com/start'>Example</a>               <a>Not a link</a>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_urls = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let links: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
            node.role() == Role::Link
        });
        assert_eq!(links.len(), 1);
        assert_eq!(links[0].data().url(), Some(expected));
    };
    assert_urls(&tree, "https://example.com/start");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('link').setAttribute('href', 'https://example.com/changed');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_urls(&tree, "https://example.com/changed");
}

#[test]
fn test_accessibility_language() {
    let url = "data:text/html,<!DOCTYPE html>               <span id='language' lang='fr-CA'>Bonjour</span><span>Hello</span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_languages = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let french = find_first_matching_node(root.clone(), |node| {
            node.data().html_tag() == Some("span") && node.data().language() != None
        })
        .expect("French span should expose a language");
        assert_eq!(french.data().language(), Some(expected));
        let english = find_first_matching_node(root, |node| {
            node.data().html_tag() == Some("span") && node.data().language() == None
        })
        .expect("Span without lang should not expose a language");
        assert_eq!(english.data().language(), None);
    };
    assert_languages(&tree, "fr-CA");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('language').setAttribute('lang', 'es');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_languages(&tree, "es");
}

#[test]
fn test_accessibility_role_description() {
    let url = "data:text/html,<!DOCTYPE html>               <button id='control' aria-roledescription='color picker'>Color</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_description = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let control = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(control.data().role_description(), Some(expected));
    };
    assert_description(&tree, "color picker");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('control').setAttribute('aria-roledescription', 'swatch');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_description(&tree, "swatch");
}

#[test]
fn test_accessibility_font_attributes() {
    let url = "data:text/html,<!DOCTYPE html>               <span id='text' style='font-size:20px;font-weight:700;font-style:italic;color:rgb(255,0,0)'>Styled</span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_attributes = |tree: &accesskit_consumer::Tree, size, italic, color_channels| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let text = find_first_matching_node(root, |node| {
            matches!(node.role(), Role::TextRun | Role::Label)
        })
        .expect("Static text should be exposed");
        assert_eq!(text.data().font_size(), Some(size));
        assert_eq!(text.data().font_weight(), Some(700.0));
        assert_eq!(text.data().is_italic(), italic);
        let color = text.data().foreground_color().expect("Text color should be exposed");
        assert_eq!((color.red, color.green, color.blue, color.alpha), color_channels);
    };
    assert_attributes(&tree, 20.0, true, (255, 0, 0, 255));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.fontSize='24px';document.getElementById('text').style.fontStyle='normal';document.getElementById('text').style.color='rgb(0,0,255)';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_attributes(&tree, 24.0, false, (0, 0, 255, 255));
}

#[test]
fn test_accessibility_text_align() {
    let url = "data:text/html,<!DOCTYPE html>               <div id='text' style='text-align:center'>Aligned</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_align = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let text = find_first_matching_node(root, |node| {
            matches!(node.role(), Role::TextRun | Role::Label)
        })
        .expect("Static text should be exposed");
        assert_eq!(text.data().text_align(), Some(expected));
    };
    assert_align(&tree, TextAlign::Center);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.textAlign='right';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_align(&tree, TextAlign::Right);
}

#[test]
fn test_accessibility_text_decorations() {
    let url = "data:text/html,<!DOCTYPE html>               <span id='text' style='text-decoration:underline dotted rgb(255,0,0)'>Decorated</span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| matches!(node.role(), Role::TextRun | Role::Label))
        .expect("Static text should be exposed");
    let underline = text.data().underline().expect("Underline should be exposed");
    assert_eq!(underline.style, TextDecorationStyle::Dotted);
    assert_eq!((underline.color.red, underline.color.green, underline.color.blue), (255, 0, 0));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.textDecorationLine='line-through';document.getElementById('text').style.textDecorationStyle='solid';document.getElementById('text').style.textDecorationColor='rgb(0,255,0)';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| matches!(node.role(), Role::TextRun | Role::Label))
        .expect("Static text should be exposed");
    assert_eq!(text.data().underline(), None);
    let strike = text.data().strikethrough().expect("Strikethrough should be exposed");
    assert_eq!(strike.style, TextDecorationStyle::Solid);
    assert_eq!((strike.color.red, strike.color.green, strike.color.blue), (0, 255, 0));
}

#[test]
fn test_accessibility_font_family() {
    let url = "data:text/html,<!DOCTYPE html><div style='font-family:monospace'>mono</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("mono".to_owned()))
        .expect("Static text should be exposed");
    assert_eq!(text.data().font_family(), Some("monospace"));
}

#[test]
fn test_accessibility_text_vertical_offset() {
    let url = "data:text/html,<!DOCTYPE html><span id='text' style='vertical-align:super'>superscript</span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_offset = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let text = find_first_matching_node(root, |node| {
            matches!(node.role(), Role::TextRun | Role::Label)
        })
        .expect("Text should be exposed");
        assert_eq!(text.data().vertical_offset(), expected);
    };
    assert_offset(&tree, Some(accesskit::VerticalOffset::Superscript));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.verticalAlign='sub';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_offset(&tree, Some(accesskit::VerticalOffset::Subscript));
}

#[test]
fn test_accessibility_text_background_color() {
    let url = "data:text/html,<!DOCTYPE html><div id='text' style='background-color:rgb(10,20,30)'>highlighted</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("highlighted".to_owned()))
        .expect("Static text should be exposed");
    let color = text.data().background_color().expect("Background color should be exposed");
    assert_eq!((color.red, color.green, color.blue, color.alpha), (10, 20, 30, 255));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.backgroundColor='transparent';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("highlighted".to_owned()))
        .expect("Static text should be exposed");
    assert_eq!(text.data().background_color(), None);
}

#[test]
fn test_accessibility_text_overline() {
    let url = "data:text/html,<!DOCTYPE html><div id='text' style='text-decoration:overline dashed rgb(1,2,3)'>over</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("over".to_owned()))
        .expect("Static text should be exposed");
    let overline = text.data().overline().expect("Overline should be exposed");
    assert_eq!(overline.style, TextDecorationStyle::Dashed);
    assert_eq!((overline.color.red, overline.color.green, overline.color.blue), (1, 2, 3));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').style.textDecorationLine='none';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("over".to_owned()))
        .expect("Static text should be exposed");
    assert_eq!(text.data().overline(), None);
}

#[test]
fn test_accessibility_text_decoration_propagation() {
    let url = "data:text/html,<!DOCTYPE html>               <div style='text-decoration:underline dotted rgb(255,0,0)'><span><em>nested</em></span></div>               <div style='text-decoration:underline'><span style='display:inline-block'>blocked</span></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let nested = find_first_matching_node(root.clone(), |node| node.value() == Some("nested".to_owned()))
        .expect("Nested text should be exposed");
    let underline = nested.data().underline().expect("Propagated underline should be exposed");
    assert_eq!(underline.style, TextDecorationStyle::Dotted);
    assert_eq!((underline.color.red, underline.color.green, underline.color.blue), (255, 0, 0));
    let blocked = find_first_matching_node(root, |node| node.value() == Some("blocked".to_owned()))
        .expect("Inline-block text should be exposed");
    assert_eq!(blocked.data().underline(), None);
}

#[test]
fn test_accessibility_aria_invalid() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' aria-invalid='spelling'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root, |node| node.role() == Role::TextInput)
        .expect("Input should be exposed");
    assert_eq!(input.data().invalid(), Some(Invalid::Spelling));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').setAttribute('aria-invalid','grammar');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root, |node| node.role() == Role::TextInput)
        .expect("Input should be exposed");
    assert_eq!(input.data().invalid(), Some(Invalid::Grammar));
}

#[test]
fn test_accessibility_aria_control_states() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' aria-required='true' aria-readonly='true' aria-placeholder='ARIA hint'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root, |node| node.role() == Role::TextInput)
        .expect("Input should be exposed");
    assert!(input.data().is_required());
    assert!(input.data().is_read_only());
    assert_eq!(input.data().placeholder(), Some("ARIA hint"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').setAttribute('aria-disabled','true');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root, |node| node.role() == Role::TextInput)
        .expect("Input should be exposed");
    assert!(input.data().is_disabled());
}

#[test]
fn test_accessibility_aria_description() {
    let url = "data:text/html,<!DOCTYPE html><button id='button' aria-description='More details'>Go</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let button = find_first_matching_node(root, |node| node.role() == Role::Button)
        .expect("Button should be exposed");
    assert_eq!(button.data().description(), Some("More details"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('button').setAttribute('aria-description','Updated details');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let button = find_first_matching_node(root, |node| node.role() == Role::Button)
        .expect("Button should be exposed");
    assert_eq!(button.data().description(), Some("Updated details"));
}

#[test]
fn test_accessibility_generic_aria_names() {
    let url = "data:text/html,<!DOCTYPE html><button id='control' aria-label='Save document'>Visible text</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_control_label = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let control = find_first_matching_node(root, |node| node.role() == Role::Button)
        .expect("Control should be exposed");
        assert_eq!(control.label().as_deref(), Some(expected));
    };
    assert_control_label(&tree, "Save document");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('control').removeAttribute('aria-label');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_control_label(&tree, "Visible text");
}

#[test]
fn test_accessibility_aria_toggle_states() {
    let url = "data:text/html,<!DOCTYPE html><button id='button' aria-expanded='true' aria-pressed='mixed'>Toggle</button>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_states = |tree: &accesskit_consumer::Tree, expanded, toggled| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let button = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(button.data().is_expanded(), expanded);
        assert_eq!(button.data().toggled(), toggled);
    };
    assert_states(&tree, Some(true), Some(Toggled::Mixed));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('button').setAttribute('aria-expanded','false');document.getElementById('button').setAttribute('aria-pressed','true');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_states(&tree, Some(false), Some(Toggled::True));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('button').removeAttribute('aria-expanded');document.getElementById('button').removeAttribute('aria-pressed');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_states(&tree, None, None);
}

#[test]
fn test_accessibility_aria_describedby() {
    let url = "data:text/html,<!DOCTYPE html><button id='button' aria-describedby='first second' aria-description='fallback'>Go</button><span id='first'>First <b>details</b></span><span id='second'> Second line </span>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let assert_description = |tree: &accesskit_consumer::Tree, expected| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let button = find_first_matching_node(root, |node| node.role() == Role::Button)
            .expect("Button should be exposed");
        assert_eq!(button.data().description(), Some(expected));
    };
    assert_description(&tree, "First details Second line");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('first').textContent='Updated details';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_description(&tree, "Updated details Second line");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('button').removeAttribute('aria-describedby');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_description(&tree, "fallback");
}

#[test]
fn test_accessibility_text_direction() {
    let url = "data:text/html,<!DOCTYPE html>               <div>Left to right</div><div style='direction:rtl'>Right to left</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let rtl = find_first_matching_node(root.clone(), |node| node.value() == Some("Right to left".to_owned()))
        .expect("RTL text should be exposed");
    assert_eq!(rtl.data().text_direction(), Some(TextDirection::RightToLeft));
    let ltr = find_first_matching_node(root, |node| node.value() == Some("Left to right".to_owned()))
        .expect("LTR text should be exposed");
    assert_eq!(ltr.data().text_direction(), Some(TextDirection::LeftToRight));
}

#[test]
fn test_accessibility_text_character_geometry() {
    let url = "data:text/html,<!DOCTYPE html>               <div style='position:absolute;left:0;top:0;font:16px/20px serif'>abcd efgh</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text = find_first_matching_node(root, |node| node.value() == Some("abcd efgh".to_owned()))
        .expect("Static text should be exposed");
    let lengths = text.data().character_lengths();
    let positions = text
        .data()
        .character_positions()
        .expect("Simple text should expose character positions");
    let widths = text
        .data()
        .character_widths()
        .expect("Simple text should expose character widths");
    assert_eq!(positions.len(), lengths.len());
    assert_eq!(widths.len(), lengths.len());
    assert_eq!(positions[0], 0.0);
    assert!(positions.windows(2).all(|pair| pair[1] > pair[0]));
    assert!(widths.iter().all(|width| *width > 0.0));
    let end = positions.last().unwrap() + widths.last().unwrap();
    let bounds_width = (text.data().bounds().unwrap().x1 - text.data().bounds().unwrap().x0) as f32;
    assert!((end - bounds_width).abs() < 1.0, "end {end} should match bounds width {bounds_width}");
}

#[test]
fn test_accessibility_placeholder_is_not_editable_text_content() {
    let url = "data:text/html,<!DOCTYPE html><input aria-label='Text' placeholder='hint'>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
        .expect("Input should be exposed as a text input");
    assert_eq!(input.placeholder(), Some("hint"));
    assert_eq!(input.value().as_deref(), Some(""));
    assert!(
        find_first_matching_node(root.clone(), |node| {
            node.role() == Role::TextRun && node.data().value() == Some("hint")
        })
        .is_none(),
        "Placeholder presentation must not be exposed as editable text"
    );
    assert!(
        find_first_matching_node(root, |node| {
            node.role() == Role::TextRun && node.data().value() == Some("")
        })
        .is_some(),
        "The empty editor text run must remain exposed"
    );
}

#[test]
fn test_accessibility_empty_input_caret() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' placeholder='hint'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').focus();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let input = find_first_matching_node(root.clone(), |node| node.role() == Role::TextInput)
        .expect("Input should be exposed as a text input");
    let empty_text_run = find_first_matching_node(root, |node| {
        node.role() == Role::TextRun && node.data().value() == Some("")
    })
    .expect("Empty input should expose an empty editable text run");
    let selection = input
        .data()
        .text_selection()
        .expect("Focused empty input should expose a caret");
    assert_eq!(selection.anchor.node, empty_text_run.locate().0);
    assert_eq!(selection.focus.node, empty_text_run.locate().0);
    assert_eq!(selection.anchor.character_index, 0);
    assert_eq!(selection.focus.character_index, 0);
}

#[test]
fn test_accessibility_dynamic_input_text_updates() {
    let url = "data:text/html,<!DOCTYPE html><input id='text' aria-label='Text' value='one'>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('text').value = 'two';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let text_run = find_first_matching_node(root, |node| node.role() == Role::TextRun)
        .expect("Input should expose its text run");
    assert_eq!(text_run.value().as_deref(), Some("two"));
}

#[test]
fn test_accessibility_numeric_input_increment_decrement_actions() {
    let url = "data:text/html,<!DOCTYPE html>               <input id='range' type='range' aria-label='Volume' min='10' max='90' step='5' value='25'>               <input type='range' aria-label='Disabled volume' step='5' value='25' disabled>               <input type='range' aria-label='Readonly volume' step='5' value='25' readonly>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "window.numericEvents = []; const range = document.getElementById('range'); range.addEventListener('input', () => numericEvents.push('input')); range.addEventListener('change', () => numericEvents.push('change'));",
    );

    let (target_node, target_tree) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let range = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::Slider && node.label() == Some("Volume".to_owned())
        })
        .expect("Tree should include the enabled range input");
        assert!(range.data().supports_action(Action::Increment));
        assert!(range.data().supports_action(Action::Decrement));
        let disabled = find_first_matching_node(root.clone(), |node| {
            node.role() == Role::Slider && node.label() == Some("Disabled volume".to_owned())
        })
        .expect("Tree should include the disabled range input");
        assert!(!disabled.data().supports_action(Action::Increment));
        assert!(!disabled.data().supports_action(Action::Decrement));
        let readonly = find_first_matching_node(root, |node| {
            node.role() == Role::Slider && node.label() == Some("Readonly volume".to_owned())
        })
        .expect("Tree should include the readonly range input");
        assert!(readonly.data().supports_action(Action::Increment));
        assert!(readonly.data().supports_action(Action::Decrement));
        range.locate()
    };

    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Increment,
        target_tree,
        target_node,
        data: None,
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 2);
    let (target_node, target_tree) = {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let range = find_first_matching_node(root, |node| {
            node.role() == Role::Slider && node.label() == Some("Volume".to_owned())
        })
        .expect("Tree should still include the range input");
        assert_eq!(range.numeric_value(), Some(30.0));
        range.locate()
    };
    assert_eq!(
        evaluate_javascript(&servo_test, webview.clone(), "window.numericEvents.join(',')"),
        Ok(JSValue::String("input,change".to_owned()))
    );

    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Decrement,
        target_tree,
        target_node,
        data: None,
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 2);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let range = find_first_matching_node(root, |node| {
        node.role() == Role::Slider && node.label() == Some("Volume".to_owned())
    })
    .expect("Tree should still include the range input");
    assert_eq!(range.numeric_value(), Some(25.0));
    assert_eq!(
        evaluate_javascript(&servo_test, webview.clone(), "window.numericEvents.join(',')"),
        Ok(JSValue::String("input,change,input,change".to_owned()))
    );
}

#[test]
fn test_accessibility_option_disabled_state() {
    let url = "data:text/html,<!DOCTYPE html><datalist id='cities'><option id='option' disabled>Paris</option></datalist>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let option_state = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let option = find_first_matching_node(root, |node| {
            node.data().html_id() == Some("option")
        })
        .expect("option should be exposed");
        assert_eq!(option.role(), Role::ListBoxOption);
        option.data().is_disabled()
    };
    assert_eq!(option_state(&tree), true);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('option').removeAttribute('disabled');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(option_state(&tree), false);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('option').setAttribute('aria-disabled','true');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(option_state(&tree), true);
}

#[test]
fn test_accessibility_select_expanded_state() {
    let url = "data:text/html,<!DOCTYPE html><select aria-label='Choices'><option selected>One</option><option disabled>Two</option></select>";
    let (servo_test, delegate, _webview, mut tree) = build_webview_and_tree(url);
    fn select_node<'tree>(
        tree: &'tree accesskit_consumer::Tree,
    ) -> accesskit_consumer::NodeRef<'tree> {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.role() == Role::ComboBox)
            .expect("select should be exposed")
    }
    assert_eq!(select_node(&tree).data().is_expanded(), Some(false));

    let (target_node, target_tree) = select_node(&tree).locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    });
    servo_test.spin(|| delegate.number_of_controls_shown.get() == 0);
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(select_node(&tree).data().is_expanded(), Some(true));

    let control = delegate
        .controls_shown
        .borrow_mut()
        .pop()
        .expect("select control should be shown");
    let servo::EmbedderControl::SelectElement(select) = control else {
        panic!("expected select control");
    };
    select.submit();
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(select_node(&tree).data().is_expanded(), Some(false));

    let (target_node, target_tree) = select_node(&tree).locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    });
    servo_test.spin(|| delegate.number_of_controls_shown.get() < 2);
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(select_node(&tree).data().is_expanded(), Some(true));

    let (target_node, target_tree) = select_node(&tree).locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    });
    for _ in 0..10 {
        servo_test.servo.spin_event_loop();
    }
    assert_eq!(delegate.number_of_controls_shown.get(), 2);

    let _ = evaluate_javascript(
        &servo_test,
        _webview.clone(),
        "document.querySelector('select').disabled = true;",
    );
    servo_test.spin(|| delegate.number_of_controls_hidden.get() == 0);
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(select_node(&tree).data().is_expanded(), Some(false));
}

#[test]
fn test_accessibility_select_listbox_activation_does_not_open_picker() {
    let url = "data:text/html,<!DOCTYPE html><select aria-label='Choices' multiple size='1'><option selected>One</option><option>Two</option></select>";
    let (servo_test, delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("listbox select should be exposed");
    let (target_node, target_tree) = select.locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    });
    for _ in 0..10 {
        servo_test.servo.spin_event_loop();
    }
    assert_eq!(delegate.number_of_controls_shown.get(), 0);
}

#[test]
fn test_accessibility_select_listbox_semantics() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='multiple' multiple aria-label='Choices'>",
        "<option selected>One</option><option disabled>Two</option>",
        "</select>",
        "<select id='sized' size='2' aria-label='More'>",
        "<option selected>Three</option><option>Four</option>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = |id: &str| {
        find_first_matching_node(root.clone(), |node| node.data().html_id() == Some(id))
            .expect("select should be exposed")
    };
    let multiple = select("multiple");
    assert_eq!(multiple.role(), Role::ListBox);
    assert_eq!(multiple.data().is_multiselectable(), true);
    assert_eq!(multiple.data().has_popup(), None);
    assert_eq!(multiple.orientation(), Some(Orientation::Vertical));
    assert_eq!(multiple.value(), None);
    let sized = select("sized");
    assert_eq!(sized.role(), Role::ListBox);
    assert_eq!(sized.data().is_multiselectable(), false);
    assert_eq!(sized.data().has_popup(), None);
    assert_eq!(sized.orientation(), Some(Orientation::Vertical));
    assert_eq!(sized.value(), None);
    let options: Vec<_> = multiple.children().collect();
    assert_eq!(options.len(), 2);
    assert!(options.iter().all(|option| option.role() == Role::ListBoxOption));
    assert_eq!(options[0].data().label().as_deref(), Some("One"));
    assert_eq!(options[0].data().is_selected(), Some(true));
    assert_eq!(options[1].data().label().as_deref(), Some("Two"));
    assert_eq!(options[1].data().is_selected(), Some(false));
    assert!(options[1].data().is_disabled());
    assert_eq!(
        options[0].children().next().map(|text| text.value()),
        Some(Some("One".into()))
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('multiple').removeAttribute('multiple');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root.clone(), |node| {
        node.data().html_id() == Some("multiple")
    })
    .expect("select should be exposed");
    assert_eq!(select.role(), Role::ComboBox);
    assert_eq!(select.data().is_multiselectable(), false);
    assert_eq!(select.data().has_popup(), Some(HasPopup::Listbox));
    assert_eq!(select.data().is_expanded(), Some(false));
    assert_eq!(select.orientation(), None);
    assert_eq!(select.value().as_deref(), Some("One"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('multiple').setAttribute('size', '2');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root.clone(), |node| {
        node.data().html_id() == Some("multiple")
    })
    .expect("select should be exposed");
    assert_eq!(select.role(), Role::ListBox);
    assert_eq!(select.data().is_multiselectable(), false);
    assert_eq!(select.data().has_popup(), None);
    assert_eq!(select.orientation(), Some(Orientation::Vertical));
    assert_eq!(select.value(), None);
    assert_eq!(select.data().is_expanded(), None);
}

#[test]
fn test_accessibility_select_listbox_option_row_mutations() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' size='2' aria-label='Choices'>",
        "<option selected>One</option><option>Two</option>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let option_states = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let select = find_first_matching_node(root, |node| {
            node.data().html_id() == Some("select")
        })
        .expect("select should be exposed");
        select
            .children()
            .filter(|child| child.role() == Role::ListBoxOption)
            .map(|option| {
                (
                    option.data().label().unwrap_or_default().to_owned(),
                    option.data().is_selected().unwrap_or_default(),
                )
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(
        option_states(&tree),
        vec![("One".to_owned(), true), ("Two".to_owned(), false)]
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').selectedIndex = 1;",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        option_states(&tree),
        vec![("One".to_owned(), false), ("Two".to_owned(), true)]
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#select option').remove();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(option_states(&tree), vec![("Two".to_owned(), true)]);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const option = document.createElement('option'); option.textContent = 'Three'; document.getElementById('select').appendChild(option);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        option_states(&tree),
        vec![("Two".to_owned(), true), ("Three".to_owned(), false)]
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').removeAttribute('size');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(option_states(&tree).len(), 0);
}

#[test]
fn test_accessibility_select_listbox_option_click_action() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' size='3' aria-label='Choices'>",
        "<option selected>One</option><option disabled>Two</option><option>Three</option>",
        "</select>"
    );
    let (servo_test, _delegate, webview, mut tree) = build_webview_and_tree(url);
    fn option<'tree>(
        tree: &'tree accesskit_consumer::Tree,
        label: &str,
    ) -> accesskit_consumer::NodeRef<'tree> {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| {
            node.role() == Role::ListBoxOption && node.label().as_deref() == Some(label)
        })
        .unwrap_or_else(|| panic!("option {label} should be exposed"))
    }
    assert!(option(&tree, "One").data().supports_action(Action::Click));
    assert!(!option(&tree, "Two").data().supports_action(Action::Click));
    assert!(option(&tree, "Three").data().supports_action(Action::Click));

    let (target_node, target_tree) = option(&tree, "Three").locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    });
    let deadline = std::time::Instant::now() + std::time::Duration::from_millis(500);
    while evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').selectedIndex"
    ) != Ok(JSValue::Number(2.0)) &&
        std::time::Instant::now() < deadline
    {
        servo_test.servo.spin_event_loop();
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert_eq!(
        Ok(JSValue::Number(2.0)),
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('select').selectedIndex"
        )
    );
    update_tree_after_min_updates(&servo_test, &_delegate, &mut tree, 1);
    assert_eq!(option(&tree, "Three").data().is_selected(), Some(true));
}

#[test]
fn test_accessibility_select_listbox_separator_row() {
    let url = "data:text/html,<!DOCTYPE html><select size='4' aria-label='Choices'><option>One</option><hr><option>Two</option></select>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("listbox select should be exposed");
    let roles: Vec<_> = listbox.children().map(|child| child.role()).collect();
    assert_eq!(
        roles,
        vec![Role::ListBoxOption, Role::Splitter, Role::ListBoxOption]
    );
}

#[test]
fn test_accessibility_select_listbox_optgroup_hierarchy() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select size='4' aria-label='Choices'>",
        "<optgroup label='Group'><option selected>One</option><option>Two</option></optgroup>",
        "</select>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("listbox select should be exposed");
    let groups: Vec<_> = listbox.filtered_children(common_filter).collect();
    assert_eq!(groups.len(), 1);
    assert_eq!(groups[0].role(), Role::Group);
    assert_eq!(groups[0].data().label().as_deref(), Some("Group"));

    let options: Vec<_> = groups[0].filtered_children(common_filter).collect();
    assert_eq!(options.len(), 2);
    assert!(options.iter().all(|option| option.role() == Role::ListBoxOption));
    assert_eq!(options[0].data().label().as_deref(), Some("One"));
    assert_eq!(options[1].data().label().as_deref(), Some("Two"));
}

#[test]
fn test_accessibility_select_listbox_optgroup_mutations() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' size='4' aria-label='Choices'>",
        "<optgroup id='group' label='Group'><option selected>One</option><option>Two</option></optgroup>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let group_state = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
            .expect("listbox select should be exposed");
        let groups: Vec<_> = listbox.filtered_children(common_filter).collect();
        groups.first().map(|group| {
            (
                group.data().label().unwrap_or_default().to_owned(),
                group
                    .filtered_children(common_filter)
                    .map(|option| option.data().label().unwrap_or_default().to_owned())
                    .collect::<Vec<_>>(),
                groups.len(),
            )
        })
    };
    assert_eq!(
        group_state(&tree),
        Some(("Group".to_owned(), vec!["One".to_owned(), "Two".to_owned()], 1))
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('group').setAttribute('label', 'Changed');",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        group_state(&tree),
        Some(("Changed".to_owned(), vec!["One".to_owned(), "Two".to_owned()], 1))
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const option = document.createElement('option'); option.textContent = 'Three'; document.getElementById('group').appendChild(option);",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(
        group_state(&tree),
        Some((
            "Changed".to_owned(),
            vec!["One".to_owned(), "Two".to_owned(), "Three".to_owned()],
            1
        ))
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('group').remove();",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(group_state(&tree), None);
}

#[test]
fn test_accessibility_select_listbox_active_descendant() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' multiple size='3' aria-label='Choices'>",
        "<optgroup label='Group'>",
        "<option selected>One</option><option>Two</option><option selected>Three</option>",
        "</optgroup>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let active_state = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)
            .expect("listbox select should be exposed");
        let option = |label| {
            find_first_matching_node(root, |node| {
                node.role() == Role::ListBoxOption && node.data().label().as_deref() == Some(label)
            })
            .map(|node| node.id())
        };
        (
            listbox.active_descendant().map(|node| node.id()),
            option("One"),
            option("Two"),
            option("Three"),
        )
    };

    let (active, _, _, three) = active_state(&tree);
    assert_eq!(active, three);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.role() == Role::ListBox)
            .is_some_and(|listbox| listbox.active_descendant().is_some())
    });
    let (active, _, two, three) = active_state(&tree);
    assert_eq!(active, three);
    assert_eq!(
        Ok(JSValue::Null),
        evaluate_javascript(
            &servo_test,
            webview.clone(),
            "document.getElementById('select').getAttribute('aria-activedescendant')",
        )
    );
    press_named_key_with_modifiers(&webview, NamedKey::ArrowUp, Modifiers::CONTROL);
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.role() == Role::ListBox)
            .and_then(|listbox| listbox.active_descendant())
            .map(|node| node.id()) == two
    });
    let (active, _, _, _) = active_state(&tree);
    assert_eq!(active, two);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').blur()",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox);
        let focused_id = tree.state().focus().map(|node| node.id());
        listbox.is_some_and(|listbox| focused_id != Some(listbox.id()))
    });
    assert_eq!(active_state(&tree).0, two);
}

#[test]
fn test_accessibility_select_listbox_scroll_bounds() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html><style>body{margin:0}</style>",
        "<select id='select' multiple size='3' aria-label='Choices' ",
        "style='position:absolute;left:0;top:0;width:200px;border:0;padding:0;font-size:20px'>",
        "<option>One</option><option>Two</option><option>Three</option>",
        "<optgroup label='Group'><option>Four</option>",
        "<option>Five</option><option>Six</option><option>Seven</option><option>Eight</option></optgroup>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let geometry = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let listbox = find_first_matching_node(root, |node| node.role() == Role::ListBox)?;
        let option = |label| {
            find_first_matching_node(root, |node| {
                node.role() == Role::ListBoxOption && node.data().label().as_deref() == Some(label)
            })
        };
        Some((
            listbox.bounding_box()?,
            option("One")?.bounding_box()?,
            option("Eight")?.bounding_box()?,
        ))
    };

    let Some((listbox, _, eight)) = geometry(&tree) else {
        panic!("listbox and options should have initial bounds");
    };
    assert!(
        eight.y0 > listbox.y1,
        "last option should start outside the visible listbox: listbox {listbox:?}, eight {eight:?}"
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').focus()",
    );
    press_named_key_with_modifiers(&webview, NamedKey::End, Modifiers::empty());
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        geometry(tree).is_some_and(|(listbox, _, eight)| {
            eight.y0 >= listbox.y0 && eight.y1 <= listbox.y1 + 0.1
        })
    });

    let Some((listbox, one, eight)) = geometry(&tree) else {
        panic!("listbox and options should have bounds after scrolling");
    };
    assert!(
        eight.y0 >= listbox.y0 && eight.y1 <= listbox.y1 + 0.1,
        "last option should move into the visible listbox after End: listbox {listbox:?}, eight {eight:?}"
    );
    assert!(
        one.y1 <= listbox.y0 + 0.1,
        "first option should move above the visible listbox after End: listbox {listbox:?}, one {one:?}"
    );

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let listbox_node = find_first_matching_node(root, |node| node.role() == Role::ListBox)
        .expect("listbox should remain exposed");
    assert!(listbox_node.data().clips_children());
    let scroll_y = listbox_node
        .data()
        .scroll_y()
        .expect("listbox should expose its vertical scroll position");
    let scroll_y_max = listbox_node
        .data()
        .scroll_y_max()
        .expect("listbox should expose its vertical scroll range");
    assert!(scroll_y > 0.0, "End should scroll the listbox vertically");
    assert!(scroll_y <= scroll_y_max);

    let option = |label| {
        find_first_matching_node(root, |node| {
            node.role() == Role::ListBoxOption && node.data().label().as_deref() == Some(label)
        })
        .unwrap_or_else(|| panic!("option {label} should remain in the tree"))
    };
    assert_eq!(
        common_filter(&option("One")),
        FilterResult::ExcludeSubtree,
        "the clipped first option should be hidden from platform consumers"
    );
    assert_eq!(
        common_filter(&option("Eight")),
        FilterResult::Include,
        "the visible last option should remain available to platform consumers"
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const select=document.getElementById('select'); select.removeAttribute('multiple'); select.removeAttribute('size');",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.data().html_id() == Some("select"))
            .is_some_and(|select| select.role() == Role::ComboBox)
    });
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root, |node| node.data().html_id() == Some("select"))
        .expect("select should remain exposed");
    assert_eq!(select.role(), Role::ComboBox);
    assert!(!select.data().clips_children());
    assert_eq!(select.data().scroll_y(), None);
    assert_eq!(select.data().scroll_y_max(), None);
}

#[test]
fn test_accessibility_select_value_and_mutation() {
    let url = "data:text/html,<!DOCTYPE html>               <select id='select' aria-label='Choices'><option>One</option><option selected>Two</option></select>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
            .expect("Tree should include the select");
        assert_eq!(select.value().as_deref(), Some("Two"));
        assert_eq!(select.has_popup(), Some(HasPopup::Listbox));
        assert_eq!(select.children().count(), 0);
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('select').selectedIndex = 0;",
    );
    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 2);
    for update in updates {
        tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    }
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
        .expect("Tree should still include the select");
    assert_eq!(select.value().as_deref(), Some("One"));
    assert_eq!(select.children().count(), 0);

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#select option').setAttribute('label', 'Updated One');",
    );
    let root = apply_single_update(&servo_test, delegate, &mut tree);
    let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
        .expect("Tree should still include the select");
    assert_eq!(select.value().as_deref(), Some("Updated One"));
    assert_eq!(select.children().count(), 0);
}

#[test]
fn test_accessibility_select_option_value_sources() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select aria-label='explicit'>",
        "<optgroup label='Group'>",
        "<option selected label='  Explicit   Label  '>Ignored text</option>",
        "</optgroup>",
        "</select>",
        "<select aria-label='whitespace'>",
        "<option selected>  Text%0A  with     whitespace  </option>",
        "</select>",
        "<select aria-label='multiple' multiple>",
        "<option selected>One</option>",
        "<option selected>Two</option>",
        "</select>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let selects = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ComboBox
    });
    assert_eq!(selects.len(), 3);
    let values = selects
        .iter()
        .map(|select| select.value().unwrap_or_default())
        .collect::<Vec<_>>();
    assert_eq!(
        values,
        vec!["Explicit Label", "Text with whitespace", "2 selected"]
    );
    assert!(selects.iter().all(|select| select.children().count() == 0));
}

#[test]
fn test_accessibility_native_radio_groups() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<form>",
        "<input id='a1' type='radio' name='choice' aria-label='A one'>",
        "<input id='a2' type='radio' name='choice' aria-label='A two'>",
        "<input id='b1' type='radio' name='other' aria-label='B one'>",
        "</form>",
        "<input id='outside' type='radio' name='choice' aria-label='Outside'>",
        "<input id='anonymous' type='radio' aria-label='Anonymous'>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let radio = |label: &str| {
            find_first_matching_node(root.clone(), |node| {
                node.role() == Role::RadioButton && node.label() == Some(label.to_owned())
            })
            .expect("Fixture radio should be exposed")
        };
        let (a1, a2, b1, outside, anonymous) = (
            radio("A one"),
            radio("A two"),
            radio("B one"),
            radio("Outside"),
            radio("Anonymous"),
        );
        assert_eq!(
            a1.data().radio_group(),
            &[a1.locate().0, a2.locate().0]
        );
        assert_eq!(
            a2.data().radio_group(),
            &[a1.locate().0, a2.locate().0]
        );
        assert_eq!(b1.data().radio_group(), &[b1.locate().0]);
        assert_eq!(outside.data().radio_group(), &[outside.locate().0]);
        assert_eq!(anonymous.data().radio_group(), &[anonymous.locate().0]);
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('a2').name = 'other';",
    );
    let root = apply_single_update(&servo_test, delegate, &mut tree);
    let radio = |label: &str| {
        find_first_matching_node(root.clone(), |node| {
            node.role() == Role::RadioButton && node.label() == Some(label.to_owned())
        })
        .expect("Fixture radio should still be exposed")
    };
    let (a1, a2, b1) = (radio("A one"), radio("A two"), radio("B one"));
    assert_eq!(a1.data().radio_group(), &[a1.locate().0]);
    assert_eq!(
        a2.data().radio_group(),
        &[a2.locate().0, b1.locate().0]
    );
    assert_eq!(
        b1.data().radio_group(),
        &[a2.locate().0, b1.locate().0]
    );
}

#[test]
fn test_accessibility_native_radio_groups_shadow_roots() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<div id='host'></div>",
        "<input type='radio' name='choice' aria-label='Light'>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('host').attachShadow({mode:'open'}).innerHTML = \"<input type='radio' name='choice' aria-label='Shadow one'><input type='radio' name='choice' aria-label='Shadow two'>\";",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let radio = |label: &str| {
        find_first_matching_node(root.clone(), |node| {
            node.role() == Role::RadioButton && node.label() == Some(label.to_owned())
        })
        .expect("Shadow fixture radio should be exposed")
    };
    let (light, one, two) = (radio("Light"), radio("Shadow one"), radio("Shadow two"));
    assert_eq!(light.data().radio_group(), &[light.locate().0]);
    assert_eq!(
        one.data().radio_group(),
        &[one.locate().0, two.locate().0]
    );
    assert_eq!(
        two.data().radio_group(),
        &[one.locate().0, two.locate().0]
    );
}

#[test]
fn test_accessibility_select_nested_text_mutation() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<select id='select' aria-label='Choices'>",
        "<option selected>One<span> nested</span></option>",
        "</select>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
            .expect("Tree should include the select");
        assert_eq!(select.value().as_deref(), Some("One nested"));
    }

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#select span').firstChild.data = ' updated';",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.role() == Role::ComboBox && node.value().as_deref() == Some("One updated")
        })
        .is_some()
    });
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
        .expect("Tree should still include the select");
    assert_eq!(select.value().as_deref(), Some("One updated"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.querySelector('#select option').firstChild.data = 'Zero';",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        find_first_matching_node(tree.state().root(), |node| {
            node.role() == Role::ComboBox && node.value().as_deref() == Some("Zero updated")
        })
        .is_some()
    });
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let select = find_first_matching_node(root, |node| node.role() == Role::ComboBox)
        .expect("Tree should still include the select");
    assert_eq!(select.value().as_deref(), Some("Zero updated"));
}

#[test]
fn test_accessibility_aria_radio_groups() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<div role='radiogroup'>",
        "<div role='radio' aria-label='A one'></div>",
        "<div role='radio' aria-label='A two'></div>",
        "</div>",
        "<div role='radiogroup'><div role='radio' aria-label='B one'></div></div>",
        "<div role='radio' aria-label='Ungrouped'></div>",
        "<div role='radiogroup' aria-owns='owned1 owned2'></div>",
        "<div id='owned1' role='radio' aria-label='Owned one'></div>",
        "<div id='owned2' role='radio' aria-label='Owned two'></div>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let radio = |label: &str| {
        find_first_matching_node(root.clone(), |node| {
            node.role() == Role::RadioButton && node.label() == Some(label.to_owned())
        })
        .expect("ARIA radio should be exposed")
    };
    let (a1, a2, b1, ungrouped, owned1, owned2) = (
        radio("A one"),
        radio("A two"),
        radio("B one"),
        radio("Ungrouped"),
        radio("Owned one"),
        radio("Owned two"),
    );
    assert_eq!(
        a1.data().radio_group(),
        &[a1.locate().0, a2.locate().0]
    );
    assert_eq!(
        a2.data().radio_group(),
        &[a1.locate().0, a2.locate().0]
    );
    assert_eq!(b1.data().radio_group(), &[b1.locate().0]);
    assert_eq!(ungrouped.data().radio_group(), &[ungrouped.locate().0]);
    assert_eq!(
        owned1.data().radio_group(),
        &[owned1.locate().0, owned2.locate().0]
    );
    assert_eq!(
        owned2.data().radio_group(),
        &[owned1.locate().0, owned2.locate().0]
    );
    let groups: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::RadioGroup
    });
    assert_eq!(groups.len(), 3);
    assert_eq!(a1.data().member_of(), Some(groups[0].locate().0));
    assert_eq!(a2.data().member_of(), Some(groups[0].locate().0));
    assert_eq!(b1.data().member_of(), Some(groups[1].locate().0));
    assert_eq!(ungrouped.data().member_of(), None);
    assert_eq!(owned1.data().member_of(), Some(groups[2].locate().0));
    assert_eq!(owned2.data().member_of(), Some(groups[2].locate().0));
}

#[test]
fn test_accessibility_expand_collapse_actions() {
    let url = "data:text/html,<!DOCTYPE html><button id='expander' aria-expanded='false' aria-label='Expander' onclick=\"this.setAttribute('aria-expanded','true')\">Options</button><button aria-expanded='false' aria-disabled='true' aria-label='Disabled expander'>Disabled</button>";
    let (servo_test, delegate, _webview, mut tree) = build_webview_and_tree(url);
    let assert_actions = |tree: &accesskit_consumer::Tree, expanded, expand, collapse| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        let control = find_first_matching_node(root.clone(), |node| {
            node.label() == Some("Expander".to_owned())
        })
        .expect("Expander should be exposed");
        assert_eq!(control.data().is_expanded(), expanded);
        assert_eq!(control.data().supports_action(Action::Expand), expand);
        assert_eq!(control.data().supports_action(Action::Collapse), collapse);
        let disabled = find_first_matching_node(root, |node| {
            node.label() == Some("Disabled expander".to_owned())
        })
        .expect("Disabled expander should be exposed");
        assert!(!disabled.data().supports_action(Action::Expand));
        assert!(!disabled.data().supports_action(Action::Collapse));
    };
    assert_actions(&tree, Some(false), true, false);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let control = find_first_matching_node(root, |node| {
        node.label() == Some("Expander".to_owned())
    })
    .expect("Expander should be exposed");
    let (target_node, target_tree) = control.locate();
    servo_test.servo.forward_accessibility_action(ActionRequest {
        action: Action::Expand,
        target_tree,
        target_node,
        data: None,
    });
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 2);
    assert_actions(&tree, Some(true), false, true);
}

#[test]
fn test_accessibility_click_link() {
    let url = "data:text/html,<!DOCTYPE html>\
               <a id='link' href='data:text/html,just%20a%20text%20node'>this is a link</a>";
    let (servo_test, delegate, _webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    assert_eq!(children.len(), 1);
    let link = children[0];
    assert_eq!(link.role(), Role::Link);
    assert_eq!(link.label(), Some("this is a link".to_owned()));

    let (target_node, target_tree) = link.locate();
    let action_request = ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    };

    servo_test
        .servo
        .forward_accessibility_action(action_request);

    // Graft node, new pipeline, focus graft node.
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 3);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    let text = children[0];
    assert_eq!(text.role(), Role::Label);
    assert_eq!(text.value(), Some("just a text node".to_owned()));
}

#[test]
fn test_accessibility_focus_moves() {
    let url = "data:text/html,<!DOCTYPE html>\
               <a id='link' href='%23main'>Skip to main content</a>\
               <nav>\
                   <a id='news' href='/news'>News</a>\
                   <a id='contact' href='/contact'>Contact</a>\
               </nav>\
               <main id='main'>\
                   <p>\
                       <a href='https://servo.org'>Servo</a> aims to empower developers\
                   </p>\
               </main>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let focused_node = tree.state().focus().expect("Should be a focused node");
    assert_eq!(
        focused_node.role(),
        Role::RootWebArea,
        "Focus is on the root web area on initial page load"
    );

    press_tab_key(&webview);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 1);
    for update in updates {
        tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    }

    let focused_node = tree.state().focus().expect("Should be a focused node");
    assert_eq!(
        focused_node.label(),
        Some("Skip to main content".to_owned()),
        "Focus is on skip link after pressing tab"
    );

    // Click the skip link
    let (target_node, target_tree) = focused_node.locate();
    let action_request = ActionRequest {
        action: Action::Click,
        target_tree,
        target_node,
        data: None,
    };

    servo_test
        .servo
        .forward_accessibility_action(action_request);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 2);
    for update in updates {
        tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    }

    let focused_node = tree.state().focus().expect("Should be a focused node");
    assert_eq!(
        focused_node.role(),
        Role::RootWebArea,
        "Focus is back on the root web area after clicking skip link"
    );

    press_tab_key(&webview);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 1);
    for update in updates {
        tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    }

    let focused_node = tree.state().focus().expect("Should be a focused node");
    assert_eq!(
        focused_node.label(),
        Some("Servo".to_owned()),
        "Focus is on Servo link after pressing tab"
    );

    // Move focus using JavaScript
    let _ = evaluate_javascript(&servo_test, webview.clone(), "contact.focus();");

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 1);
    for update in updates {
        tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    }

    let focused_node = tree.state().focus().expect("Should be a focused node");
    assert_eq!(
        focused_node.label(),
        Some("Contact".to_owned()),
        "Focus is on Contact link after focusing it programatically"
    );
}

#[test]
fn test_accessibility_only_irrelevant_whitespace_hidden_static() {
    let url = "data:text/html,<!DOCTYPE html>
               <div><a id='link' href='%23main'>Skip to main content</a></div>
               <nav>
                   <a id='news' href='/news'><span>News</span> <span> and updates</span></a>
                   <a id='services' href='/services'>Services </a>
                   <a id='contact' href='/contact'>Contact</a>
                   <a id='about' href='/about'>About</a>
                   <span></span>
               </nav>
               <footer>
                   <a id='disclaimer' href='/disclaimer'>Disclaimer</a>
               </footer>
               ";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let root_children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    // <a>, space, <nav>, space, <footer>
    assert_eq!(root_children.len(), 5);
    let whitespace = root_children[1];
    assert_eq!(whitespace.role(), Role::TextRun);
    assert_eq!(
        whitespace.is_hidden(),
        true,
        "Whitespace before <nav> is irrelevant because <nav> is a container"
    );
    let whitespace = root_children[3];
    assert_eq!(whitespace.role(), Role::TextRun);
    assert_eq!(
        whitespace.is_hidden(),
        true,
        "Whitespace after <nav> is irrelevant because <nav> is a container"
    );

    let nav = root_children[2];
    let all_whitespace = find_all_matching_nodes_in_tree_order(nav, |node| {
        node.role() == Role::TextRun && node.value().is_none_or(|value| value.trim().is_empty())
    });
    assert_eq!(all_whitespace.len(), 7);

    assert_eq!(
        all_whitespace[0].is_hidden(),
        true,
        "First whitespace is hidden because it precedes any actual text in the container and has \
         no rendered bounds."
    );

    // This illustrates the difference that using the rendered text for all nodes makes.
    assert_eq!(
        all_whitespace[1].is_hidden(),
        false,
        "Second whitespace is *relevant*, because \" and updates\" gets normalised to \
         \"and updates\"."
    );

    assert_eq!(
        all_whitespace[2].is_hidden(),
        false,
        "Third whitespace is *relevant* because it comes between \" and updates\" and \"Services \"."
    );
    assert_eq!(
        all_whitespace[3].is_hidden(),
        true,
        "Fourth whitespace is irrelevant because it comes after \"Services \"."
    );
    assert_eq!(
        all_whitespace[4].is_hidden(),
        false,
        "Fifth whitespace is *relevant* because it comes between \"Contact\" and \"About\"."
    );

    assert_eq!(
        all_whitespace[5].is_hidden(),
        true,
        "Sixth whitespace is hidden because it follows the final link and has no rendered bounds."
    );

    assert_eq!(
        all_whitespace[6].is_hidden(),
        true,
        "Seventh whitespace is irrelevant because it's between a whitespace-only node and the end \
         of the container."
    );
}

#[test]
fn test_accessibility_only_irrelevant_whitespace_hidden_mutation() {
    let url = "data:text/html,<!DOCTYPE html>
               <nav>
                 <a id='news' href='/news'><span>News </span> <span>and updates</span></a>
                 <a id='services' href='/services'>Services</a>
               </nav>
               <main>
                 <p id='beginning'>In the beginning,</p>
               </main>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);

    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let root_children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    // <nav>, space, <main>
    assert_eq!(root_children.len(), 3);
    let root_whitespace = root_children[1];
    assert_eq!(root_whitespace.role(), Role::TextRun);
    assert_eq!(
        root_whitespace.is_hidden(),
        true,
        "Space between <nav> and <main> should be hidden."
    );

    let nav = root_children[0];
    assert_eq!(nav.role(), Role::Navigation);
    let nav_children: Vec<accesskit_consumer::NodeRef> = nav.children().collect();
    // space, <a>, space, <a>, space
    assert_eq!(nav_children.len(), 5);

    let nav_whitespace_1 = nav_children[0];
    assert_eq!(nav_whitespace_1.role(), Role::TextRun);
    assert_eq!(
        nav_whitespace_1.is_hidden(),
        true,
        "First whitespace is hidden because it precedes any actual text in the container and has \
         no rendered bounds."
    );

    let nav_whitespace_2 = nav_children[2];
    assert_eq!(nav_whitespace_2.role(), Role::TextRun);
    assert_eq!(
        nav_whitespace_2.is_hidden(),
        false,
        "Space between the two links should not be hidden."
    );

    let nav_whitespace_3 = nav_children[4];
    assert_eq!(nav_whitespace_3.role(), Role::TextRun);
    assert_eq!(
        nav_whitespace_3.is_hidden(),
        true,
        "Last whitespace is hidden because it follows the final link and has no rendered bounds."
    );

    let news = nav_children[1];
    assert_eq!(news.label(), Some("News and updates".to_owned()));
    let news_children: Vec<accesskit_consumer::NodeRef> = news.children().collect();
    // <span>, space, <span>
    assert_eq!(news_children.len(), 3);
    let news_span = news_children[0];
    let news_text = news_span
        .children()
        .next()
        .expect("<span>News </span> should have one text child");
    // For some reason, "News " isn't normalised to "News"
    assert_eq!(news_text.value(), Some("News ".to_owned()));
    let news_whitespace = news_children[1];
    assert_eq!(news_whitespace.role(), Role::TextRun);
    assert_eq!(
        news_whitespace.is_hidden(),
        true,
        "Whitespace betwen \"News \" and \"and updates\" is hidden, because \"News \" ends with a
         space."
    );

    // Remove space at the end of "News "
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "news.firstElementChild.firstChild.deleteData(4, 1);",
    );

    let update = expect_single_update(&servo_test, delegate.clone());
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let root_children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    let nav = root_children[0];
    let nav_children: Vec<accesskit_consumer::NodeRef> = nav.children().collect();
    let news = nav_children[1];
    assert_eq!(news.label(), Some("News and updates".to_owned()));

    let news_children: Vec<accesskit_consumer::NodeRef> = news.children().collect();
    assert_eq!(news_children.len(), 3);
    let news_span = news_children[0];
    let news_text = news_span
        .children()
        .next()
        .expect("<span>News</span> should have one text child");
    // For some reason, "News " isn't normalised to "News"
    assert_eq!(news_text.value(), Some("News".to_owned()));

    let news_whitespace = news_children[1];
    assert_eq!(news_whitespace.role(), Role::TextRun);
    assert_eq!(
        news_whitespace.is_hidden(),
        false,
        "Whitespace betwen \"News\" and \"and updates\" is not hidden."
    );

    // Add a space at the end of "News"
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "news.firstElementChild.firstChild.appendData(' ');",
    );
    let update = expect_single_update(&servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let root_children: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    let nav = root_children[0];
    let nav_children: Vec<accesskit_consumer::NodeRef> = nav.children().collect();
    let news = nav_children[1];
    assert_eq!(news.label(), Some("News and updates".to_owned()));

    let news_children: Vec<accesskit_consumer::NodeRef> = news.children().collect();
    assert_eq!(news_children.len(), 3);
    let news_span = news_children[0];
    let news_text = news_span
        .children()
        .next()
        .expect("<span>News </span> should have one text child");
    assert_eq!(news_text.value(), Some("News ".to_owned()));

    let news_whitespace = news_children[1];
    assert_eq!(news_whitespace.role(), Role::TextRun);

    assert_eq!(
        news_whitespace.is_hidden(),
        true,
        "Whitespace betwen \"News \" and \"and updates\" is hidden because collapsible spaces \
         across the inline boundary produce a single rendered space."
    );
}

#[test]
fn test_accessibility_heading_levels() {
    // TODO: This would be better as a WPT test, but that's blocked on either the "Accessibility
    // Properties" WebDriver API (being experimentally prototyped in Chrome/Firefox at time of
    // writing), or being able to run AAMTests (#43993).
    let url = "data:text/html,<!DOCTYPE html>\
               <h1>Heading 1</h1>\
               <h2>Heading 2</h2>\
               <h3>Heading 3</h3>\
               <h4>Heading 4</h4>\
               <h5>Heading 5</h5>\
               <h6>Heading 6</h6>";

    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);

    let headings: Vec<accesskit_consumer::NodeRef> = root.children().collect();
    for (heading, level) in headings.iter().zip(1usize..6usize) {
        assert_eq!(heading.role(), Role::Heading);
        assert_eq!(heading.level(), Some(level));
    }
}

// ************************************************************************************************
// If you're adding a new test here, consider adding a matching test in
// tests/wpt/mozilla/tests/accessibility-tree/
// ************************************************************************************************

/// Rendering context size in device pixels (HiDPI scale = 1.0 in tests, so also CSS pixels).
const TEST_VIEWPORT_SIZE: f64 = 500.0;

/// Find the single node with the given role in a [`TreeUpdate`]. The order of the nodes in an
/// update is unspecified, so tests must not depend on it.
#[track_caller]
fn find_node_with_role(update: &TreeUpdate, role: Role) -> &accesskit::Node {
    find_node_matching(update, |_, node| node.role() == role)
}

/// Find the single node matching the given predicate in a [`TreeUpdate`].
#[track_caller]
fn find_node_matching(
    update: &TreeUpdate,
    mut predicate: impl FnMut(&NodeId, &accesskit::Node) -> bool,
) -> &accesskit::Node {
    let mut matches = update.nodes.iter().filter(|(id, node)| predicate(id, node));
    let node = matches
        .next()
        .expect("Exactly one node should match predicate");
    assert!(
        matches.next().is_none(),
        "Exactly one node should match predicate"
    );
    &node.1
}

#[track_caller]
fn assert_rect_eq(actual: Rect, expected: Rect) {
    // Bounds are converted from `Au`, which has a resolution of 1/60th of a CSS pixel.
    const EPSILON: f64 = 0.05;
    assert!(
        (actual.x0 - expected.x0).abs() < EPSILON &&
            (actual.y0 - expected.y0).abs() < EPSILON &&
            (actual.x1 - expected.x1).abs() < EPSILON &&
            (actual.y1 - expected.y1).abs() < EPSILON,
        "expected bounds {expected:?} but got {actual:?}"
    );
}

fn build_test() -> ServoTest {
    let servo_test = ServoTest::new_with_builder(|builder| {
        let mut preferences = Preferences::default();
        preferences.accessibility_enabled = true;
        preferences.dom_servo_helpers_enabled = true;
        preferences.expensive_accessibility_test_assertions_enabled = true;
        preferences.layout_css_writing_mode_enabled = true;
        let mut opts = Opts::default();
        opts.debug
            .toggle_option(DiagnosticsLoggingOption::AccessibilityTree, true);
        builder.preferences(preferences).opts(opts)
    });
    servo_test
}

fn build_webview_tree_and_updates(
    url: &str,
) -> (
    ServoTest,
    Rc<WebViewDelegateImpl>,
    servo::WebView,
    accesskit_consumer::Tree,
    Vec<TreeUpdate>,
) {
    let servo_test = build_test();
    let delegate = Rc::new(WebViewDelegateImpl::default());
    let webview = WebViewBuilder::new(servo_test.servo(), servo_test.rendering_context.clone())
        .delegate(delegate.clone())
        .url(Url::parse(url).unwrap())
        .build();
    webview.set_accessibility_active(true);
    let load_webview = webview.clone();
    servo_test.spin(|| load_webview.load_status() != LoadStatus::Complete);

    let updates = wait_for_min_updates(&servo_test, delegate.clone(), 3);
    let tree = build_tree(updates.clone());

    // Neither load status nor accessibility updates imply a built WebRender
    // scene, and callers inject input as soon as this returns.
    wait_for_webview_scene_to_be_up_to_date(&servo_test, &webview);

    (servo_test, delegate, webview, tree, updates)
}

fn build_webview_and_tree(
    url: &str,
) -> (
    ServoTest,
    Rc<WebViewDelegateImpl>,
    servo::WebView,
    accesskit_consumer::Tree,
) {
    let (servo_test, delegate, webview, tree, _) = build_webview_tree_and_updates(url);
    (servo_test, delegate, webview, tree)
}

fn wait_for_min_updates(
    servo_test: &ServoTest,
    delegate: Rc<WebViewDelegateImpl>,
    min_num_updates: usize,
) -> Vec<TreeUpdate> {
    servo_test.spin(|| delegate.last_accesskit_tree_updates.borrow().len() < min_num_updates);

    delegate
        .last_accesskit_tree_updates
        .borrow_mut()
        .drain(..)
        .collect()
}

fn expect_single_update(servo_test: &ServoTest, delegate: Rc<WebViewDelegateImpl>) -> TreeUpdate {
    let mut updates = wait_for_min_updates(&servo_test, delegate.clone(), 1);
    assert_eq!(updates.len(), 1);
    updates.pop().expect("Guaranteed by assert above")
}

fn apply_single_update<'tree>(
    servo_test: &ServoTest,
    delegate: Rc<WebViewDelegateImpl>,
    tree: &'tree mut accesskit_consumer::Tree,
) -> accesskit_consumer::NodeRef<'tree> {
    let update = expect_single_update(servo_test, delegate);
    tree.update_and_process_changes(update, &mut NoOpChangeHandler);
    assert_tree_structure_and_get_root_web_area(tree)
}

fn build_tree(tree_updates: Vec<TreeUpdate>) -> accesskit_consumer::Tree {
    let first_update = tree_updates[0].clone();
    let tree_id = first_update.tree_id;

    // We need to make a TreeUpdate with a TreeId of ROOT, which can have the subtrees grafted in
    let root_node_id = NodeId(0x0);
    let mut root_node = accesskit::Node::new(Role::GenericContainer);

    // We need to make a graft node so that we have a non-graft node to set as the initial focused
    // node for the tree.
    //
    // This stands in for the node an embedder builds to graft in a WebView's tree (see
    // `ports/servoshell/desktop/gui.rs`). It deliberately has no transform: the WebView is at the
    // origin of the window and the HiDPI scale factor is 1.0 in tests, so composed bounds are
    // equal to the viewport-relative CSS pixel bounds that layout produces. It also sets no
    // bounds, matching the embedder, as AccessKit consumers exclude graft nodes from the
    // presented tree and never read them.
    let graft_node_id = NodeId(0x1);
    let mut graft_node = accesskit::Node::new(Role::GenericContainer);
    graft_node.set_tree_id(tree_id);

    root_node.set_children(vec![graft_node_id]);

    let root_tree = accesskit::TreeInfo {
        root: root_node_id,
        toolkit_name: None,
        toolkit_version: None,
    };

    let root_update = TreeUpdate {
        nodes: vec![(root_node_id, root_node), (graft_node_id, graft_node)],
        tree: Some(root_tree.clone()),
        tree_id: TreeId::ROOT,
        focus: root_node_id,
    };

    let mut tree = accesskit_consumer::Tree::new(root_update, true /* is_host_focused */);

    for tree_update in tree_updates {
        tree.update_and_process_changes(tree_update, &mut NoOpChangeHandler);
    }

    // After building the rest of the tree, focus the graft node.
    let focus_update = TreeUpdate {
        nodes: vec![],
        tree: Some(root_tree),
        tree_id: TreeId::ROOT,
        focus: graft_node_id,
    };
    tree.update_and_process_changes(focus_update, &mut NoOpChangeHandler);

    tree
}

fn assert_tree_structure_and_get_root_web_area<'tree>(
    tree: &'tree accesskit_consumer::Tree,
) -> accesskit_consumer::NodeRef<'tree> {
    let root_node = tree.state().root();
    let scroll_view = find_first_matching_node(root_node, |node| node.role() == Role::ScrollView)
        .expect("Tree should include a scroll view corresponding to the WebView.");
    let scroll_view_children: Vec<accesskit_consumer::NodeRef<'_>> =
        scroll_view.children().collect();
    assert_eq!(scroll_view_children.len(), 1);
    let graft_node = scroll_view_children[0];
    assert!(graft_node.is_graft());

    find_first_matching_node(graft_node, |node| node.role() == Role::RootWebArea)
        .expect("Should have a RootWebArea")
}

fn update_tree_after_min_updates(
    servo_test: &ServoTest,
    delegate: &Rc<WebViewDelegateImpl>,
    tree: &mut accesskit_consumer::Tree,
    min_updates: usize,
) {
    let new_updates = wait_for_min_updates(&servo_test, delegate.clone(), min_updates);
    for tree_update in new_updates {
        tree.update_and_process_changes(tree_update, &mut NoOpChangeHandler);
    }
}

fn update_tree_until(
    servo_test: &ServoTest,
    delegate: &Rc<WebViewDelegateImpl>,
    tree: &mut accesskit_consumer::Tree,
    predicate: impl Fn(&accesskit_consumer::Tree) -> bool,
) {
    let tree_cell = RefCell::new(tree);
    servo_test.spin(|| {
        let new_updates: Vec<TreeUpdate> = delegate
            .last_accesskit_tree_updates
            .borrow_mut()
            .drain(..)
            .collect();
        let mut tree = tree_cell.borrow_mut();
        for tree_update in new_updates {
            tree.update_and_process_changes(tree_update, &mut NoOpChangeHandler);
        }
        !predicate(&tree)
    });
}

fn find_first_matching_node(
    root_node: accesskit_consumer::NodeRef<'_>,
    mut predicate: impl FnMut(&accesskit_consumer::NodeRef) -> bool,
) -> Option<accesskit_consumer::NodeRef<'_>> {
    let mut children = root_node.children().collect::<VecDeque<_>>();
    while let Some(candidate) = children.pop_front() {
        if predicate(&candidate) {
            return Some(candidate);
        }
        for child in candidate.children() {
            children.push_back(child);
        }
    }
    None
}

fn find_all_matching_nodes_in_tree_order(
    root_node: accesskit_consumer::NodeRef<'_>,
    mut predicate: impl FnMut(&accesskit_consumer::NodeRef) -> bool,
) -> Vec<accesskit_consumer::NodeRef<'_>> {
    let mut children = root_node.children().collect::<VecDeque<_>>();
    let mut result = vec![];
    while let Some(candidate) = children.pop_front() {
        if predicate(&candidate) {
            result.push(candidate);
        }
        for child in candidate.children().rev() {
            children.push_front(child);
        }
    }
    result
}

/// Wait for the WebRender scene to reflect the current state of the WebView
/// by triggering a screenshot, waiting for it to be ready, and then throwing
/// away the results.
fn wait_for_webview_scene_to_be_up_to_date(servo_test: &ServoTest, webview: &WebView) {
    let waiting = Rc::new(Cell::new(true));
    let callback_waiting = waiting.clone();
    webview.take_screenshot(None, move |result| {
        assert!(result.is_ok());
        callback_waiting.set(false);
    });
    servo_test.spin(|| waiting.get());
}

fn press_tab_key(webview: &servo::WebView) {
    webview.notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(
        KeyState::Down,
        Key::Named(NamedKey::Tab),
    )));
    webview.notify_input_event(InputEvent::Keyboard(KeyboardEvent::from_state_and_key(
        KeyState::Up,
        Key::Named(NamedKey::Tab),
    )));
}

fn press_named_key_with_modifiers(webview: &servo::WebView, key: NamedKey, modifiers: Modifiers) {
    for state in [KeyState::Down, KeyState::Up] {
        let mut event = KeyboardEvent::from_state_and_key(state, Key::Named(key));
        event.event.modifiers = modifiers;
        webview.notify_input_event(InputEvent::Keyboard(event));
    }
}

#[test]
fn test_accessibility_generated_content() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'before '}div::after{content:' after'}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert!(
        values.iter().any(|value| value.contains("before")) &&
            values.iter().any(|value| value.contains("real")) &&
            values.iter().any(|value| value.contains("after")),
        "generated content should be represented in accessibility text, got {values:?}"
    );
}

#[test]
fn test_accessibility_generated_content_dynamic() {
    let url = "data:text/html,<!DOCTYPE html><style>.on::before{content:'before '}.on::after{content:' after'}</style><div id='target'>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let values_for_tree = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
            .into_iter()
            .filter_map(|node| node.value())
            .collect::<Vec<_>>()
    };
    assert!(!values_for_tree(&tree).iter().any(|value| value.contains("before")));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='on';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let values = values_for_tree(&tree);
    assert!(
        values.iter().any(|value| value.contains("before")) &&
            values.iter().any(|value| value.contains("after")),
        "dynamically enabled generated content should be exposed, got {values:?}"
    );

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let values = values_for_tree(&tree);
    assert!(
        !values.iter().any(|value| value.contains("before")) &&
            !values.iter().any(|value| value.contains("after")),
        "removed generated content should leave the tree, got {values:?}"
    );
}

#[test]
fn test_accessibility_generated_content_dynamic_text_update() {
    let url = "data:text/html,<!DOCTYPE html><style>.one::before{content:'abc'}.two::before{content:'xy'}</style><div id='target' class='one'>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let initial = find_first_matching_node(root, |node| node.value().as_deref() == Some("abc"));
    assert!(initial.is_some(), "initial generated text should be exposed");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='two';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root, |node| node.value().as_deref() == Some("xy")).is_some(),
        "same-presence generated text mutation should update the existing exposed node"
    );
    assert!(
        find_first_matching_node(root, |node| node.value().as_deref() == Some("abc")).is_none(),
        "old generated text should not remain exposed"
    );
}

#[test]
fn test_accessibility_generated_content_multi_item_and_transform() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'a' '2' 'b';text-transform:uppercase}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert!(
        values.iter().any(|value| value == "A2B"),
        "multi-item text and text-transform in generated content should match rendering, got {values:?}"
    );
    let generated = find_first_matching_node(root, |node| node.value().as_deref() == Some("A2B"))
        .expect("Multi-item generated text should be exposed");
    let positions = generated
        .data()
        .character_positions()
        .expect("Multi-item generated text should expose character positions");
    let widths = generated
        .data()
        .character_widths()
        .expect("Multi-item generated text should expose character widths");
    assert_eq!(positions.len(), 3);
    assert_eq!(widths.len(), 3);
    assert_eq!(positions[0], 0.0);
    assert!(positions.windows(2).all(|pair| pair[1] > pair[0]));
}

#[test]
fn test_accessibility_list_marker_text() {
    let url = "data:text/html,<!DOCTYPE html><ul><li>real</li></ul>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let marker = find_first_matching_node(root, |node| node.role() == Role::ListMarker)
        .expect("List marker should be exposed");
    assert_eq!(marker.value().as_deref(), Some("• "));
}

#[test]
fn test_accessibility_inside_list_marker_text() {
    let url = "data:text/html,<!DOCTYPE html><ul><li style='list-style-position:inside'>real</li></ul>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let marker = find_first_matching_node(root, |node| node.role() == Role::ListMarker)
        .expect("Inside list marker should be exposed");
    assert_eq!(marker.value().as_deref(), Some("• "));
}


#[test]
fn test_accessibility_list_marker_dynamic_style() {
    let url = "data:text/html,<!DOCTYPE html><ul><li id='item'>real</li></ul>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let marker_value = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.role() == Role::ListMarker)
            .and_then(|node| node.value())
    };
    assert_eq!(marker_value(&tree).as_deref(), Some("• "));
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('item').style.listStyleType='decimal';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(marker_value(&tree).as_deref(), Some("1. "));
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('item').style.listStyleType='none';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    assert_eq!(marker_value(&tree), None);
}



#[test]
fn test_accessibility_ordered_list_counter_values() {
    let url = "data:text/html,<!DOCTYPE html><ol><li>one</li><li>two<ol><li>nested one</li><li>nested two</li></ol></li><li>three</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["1. ", "2. ", "1. ", "2. ", "3. "]);
}


#[test]
fn test_accessibility_dynamic_counter_increment_invalidation() {
    let url = "data:text/html,<!DOCTYPE html><style>body{counter-reset:n}.item{counter-increment:n}.item::before{content:counter(n)}</style><div id='first' class='item'>one</div><div class='item'>two</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let generated_values = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| {
            node.value().as_deref().is_some_and(|value| matches!(value, "1" | "2" | "3"))
        })
        .into_iter()
        .filter_map(|node| node.value())
        .collect::<Vec<_>>()
    };
    assert_eq!(generated_values(&tree), vec!["1", "2"]);

    let result = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('first').style.counterIncrement='n 2';document.body.innerHTML;",
    );
    assert!(
        matches!(result, Ok(JSValue::String(ref html)) if html.contains("counter-increment")),
        "counter-increment mutation should succeed, got {result:?}"
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("3")).is_some()
    });
    assert_eq!(generated_values(&tree), vec!["2", "3"]);
}

#[test]
fn test_accessibility_ordered_list_dynamic_insertion_counters() {
    let url = "data:text/html,<!DOCTYPE html><ol id='list'><li>one</li><li>two</li></ol>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let marker_values = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| node.role() == Role::ListMarker)
            .into_iter()
            .filter_map(|node| node.value())
            .collect::<Vec<_>>()
    };
    assert_eq!(marker_values(&tree), vec!["1. ", "2. "]);

    let result = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const item=document.createElement('li');item.textContent='zero';const list=document.getElementById('list');list.insertBefore(item,list.firstChild);list.innerHTML;",
    );
    assert!(
        matches!(result, Ok(JSValue::String(ref html)) if html.contains("zero")),
        "list item insertion should succeed, got {result:?}"
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("3. ")).is_some()
    });
    assert_eq!(marker_values(&tree), vec!["1. ", "2. ", "3. "]);
}

#[test]
fn test_accessibility_dynamic_generated_counter_invalidation() {
    let url = "data:text/html,<!DOCTYPE html><style>body{counter-reset:n}.item::before{counter-increment:n;content:counter(n)}</style><div id='target' class='item'>one</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let generated_values = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| {
            node.value().as_deref().is_some_and(|value| matches!(value, "1" | "2"))
        })
        .into_iter()
        .filter_map(|node| node.value())
        .collect::<Vec<_>>()
    };
    assert_eq!(generated_values(&tree), vec!["1"]);

    let result = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const item=document.createElement('div');item.className='item';item.textContent='zero';document.body.insertBefore(item,document.getElementById('target'));document.body.innerHTML;",
    );
    assert!(
        matches!(result, Ok(JSValue::String(ref html)) if html.contains("zero")),
        "counter-incrementing element insertion should succeed, got {result:?}"
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("2")).is_some()
    });
    assert_eq!(generated_values(&tree), vec!["1", "2"]);
}

#[test]
fn test_accessibility_ordered_list_html_start_and_item_value() {
    let url = "data:text/html,<!DOCTYPE html><ol start='5'><li>five</li><li value='9'>nine</li><li>ten</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["5. ", "9. ", "10. "]);
}


#[test]
fn test_accessibility_reversed_ordered_list_html_values() {
    let url = "data:text/html,<!DOCTYPE html><ol reversed><li>three</li><li>two</li><li>one</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["3. ", "2. ", "1. "]);
}


#[test]
fn test_accessibility_reversed_ordered_list_html_start() {
    let url = "data:text/html,<!DOCTYPE html><ol reversed start='5'><li>five</li><li>four</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["5. ", "4. "]);
}


#[test]
fn test_accessibility_nested_reversed_ordered_lists() {
    let url = "data:text/html,<!DOCTYPE html><ol reversed><li>outer two<ol reversed><li>inner two</li><li>inner one</li></ol></li><li>outer one</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["2. ", "2. ", "1. ", "1. "]);
}

#[test]
fn test_accessibility_generated_content_inline_symbols_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>div{counter-reset:n}.num::before{counter-increment:n 4;content:counter(n, symbols(numeric '0' '1'))}.alpha::before{counter-increment:n 4;content:counter(n, symbols(alphabetic 'a' 'b'))}.sym::before{counter-increment:n 4;content:counter(n, symbols(symbolic '*' '+'))}.cyc::before{counter-increment:n 4;content:counter(n, symbols(cyclic '*' '+'))}.fixed::before{counter-increment:n 2;content:counter(n, symbols(fixed 'x' 'y'))}.neg::before{counter-increment:n -3;content:counter(n, symbols(numeric '0' '1'))}</style><div class='num'>n</div><div class='alpha'>a</div><div class='sym'>s</div><div class='cyc'>c</div><div class='fixed'>f</div><div class='neg'>g</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "100" | "ab" | "++" | "+" | "y" | "-11")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["100", "ab", "++", "+", "y", "-11"]);
}

#[test]
fn test_accessibility_generated_content_custom_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style binary{system:numeric;symbols:'0' '1';negative:'(' ')'}@counter-style letters{system:alphabetic;symbols:'x' 'y';fallback:binary;range:1 4}@counter-style additive{system:additive;additive-symbols:10 'X',5 'V',1 'I'}div{counter-reset:n}.pos::before{counter-increment:n 5;content:counter(n,binary)}.neg::before{counter-increment:n -3;content:counter(n,binary)}.inrange::before{counter-increment:n 4;content:counter(n,letters)}.outside::before{counter-increment:n 5;content:counter(n,letters)}.add::before{counter-increment:n 8;content:counter(n,additive)}</style><div class='pos'>a</div><div class='neg'>b</div><div class='inrange'>c</div><div class='outside'>d</div><div class='add'>e</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "101" | "(11)" | "xy" | "VIII")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["101", "(11)", "xy", "101", "VIII"]);
}

#[test]
fn test_accessibility_shadow_counter_style_tree_scope() {
    let url = concat!(
        "data:text/html,<!DOCTYPE html>",
        "<style>@counter-style x{system:alphabetic;symbols:'a' 'b'}",
        ".doc{counter-reset:n 2}.doc::before{content:counter(n,x)}</style>",
        "<div class='doc'>document</div><div id='fallback-host'></div><div id='override-host'></div>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        concat!(
            "document.getElementById('fallback-host').attachShadow({mode:'open'}).innerHTML=",
            "\"<style>.in{counter-reset:n 2}.in::before{content:counter(n,x)}</style><div class='in'>fallback</div>\";",
            "document.getElementById('override-host').attachShadow({mode:'open'}).innerHTML=",
            "\"<style>@counter-style x{system:numeric;symbols:'0' '1'}.in{counter-reset:n 2}.in::before{content:counter(n,x)}</style><div class='in'>override</div>\";"
        ),
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("10")).is_some()
    });
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| matches!(value, "b" | "10"))
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(
        values,
        vec!["b".to_owned(), "b".to_owned(), "10".to_owned()],
        "shadow counter styles should override same-named document styles while unshadowed uses inherit the document scope"
    );
}

#[test]
fn test_accessibility_custom_counter_style_dynamic_update() {
    let url = "data:text/html,<!DOCTYPE html><style id='style'>@counter-style x{system:numeric;symbols:'0' '1'}div{counter-reset:n 1}div::before{content:counter(n,x)}</style><div>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let generated_value = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| {
            node.role() == Role::Label && node.value().as_deref() != Some("real")
        })
        .and_then(|node| node.value())
    };
    assert_eq!(generated_value(&tree).as_deref(), Some("1"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('style').textContent=\"@counter-style x{system:alphabetic;symbols:'a' 'b'}div{counter-reset:n 1}div::before{content:counter(n,x)}\";",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("a")).is_some()
    });
    assert_eq!(generated_value(&tree).as_deref(), Some("a"));
}

#[test]
fn test_accessibility_extends_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style base{system:alphabetic;symbols:'a' 'b';prefix:'<';suffix:'>';pad:3 '0'}@counter-style ext{system:extends base;suffix:')'}@counter-style extdec{system:extends decimal;suffix:')'}div{counter-reset:n 1}div::before{content:counter(n,ext)}.custom{list-style-type:ext}.predefined{list-style-type:extdec}</style><div>real</div><ol class='custom'><li>one</li></ol><ol class='predefined'><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "00a" | "<00a)" | "1)")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["00a", "<00a)", "1)"]);
}

#[test]
fn test_accessibility_extends_counter_style_descriptor_inheritance() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style base{system:alphabetic;symbols:'a' 'b';range:1 2;fallback:decimal}@counter-style ext{system:extends base}@counter-style over{system:extends base;range:1 5}@counter-style num{system:numeric;symbols:'0' '1';negative:'(' ')'}@counter-style neginherit{system:extends num}@counter-style negover{system:extends num;negative:'[' ']'}.a{counter-reset:n 4}.a::before{content:counter(n,ext)}.b{counter-reset:n 4}.b::before{content:counter(n,over)}.c{counter-reset:n -3}.c::before{content:counter(n,neginherit)}.d{counter-reset:n -3}.d::before{content:counter(n,negover)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "4" | "ab" | "(11)" | "[11]")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["4", "ab", "(11)", "[11]"]);
}

#[test]
fn test_accessibility_extends_predefined_decimal_descriptors() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style negdec{system:extends decimal;negative:'(' ')'}@counter-style padover{system:extends decimal-leading-zero;pad:4 'x'}@counter-style padinherit{system:extends decimal-leading-zero}.a{counter-reset:n -3}.a::before{content:counter(n,negdec)}.b{counter-reset:n 3}.b::before{content:counter(n,padover)}.c{counter-reset:n 3}.c::before{content:counter(n,padinherit)}.d{counter-reset:n -3}.d::before{content:counter(n,decimal-leading-zero)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "(3)" | "xxx3" | "03" | "-3")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["(3)", "xxx3", "03", "-3"]);
}

#[test]
fn test_accessibility_marker_content_counter_values() {
    let url = "data:text/html,<!DOCTYPE html><style>li::marker{content:'[' counter(list-item) ']'}</style><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value()
            .as_deref()
            .is_some_and(|value| value == "[1]" || value == "[2]")
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["[1]", "[2]"]);
}

#[test]
fn test_accessibility_marker_counter_properties_do_not_apply() {
    let url = "data:text/html,<!DOCTYPE html><style>ol{counter-reset:item}li::marker{counter-increment:item;content:counter(item)}</style><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.role() == Role::ListMarker && node.value().as_deref() == Some("0")
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["0", "0"]);
}

#[test]
fn test_accessibility_custom_counter_style_list_markers() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style binary{system:numeric;symbols:'0' '1'}ol{list-style-type:binary}</style><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            value == "1. " || value == "10. "
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["1. ", "10. "]);
}

#[test]
fn test_accessibility_custom_counter_style_marker_descriptors() {
    let url = "data:text/html,<!DOCTYPE html><style>@counter-style x{system:numeric;symbols:'0' '1';prefix:'<';suffix:'>';negative:'(' ')';pad:5 '0'}ol{list-style-type:x;counter-reset:list-item 0}li{counter-increment:list-item -1}</style><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            value == "<(001)>" || value == "<(010)>"
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["<(001)>", "<(010)>"]);
}

#[test]
fn test_accessibility_predefined_numeric_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 102}.a::before{content:counter(n,arabic-indic)}.b{counter-reset:n -12}.b::before{content:counter(n,persian)}.c{counter-reset:n 102}.c::before{content:counter(n,cjk-decimal)}.d{counter-reset:n 102}.d::before{content:counter(n,thai)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "١٠٢" | "-۱۲" | "一〇二" | "๑๐๒")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["١٠٢", "-۱۲", "一〇二", "๑๐๒"]);
}

#[test]
fn test_accessibility_predefined_alphabetic_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 25}.a::before{content:counter(n,lower-greek)}.b{counter-reset:n 49}.b::before{content:counter(n,hiragana)}.c{counter-reset:n 27}.c::before{content:counter(n,katakana)}.d{counter-reset:n 12}.d::before{content:counter(n,cjk-earthly-branch)}.e{counter-reset:n 13}.e::before{content:counter(n,cjk-earthly-branch)}.f{counter-reset:n 10}.f::before{content:counter(n,cjk-heavenly-stem)}.g{counter-reset:n -12}.g::before{content:counter(n,cjk-decimal)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div><div class='f'>rf</div><div class='g'>rg</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "αα" | "ああ" | "ヒ" | "亥" | "一三" | "癸" | "-12")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["αα", "ああ", "ヒ", "亥", "一三", "癸", "-12"]);
}

#[test]
fn test_accessibility_predefined_iroha_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 1}.a::before{content:counter(n,hiragana-iroha)}.b{counter-reset:n 47}.b::before{content:counter(n,hiragana-iroha)}.c{counter-reset:n 48}.c::before{content:counter(n,katakana-iroha)}.d{counter-reset:n 2}.d::before{content:counter(n,katakana-iroha)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "い" | "す" | "イイ" | "ロ")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["い", "す", "イイ", "ロ"]);
}


#[test]
fn test_accessibility_predefined_additive_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 16}.a::before{content:counter(n,hebrew)}.b{counter-reset:n 1234}.b::before{content:counter(n,hebrew)}.c{counter-reset:n 1234}.c::before{content:counter(n,upper-armenian)}.d{counter-reset:n 1234}.d::before{content:counter(n,lower-armenian)}.e{counter-reset:n 1234}.e::before{content:counter(n,georgian)}.f{counter-reset:n 20000}.f::before{content:counter(n,georgian)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div><div class='f'>rf</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "טז" | "א׳רלד" | "ՌՄԼԴ" | "ռմլդ" | "ჩსლდ" | "20000")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["טז", "א׳רלד", "ՌՄԼԴ", "ռմլդ", "ჩსლდ", "20000"]);
}


#[test]
fn test_accessibility_ethiopic_numeric_counter_style() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 1}.a::before{content:counter(n,ethiopic-numeric)}.b{counter-reset:n 100}.b::before{content:counter(n,ethiopic-numeric)}.c{counter-reset:n 111}.c::before{content:counter(n,ethiopic-numeric)}.d{counter-reset:n 1000}.d::before{content:counter(n,ethiopic-numeric)}.e{counter-reset:n 78010092}.e::before{content:counter(n,ethiopic-numeric)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "፩" | "፻" | "፻፲፩" | "፲፻" | "፸፰፻፩፼፺፪")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["፩", "፻", "፻፲፩", "፲፻", "፸፰፻፩፼፺፪"]);
}


#[test]
fn test_accessibility_cjk_limited_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 1111}.a::before{content:counter(n,japanese-informal)}.b{counter-reset:n 1111}.b::before{content:counter(n,japanese-formal)}.c{counter-reset:n 1111}.c::before{content:counter(n,korean-hangul-formal)}.d{counter-reset:n -1111}.d::before{content:counter(n,korean-hanja-informal)}.e{counter-reset:n 10}.e::before{content:counter(n,korean-hanja-formal)}.f{counter-reset:n 10000}.f::before{content:counter(n,japanese-informal)}.g{counter-reset:n 0}.g::before{content:counter(n,japanese-formal)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div><div class='f'>rf</div><div class='g'>rg</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(
                value,
                "千百十一" | "壱阡壱百壱拾壱" | "일천일백일십일" |
                    "마이너스 千百十一" | "壹拾" | "一〇〇〇〇" | "零"
            )
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(
        values,
        vec![
            "千百十一",
            "壱阡壱百壱拾壱",
            "일천일백일십일",
            "마이너스 千百十一",
            "壹拾",
            "一〇〇〇〇",
            "零",
        ]
    );
}


#[test]
fn test_accessibility_chinese_counter_styles() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 101}.a::before{content:counter(n,simp-chinese-informal)}.b{counter-reset:n 1010}.b::before{content:counter(n,simp-chinese-informal)}.c{counter-reset:n 100010001}.c::before{content:counter(n,simp-chinese-informal)}.d{counter-reset:n -1111}.d::before{content:counter(n,simp-chinese-formal)}.e{counter-reset:n 101}.e::before{content:counter(n,trad-chinese-formal)}.f{counter-reset:n 10000}.f::before{content:counter(n,cjk-ideographic)}.g{counter-reset:n 10}.g::before{content:counter(n,trad-chinese-informal)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div><div class='f'>rf</div><div class='g'>rg</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(
                value,
                "一百零一" | "一千零一十" | "一亿零一万零一" | "负壹仟壹佰壹拾壹" |
                    "壹佰零壹" | "一萬" | "十"
            )
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(
        values,
        vec![
            "一百零一",
            "一千零一十",
            "一亿零一万零一",
            "负壹仟壹佰壹拾壹",
            "壹佰零壹",
            "一萬",
            "十",
        ]
    );
}


#[test]
fn test_accessibility_canonical_cjk_counter_style_names() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 1111}.a::before{content:counter(n,japanese)}.b{counter-reset:n 1111}.b::before{content:counter(n,korean-hangul)}.c{counter-reset:n 1111}.c::before{content:counter(n,korean-hanja)}.d{counter-reset:n 101}.d::before{content:counter(n,simp-chinese)}.e{counter-reset:n 10000}.e::before{content:counter(n,trad-chinese)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div><div class='e'>re</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(
                value,
                "千百十一" | "일천일백일십일" | "一千零一" | "一百零一" | "一萬"
            )
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(
        values,
        vec!["千百十一", "일천일백일십일", "千百十一", "一百零一", "一萬"]
    );
}


#[test]
fn test_accessibility_nko_ordinal_counter_style() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 1}.a::before{content:counter(n,nko-ordinal)}.b{counter-reset:n 2}.b::before{content:counter(n,nko-ordinal)}.c{counter-reset:n 21}.c::before{content:counter(n,nko-ordinal)}.d{counter-reset:n 120}.d::before{content:counter(n,nko-ordinal)}</style><div class='a'>ra</div><div class='b'>rb</div><div class='c'>rc</div><div class='d'>rd</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "߁\u{307}" | "߂\u{323}" | "߂߁\u{307}" | "߁߂߀\u{323}")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["߁\u{307}", "߂\u{323}", "߂߁\u{307}", "߁߂߀\u{323}"]);
}


#[test]
fn test_accessibility_unknown_counter_style_falls_back_to_decimal() {
    let url = "data:text/html,<!DOCTYPE html><style>.a{counter-reset:n 12}.a::before{content:counter(n,not-a-real-style)}ol{list-style-type:not-a-real-style}</style><div class='a'>ra</div><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| matches!(value, "12" | "1. " | "2. "))
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["12", "1. ", "2. "]);
}

#[test]
fn test_accessibility_disclosure_closed_marker_direction() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>ol{list-style-type:disclosure-closed}.d{counter-reset:n 1;direction:rtl}.d::before{content:counter(n,disclosure-closed)}</style><ol><li>ltr</li></ol><ol dir='rtl'><li>rtl</li></ol><div class='d'>direct</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| matches!(value, "▸ " | "◂ " | "◂"))
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["▸ ", "◂ ", "◂"]);
}

#[test]
fn test_accessibility_nested_generated_quote_depth() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>div{quotes:'\\AB' '\\BB' '\\2039' '\\203A'}q::before{content:open-quote}q::after{content:close-quote}</style><div><q>one<q>two<q>three</q></q></q></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "«" | "»" | "‹" | "›")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["«", "‹", "‹", "›", "›", "»"]);
}

#[test]
fn test_accessibility_marker_generated_quote_depth() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>li{quotes:'\\AB' '\\BB' '\\2039' '\\203A'}li::marker{content:open-quote}li::before{content:open-quote close-quote}</style><ol><li>real</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "«" | "»" | "‹" | "›" | "‹›")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["«", "‹›"]);
}

#[test]
fn test_accessibility_display_contents_generated_quote_depth() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>body{quotes:'\\AB' '\\BB' '\\2039' '\\203A'}.x{display:contents}.x::before,q::before{content:open-quote}.x::after,q::after{content:close-quote}</style><div class='x'><q>inner</q></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "«" | "»" | "‹" | "›")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["«", "‹", "›", "»"]);
}

#[test]
fn test_accessibility_phantom_and_unmatched_generated_quotes() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>blockquote p::before{content:open-quote}blockquote p::after{content:no-close-quote}blockquote p.last::after{content:close-quote}.x::before{content:close-quote 'x'}</style><blockquote><p>one</p><p>two</p><p class='last'>three</p></blockquote><div class='x'>end</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "“" | "”" | "x")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["“", "“", "“", "”", "x"]);
}

#[test]
fn test_accessibility_unclosed_generated_quote_depth_across_siblings() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>body{quotes:'\\AB' '\\BB' '\\2039' '\\203A'}.opener::before,q::before{content:open-quote}q::after{content:close-quote}</style><div class='opener'>x</div><div><q>inner</q></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            matches!(value, "«" | "»" | "‹" | "›")
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["«", "‹", "›"]);
}

#[test]
fn test_accessibility_dynamic_generated_quote_depth_invalidation() {
    let url = "data:text/html,<!DOCTYPE html><meta charset='utf-8'><style>body{quotes:'\\AB' '\\BB' '\\2039' '\\203A'}.opener::before,q::before{content:open-quote}q::after{content:close-quote}</style><div id='target'><q>inner</q></div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let generated_values = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| {
            node.value().as_deref().is_some_and(|value| {
                matches!(value, "«" | "»" | "‹" | "›")
            })
        })
        .into_iter()
        .filter_map(|node| node.value())
        .collect::<Vec<_>>()
    };
    assert_eq!(generated_values(&tree), vec!["«", "»"]);

    let result = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "const opener=document.createElement('div');opener.className='opener';opener.textContent='x';document.body.insertBefore(opener,document.getElementById('target'));document.body.innerHTML;",
    );
    assert!(
        matches!(result, Ok(JSValue::String(ref html)) if html.contains("class=\"opener\"")),
        "quote-opening element insertion should succeed, got {result:?}"
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("‹")).is_some()
    });
    assert_eq!(generated_values(&tree), vec!["«", "‹", "›"]);
}

#[test]
fn test_accessibility_generated_content_counter_values() {
    let url = "data:text/html,<!DOCTYPE html><style>div{counter-increment:n 2}div::before{content:counter(n)}</style><div>one</div><div>two</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| value == "2" || value == "4")
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["2", "4"]);
}


#[test]
fn test_accessibility_generated_content_pseudo_counter_increment() {
    let url = "data:text/html,<!DOCTYPE html><style>ol{counter-reset:item}li::before{counter-increment:item;content:counter(item) '|'}</style><ol><li>one</li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| value.ends_with('|'))
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["1|", "2|"]);
}

#[test]
fn test_accessibility_generated_content_counter_set_and_reset() {
    let url = "data:text/html,<!DOCTYPE html><style>main{counter-reset:n}div{counter-increment:n 2}%23target{counter-set:n 10}div::before{content:counter(n)}</style><main><div>one</div><div id='target'>two</div><div>three</div></main>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| {
            value == "2" || value == "10" || value == "12"
        })
    })
    .into_iter()
    .filter_map(|node| node.value())
    .collect();
    assert_eq!(values, vec!["2", "10", "12"]);
}

#[test]
fn test_accessibility_generated_content_nested_counters() {
    let url = "data:text/html,<!DOCTYPE html><style>ol{counter-reset:item}li{counter-increment:item}li::before{content:counters(item,'.') ' '}</style><ol><li>one<ol><li>nested</li></ol></li><li>two</li></ol>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| {
        node.value().as_deref().is_some_and(|value| value.ends_with(' '))
    })
    .into_iter()
    .filter_map(|node| node.value())
    .filter(|value| !value.ends_with(". "))
    .collect::<Vec<_>>();
    assert!(
        values.iter().any(|value| value == "1 ") &&
            values.iter().any(|value| value == "1.1 ") &&
            values.iter().any(|value| value == "2 "),
        "nested counters should expose outer and inner values, got {values:?}"
    );
}

#[test]
fn test_accessibility_generated_content_missing_counters_instantiate_zero() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'[' counters(missing,'.') ']'}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let generated = find_first_matching_node(root, |node| node.value().as_deref() == Some("[0]"))
        .expect("counters() should instantiate a missing zero-valued counter");
    assert_eq!(generated.value().as_deref(), Some("[0]"));
}

#[test]
fn test_accessibility_generated_content_counter_use_scopes_nested_reset() {
    let url = "data:text/html,<!DOCTYPE html><style>%23a::before{content:counter(x)}%23inner{counter-reset:x 5}%23inner::before{content:counters(x,'.')}</style><div id='a'><div><div id='inner'>real</div></div></div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let generated = find_first_matching_node(root, |node| node.value().as_deref() == Some("0.5"))
        .expect("counter use instantiation should scope the outer zero-valued counter");
    assert_eq!(generated.value().as_deref(), Some("0.5"));
}

#[test]
fn test_accessibility_generated_content_character_geometry() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'abc'}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let generated = find_first_matching_node(root, |node| node.value().as_deref() == Some("abc"))
        .expect("Generated text should be exposed");
    let positions = generated
        .data()
        .character_positions()
        .expect("Generated text should expose character positions");
    let widths = generated
        .data()
        .character_widths()
        .expect("Generated text should expose character widths");
    assert_eq!(positions.len(), 3);
    assert_eq!(widths.len(), 3);
    assert_eq!(positions[0], 0.0);
    assert!(positions.windows(2).all(|pair| pair[1] > pair[0]));
    assert!(widths.iter().all(|width| *width > 0.0));
    let end = positions.last().unwrap() + widths.last().unwrap();
    let bounds = generated.data().bounds().expect("Generated text should have bounds");
    let bounds_width = (bounds.x1 - bounds.x0) as f32;
    assert!((end - bounds_width).abs() < 1.0, "end {end} should match bounds width {bounds_width}");
}


#[test]
fn test_accessibility_generated_content_display_contents_alt_counter() {
    let url = "data:text/html,<!DOCTYPE html><style>div{counter-reset:n 4}div::before{display:contents;content:counter(n) / 'Chapter ' counter(n)}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let generated = find_first_matching_node(root, |node| {
        node.value().as_deref() == Some("Chapter 4")
    })
    .expect("display: contents generated alternative text should be exposed");
    assert_eq!(generated.value().as_deref(), Some("Chapter 4"));
}

#[test]
fn test_accessibility_generated_content_alt_text() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'*' / 'required'}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert!(
        values.iter().any(|value| value == "required"),
        "generated content alt text should replace visual text for AT, got {values:?}"
    );
    assert!(
        !values.iter().any(|value| value.contains('*')),
        "visual generated text should not also be exposed, got {values:?}"
    );
    let generated = find_first_matching_node(root, |node| node.value().as_deref() == Some("required"))
        .expect("generated alt text should be exposed");
    assert!(
        generated.data().character_positions().is_none(),
        "alternative text does not correspond one-to-one with visual glyph geometry"
    );
}

#[test]
fn test_accessibility_generated_content_empty_alt_text() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'\\25BA' / ''}</style><div>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert_eq!(
        values,
        vec!["real".to_owned()],
        "empty generated-content alt text should hide decorative visuals from AT"
    );
}


#[test]
fn test_accessibility_generated_image_alt_text() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let url = format!(
        "data:text/html,<!DOCTYPE html><style>div::before{{content:url('data:image/png;base64,{png}') / 'New!'}}</style><div>real</div>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(&url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert!(
        !values.iter().any(|value| value == "New!"),
        "generated image alternative text should be a name rather than text value, got {values:?}"
    );
    let image = find_first_matching_node(root, |node| {
        node.role() == Role::Image && node.label().as_deref() == Some("New!")
    });
    assert!(
        image.is_some(),
        "generated image alt text should be exposed as an image object's accessible name"
    );
}


#[test]
fn test_accessibility_generated_content_dynamic_alt_text() {
    let url = "data:text/html,<!DOCTYPE html><style>.one::before{content:'*' / 'required'}.two::before{content:'+' / 'optional'}</style><div id='target' class='one'>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='two';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let values: Vec<_> = find_all_matching_nodes_in_tree_order(root, |node| node.value().is_some())
        .into_iter()
        .filter_map(|node| node.value())
        .collect();
    assert!(
        values.iter().any(|value| value == "optional") &&
            !values.iter().any(|value| value == "required"),
        "dynamic generated-content alt text should update, got {values:?}"
    );
}






#[test]
fn test_accessibility_generated_content_alt_attr() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:'*' / attr(data-label)}</style><div data-label='required'>real</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root, |node| node.value().as_deref() == Some("required")).is_some(),
        "attr() in generated-content alternative text should resolve against the host element"
    );
}


#[test]
fn test_accessibility_generated_content_alt_counters() {
    let url = "data:text/html,<!DOCTYPE html><style>.chapter{counter-reset:chapter 4}.chapter::before{content:'x' / 'Chapter ' counter(chapter)}.missing::before{content:'x' / 'Item ' counters(missing, '.')}</style><div class='chapter'>real</div><div class='missing'>other</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root.clone(), |node| {
            node.value().as_deref() == Some("Chapter 4")
        })
        .is_some(),
        "counter() in generated-content alternative text should resolve in document order"
    );
    assert!(
        find_first_matching_node(root, |node| node.value().as_deref() == Some("Item 0")).is_some(),
        "missing counters() in generated-content alternative text should instantiate as zero"
    );
}

#[test]
fn test_accessibility_generated_content_dynamic_alt_counter() {
    let url = "data:text/html,<!DOCTYPE html><style>.host::before{content:'x' / 'Chapter ' counter(chapter)}.initial{counter-reset:chapter 4}.changed{counter-reset:chapter 8}</style><div id='target' class='host initial'>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='host changed';",
    );
    update_tree_after_min_updates(&servo_test, &delegate, &mut tree, 1);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(
        find_first_matching_node(root.clone(), |node| {
            node.value().as_deref() == Some("Chapter 8")
        })
        .is_some(),
        "counter changes should update generated-content alternative text"
    );
    assert!(
        find_first_matching_node(root, |node| node.value().as_deref() == Some("Chapter 4")).is_none(),
        "stale generated-content alternative text must not survive counter reconstruction"
    );
}

#[test]
fn test_accessibility_generated_content_attr_fallback() {
    let url = "data:text/html,<!DOCTYPE html><style>.missing::before{content:attr(nope, 'fallback')}.present::before{content:attr(data-label, 'fallback')}</style><div class='missing'>one</div><div class='present' data-label='actual'>two</div>";
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    assert!(find_first_matching_node(root.clone(), |node| node.value().as_deref() == Some("fallback")).is_some());
    assert!(find_first_matching_node(root, |node| node.value().as_deref() == Some("actual")).is_some());
}

#[test]
fn test_accessibility_generated_content_attr() {
    let url = "data:text/html,<!DOCTYPE html><style>div::before{content:attr(data-label)}</style><div id='target' data-label='hello'>real</div>";
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(url);
    let generated_value = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| {
            node.role() == Role::Label && node.value().as_deref() != Some("real")
        })
        .and_then(|node| node.value())
    };
    assert_eq!(generated_value(&tree).as_deref(), Some("hello"));

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').setAttribute('data-label','updated');",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.value().as_deref() == Some("updated")).is_some()
    });
    assert_eq!(generated_value(&tree).as_deref(), Some("updated"));
}

#[test]
fn test_accessibility_generated_mixed_content_sequence() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let url = format!(
        "data:text/html,<!DOCTYPE html><style>.mixed::before{{content:'pre ' url('data:image/png;base64,{png}') ' post'}}.simple::before{{content:'xy'}}</style><div id='target' class='mixed'>real</div>"
    );
    let (servo_test, delegate, webview, mut tree) = build_webview_and_tree(&url);
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| node.role() == Role::Image).is_some()
    });
    let entries = |tree: &accesskit_consumer::Tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_all_matching_nodes_in_tree_order(root, |node| {
            matches!(node.role(), Role::Label | Role::Image | Role::TextRun)
        })
        .into_iter()
        .map(|node| {
            (
                node.role(),
                node.value(),
                node.label(),
            )
        })
        .collect::<Vec<_>>()
    };

    let initial = entries(&tree);
    let image_index = initial
        .iter()
        .position(|(role, _, _)| *role == Role::Image)
        .expect("mixed generated content should expose the generated image object");
    assert_eq!(
        initial[image_index - 1],
        (Role::Label, Some("pre ".to_owned()), None),
        "text before the generated image should be exposed in order, got {initial:?}"
    );
    assert_eq!(initial[image_index].2, None);
    assert_eq!(
        initial[image_index + 1],
        (Role::Label, Some(" post".to_owned()), None),
        "text after the generated image should be exposed in order, got {initial:?}"
    );
    assert!(
        initial.iter().any(|(role, value, _)| *role == Role::Label && value.as_deref() == Some("real")),
        "real text should remain exposed, got {initial:?}"
    );

    let assert_generated_geometry = |value: &str| {
        let root = assert_tree_structure_and_get_root_web_area(&tree);
        let node = find_first_matching_node(root, |node| node.value().as_deref() == Some(value))
            .expect("mixed generated text part should be exposed");
        let positions = node
            .data()
            .character_positions()
            .expect("mixed generated text should expose character positions");
        let widths = node
            .data()
            .character_widths()
            .expect("mixed generated text should expose character widths");
        assert_eq!(positions.len(), value.chars().count());
        assert_eq!(widths.len(), value.chars().count());
        assert_eq!(positions[0], 0.0);
        assert!(positions.windows(2).all(|pair| pair[1] > pair[0]));
        assert!(widths.iter().all(|width| *width > 0.0));
    };
    assert_generated_geometry("pre ");
    assert_generated_geometry(" post");

    let _ = evaluate_javascript(
        &servo_test,
        webview.clone(),
        "document.getElementById('target').className='simple';",
    );
    update_tree_until(&servo_test, &delegate, &mut tree, |tree| {
        let root = assert_tree_structure_and_get_root_web_area(tree);
        find_first_matching_node(root, |node| {
            node.role() == Role::Label && node.value().as_deref() == Some("xy")
        })
        .is_some()
    });
    let updated = entries(&tree);
    assert!(
        updated.iter().any(|(role, value, _)| *role == Role::Label && value.as_deref() == Some("xy")),
        "replacement generated text should be exposed, got {updated:?}"
    );
    assert!(
        !updated.iter().any(|(role, _, _)| *role == Role::Image),
        "removed generated image node should not remain exposed, got {updated:?}"
    );
    assert!(
        !updated.iter().any(|(_, value, _)| value.as_deref() == Some("pre ") || value.as_deref() == Some(" post")),
        "split mixed generated text should not remain exposed, got {updated:?}"
    );
}


#[test]
fn test_accessibility_generated_image_without_alt_text() {
    let png = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
    let url = format!(
        "data:text/html,<!DOCTYPE html><style>div::before{{content:url('data:image/png;base64,{png}')}}</style><div>real</div>"
    );
    let (_servo_test, _delegate, _webview, tree) = build_webview_and_tree(&url);
    let root = assert_tree_structure_and_get_root_web_area(&tree);
    let image = find_first_matching_node(root, |node| node.role() == Role::Image);
    assert!(
        image.is_some(),
        "image-only generated content should expose an image object even without alt text"
    );
    assert_eq!(image.expect("image should exist").label(), None);
}
