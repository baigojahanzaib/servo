/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

use std::sync::LazyLock;

use accesskit::Role;
use bitflags::bitflags;
use rustc_hash::{FxHashMap, FxHashSet};
use style::Atom;

bitflags! {
    #[derive(Clone, Copy, Default, Debug, Eq, PartialEq)]
    pub struct AccessibilityDamage: u16 {
        /// The properties of this node (other than children) have changed.
        const Node = 1 << 0;
        /// Children have been added to or removed from this node.
        const Children = 1 << 1;
        /// This node and its descendants have bounds damage from layout.
        const Layout = 1 << 2;
    }
}
malloc_size_of::malloc_size_of_is_0!(AccessibilityDamage);

/// A safe-list of ARIA role attribute values which we map to AccessKit roles.
///
/// This is currently just the roles that don't have any [supported] or [required] properties
/// and also don't require an [accessible name].
///
/// [supported]: https://w3c.github.io/aria/#supportedState
/// [required]: https://w3c.github.io/aria/#requiredState
/// [accessible name]: https://w3c.github.io/aria/#namefromauthor
pub static SUPPORTED_ARIA_ROLES: LazyLock<FxHashSet<Atom>> = LazyLock::new(|| {
    [
        Atom::from("alert"),
        Atom::from("alertdialog"),
        Atom::from("article"),
        Atom::from("application"),
        Atom::from("banner"),
        Atom::from("blockquote"),
        Atom::from("button"),
        Atom::from("caption"),
        Atom::from("cell"),
        Atom::from("columnheader"),
        Atom::from("checkbox"),
        Atom::from("code"),
        Atom::from("combobox"),
        Atom::from("comment"),
        Atom::from("complementary"),
        Atom::from("contentinfo"),
        Atom::from("definition"),
        Atom::from("deletion"),
        Atom::from("dialog"),
        Atom::from("directory"),
        Atom::from("document"),
        Atom::from("doc-abstract"),
        Atom::from("doc-acknowledgments"),
        Atom::from("doc-afterword"),
        Atom::from("doc-appendix"),
        Atom::from("doc-backlink"),
        Atom::from("doc-biblioentry"),
        Atom::from("doc-bibliography"),
        Atom::from("doc-biblioref"),
        Atom::from("doc-chapter"),
        Atom::from("doc-colophon"),
        Atom::from("doc-conclusion"),
        Atom::from("doc-cover"),
        Atom::from("doc-credit"),
        Atom::from("doc-credits"),
        Atom::from("doc-dedication"),
        Atom::from("doc-endnote"),
        Atom::from("doc-endnotes"),
        Atom::from("doc-epigraph"),
        Atom::from("doc-epilogue"),
        Atom::from("doc-errata"),
        Atom::from("doc-example"),
        Atom::from("doc-footnote"),
        Atom::from("doc-foreword"),
        Atom::from("doc-glossary"),
        Atom::from("doc-glossref"),
        Atom::from("doc-index"),
        Atom::from("doc-introduction"),
        Atom::from("doc-noteref"),
        Atom::from("doc-notice"),
        Atom::from("doc-pagebreak"),
        Atom::from("doc-pagefooter"),
        Atom::from("doc-pageheader"),
        Atom::from("doc-pagelist"),
        Atom::from("doc-part"),
        Atom::from("doc-preface"),
        Atom::from("doc-prologue"),
        Atom::from("doc-pullquote"),
        Atom::from("doc-qna"),
        Atom::from("doc-subtitle"),
        Atom::from("doc-tip"),
        Atom::from("doc-toc"),
        Atom::from("emphasis"),
        Atom::from("feed"),
        Atom::from("figure"),
        Atom::from("form"),
        Atom::from("generic"),
        Atom::from("group"),
        Atom::from("heading"),
        Atom::from("graphics-document"),
        Atom::from("graphics-object"),
        Atom::from("graphics-symbol"),
        Atom::from("grid"),
        Atom::from("gridcell"),
        Atom::from("group"),
        Atom::from("insertion"),
        Atom::from("img"),
        Atom::from("link"),
        Atom::from("list"),
        Atom::from("listbox"),
        Atom::from("listitem"),
        Atom::from("row"),
        Atom::from("rowheader"),
        Atom::from("log"),
        Atom::from("main"),
        Atom::from("mark"),
        Atom::from("marquee"),
        Atom::from("math"),
        Atom::from("menu"),
        Atom::from("menubar"),
        Atom::from("menuitem"),
        Atom::from("menuitemcheckbox"),
        Atom::from("menuitemradio"),
        Atom::from("meter"),
        Atom::from("navigation"),
        Atom::from("none"),
        Atom::from("note"),
        Atom::from("option"),
        Atom::from("paragraph"),
        Atom::from("presentation"),
        Atom::from("progressbar"),
        Atom::from("radio"),
        Atom::from("radiogroup"),
        Atom::from("region"),
        Atom::from("rowgroup"),
        Atom::from("search"),
        Atom::from("searchbox"),
        Atom::from("scrollbar"),
        Atom::from("slider"),
        Atom::from("spinbutton"),
        Atom::from("separator"),
        Atom::from("status"),
        Atom::from("strong"),
        Atom::from("switch"),
        Atom::from("table"),
        Atom::from("tab"),
        Atom::from("tablist"),
        Atom::from("tabpanel"),
        Atom::from("term"),
        Atom::from("textbox"),
        Atom::from("time"),
        Atom::from("terminal"),
        Atom::from("toolbar"),
        Atom::from("timer"),
        Atom::from("treegrid"),
        Atom::from("tree"),
        Atom::from("treeitem"),
    ]
    .into_iter()
    .collect()
});

/// A map from ARIA role name to the corresponding [`Role`] in AccessKit.
pub static ARIA_ROLE_TO_ACCESSKIT_ROLE: LazyLock<FxHashMap<Atom, Role>> = LazyLock::new(|| {
    [
        (Atom::from("alert"), Role::Alert),
        (Atom::from("alertdialog"), Role::AlertDialog),
        (Atom::from("article"), Role::Article),
        (Atom::from("application"), Role::Application),
        (Atom::from("banner"), Role::Banner),
        (Atom::from("blockquote"), Role::Blockquote),
        (Atom::from("button"), Role::Button),
        (Atom::from("caption"), Role::Caption),
        (Atom::from("cell"), Role::Cell),
        (Atom::from("columnheader"), Role::ColumnHeader),
        (Atom::from("checkbox"), Role::CheckBox),
        (Atom::from("code"), Role::Code),
        (Atom::from("combobox"), Role::ComboBox),
        (Atom::from("comment"), Role::Comment),
        (Atom::from("complementary"), Role::Complementary),
        (Atom::from("contentinfo"), Role::ContentInfo),
        (Atom::from("definition"), Role::Definition),
        (Atom::from("deletion"), Role::ContentDeletion),
        (Atom::from("dialog"), Role::Dialog),
        (Atom::from("directory"), Role::Unknown),
        (Atom::from("document"), Role::Document),
        (Atom::from("doc-abstract"), Role::DocAbstract),
        (Atom::from("doc-acknowledgments"), Role::DocAcknowledgements),
        (Atom::from("doc-afterword"), Role::DocAfterword),
        (Atom::from("doc-appendix"), Role::DocAppendix),
        (Atom::from("doc-backlink"), Role::DocBackLink),
        (Atom::from("doc-biblioentry"), Role::DocBiblioEntry),
        (Atom::from("doc-bibliography"), Role::DocBibliography),
        (Atom::from("doc-biblioref"), Role::DocBiblioRef),
        (Atom::from("doc-chapter"), Role::DocChapter),
        (Atom::from("doc-colophon"), Role::DocColophon),
        (Atom::from("doc-conclusion"), Role::DocConclusion),
        (Atom::from("doc-cover"), Role::DocCover),
        (Atom::from("doc-credit"), Role::DocCredit),
        (Atom::from("doc-credits"), Role::DocCredits),
        (Atom::from("doc-dedication"), Role::DocDedication),
        (Atom::from("doc-endnote"), Role::DocEndnote),
        (Atom::from("doc-endnotes"), Role::DocEndnotes),
        (Atom::from("doc-epigraph"), Role::DocEpigraph),
        (Atom::from("doc-epilogue"), Role::DocEpilogue),
        (Atom::from("doc-errata"), Role::DocErrata),
        (Atom::from("doc-example"), Role::DocExample),
        (Atom::from("doc-footnote"), Role::DocFootnote),
        (Atom::from("doc-foreword"), Role::DocForeword),
        (Atom::from("doc-glossary"), Role::DocGlossary),
        (Atom::from("doc-glossref"), Role::DocGlossRef),
        (Atom::from("doc-index"), Role::DocIndex),
        (Atom::from("doc-introduction"), Role::DocIntroduction),
        (Atom::from("doc-noteref"), Role::DocNoteRef),
        (Atom::from("doc-notice"), Role::DocNotice),
        (Atom::from("doc-pagebreak"), Role::DocPageBreak),
        (Atom::from("doc-pagefooter"), Role::DocPageFooter),
        (Atom::from("doc-pageheader"), Role::DocPageHeader),
        (Atom::from("doc-pagelist"), Role::DocPageList),
        (Atom::from("doc-part"), Role::DocPart),
        (Atom::from("doc-preface"), Role::DocPreface),
        (Atom::from("doc-prologue"), Role::DocPrologue),
        (Atom::from("doc-pullquote"), Role::DocPullquote),
        (Atom::from("doc-qna"), Role::DocQna),
        (Atom::from("doc-subtitle"), Role::DocSubtitle),
        (Atom::from("doc-tip"), Role::DocTip),
        (Atom::from("doc-toc"), Role::DocToc),
        (Atom::from("emphasis"), Role::Emphasis),
        (Atom::from("feed"), Role::Feed),
        (Atom::from("figure"), Role::Figure),
        (Atom::from("form"), Role::Form),
        (Atom::from("generic"), Role::Section),
        (Atom::from("group"), Role::Group),
        (Atom::from("heading"), Role::Heading),
        (Atom::from("graphics-document"), Role::GraphicsDocument),
        (Atom::from("graphics-object"), Role::GraphicsObject),
        (Atom::from("graphics-symbol"), Role::GraphicsSymbol),
        (Atom::from("grid"), Role::Grid),
        (Atom::from("gridcell"), Role::GridCell),
        (Atom::from("group"), Role::Group),
        (Atom::from("insertion"), Role::ContentInsertion),
        (Atom::from("img"), Role::Image),
        (Atom::from("link"), Role::Link),
        (Atom::from("list"), Role::List),
        (Atom::from("listbox"), Role::ListBox),
        (Atom::from("listitem"), Role::ListItem),
        (Atom::from("log"), Role::Log),
        (Atom::from("main"), Role::Main),
        (Atom::from("mark"), Role::Mark),
        (Atom::from("marquee"), Role::Marquee),
        (Atom::from("math"), Role::Math),
        (Atom::from("menu"), Role::Menu),
        (Atom::from("menubar"), Role::MenuBar),
        (Atom::from("menuitem"), Role::MenuItem),
        (Atom::from("menuitemcheckbox"), Role::MenuItemCheckBox),
        (Atom::from("menuitemradio"), Role::MenuItemRadio),
        (Atom::from("meter"), Role::Meter),
        (Atom::from("navigation"), Role::Navigation),
        (Atom::from("none"), Role::GenericContainer),
        (Atom::from("note"), Role::Note),
        (Atom::from("option"), Role::ListBoxOption),
        (Atom::from("paragraph"), Role::Paragraph),
        (Atom::from("presentation"), Role::GenericContainer),
        (Atom::from("progressbar"), Role::ProgressIndicator),
        (Atom::from("radio"), Role::RadioButton),
        (Atom::from("radiogroup"), Role::RadioGroup),
        (Atom::from("region"), Role::Region),
        (Atom::from("row"), Role::Row),
        (Atom::from("rowheader"), Role::RowHeader),
        (Atom::from("rowgroup"), Role::RowGroup),
        (Atom::from("search"), Role::Search),
        (Atom::from("searchbox"), Role::SearchInput),
        (Atom::from("scrollbar"), Role::ScrollBar),
        (Atom::from("slider"), Role::Slider),
        (Atom::from("spinbutton"), Role::SpinButton),
        (Atom::from("separator"), Role::Splitter),
        (Atom::from("status"), Role::Status),
        (Atom::from("strong"), Role::Strong),
        (Atom::from("switch"), Role::Switch),
        (Atom::from("table"), Role::Table),
        (Atom::from("tab"), Role::Tab),
        (Atom::from("tablist"), Role::TabList),
        (Atom::from("tabpanel"), Role::TabPanel),
        // (Atom::from("subscript"), Role::Subscript), // no corresponding accesskit role.
        // (Atom::from("superscript"), Role::Superscript), // no corresponding accesskit role.
        (Atom::from("term"), Role::Term),
        (Atom::from("textbox"), Role::TextInput),
        (Atom::from("terminal"), Role::Terminal),
        (Atom::from("time"), Role::Time),
        (Atom::from("toolbar"), Role::Toolbar),
        (Atom::from("timer"), Role::Timer),
        (Atom::from("treegrid"), Role::TreeGrid),
        (Atom::from("tree"), Role::Tree),
        (Atom::from("treeitem"), Role::TreeItem),
    ]
    .into_iter()
    .collect()
});

/// The inverse of the map above, i.e. a map from supported AccessKit role to the corresponding ARIA
/// role.
///
/// This is created by inverting the map above to ensure consistency, then for roles where multiple
/// ARIA roles map to the same AccessKit role an explicit entry is added.
pub static ACCESSKIT_ROLE_TO_ARIA_ROLE: LazyLock<FxHashMap<Role, Atom>> = LazyLock::new(|| {
    let mut accesskit_to_aria: FxHashMap<Role, Atom> = ARIA_ROLE_TO_ACCESSKIT_ROLE
        .iter()
        .map(|(aria_role, accesskit_role)| (*accesskit_role, aria_role.clone()))
        .collect();
    // Note: AccessKit doesn't expose nodes with the `GenericContainer` role by default, so it acts
    // more like ARIA's `none`/`presentation` role.
    accesskit_to_aria.insert(Role::GenericContainer, Atom::from("none"));
    accesskit_to_aria
});
