//! The index: one flat list of everything search can find, built from the
//! loaded [`ConfigTree`] at load and reload (other sources append later —
//! the Start menu, phase 9), never per keystroke.
//!
//! Every text field is **folded** here ([`super::matcher::fold`]), once, so a
//! query only ever compares ready-made lower-case accent-free text.

use crate::model::{ConfigTree, NodeId, NodeKind};

use super::hotkey::KeyCombo;
use super::matcher::{fold, plain};

/// Where an entry comes from. Decides its group in a result list and the
/// "only in search" label.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    /// A tray menu (or something in one).
    Menu,
    /// A group or folder of `<search>` that no tray icon shows.
    SearchOnly,
    /// The Windows Start menu (phase 9).
    StartMenu,
    /// Windows's history, for what no tray menu or search-only group holds.
    History,
    /// Found in a browsed folder: only `/` searches these.
    BrowsedFile,
    /// In a browsed folder a column of the tray menus went into: only that
    /// column shows these.
    Column,
}

/// What an entry stands for.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Target {
    /// A node of the tree.
    Node(NodeId),
    /// An item of this opening's history
    /// ([`super::history::Listing::items`]), by position.
    History(u32),
    /// A file of this opening's `/` ([`super::files::Files::get`]).
    File(u32),
}

/// What an entry is. Decides its group and whether it is ranked lower.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    App,
    Group,
    /// A browsed folder, whose files are only searched through `/`; or a
    /// sub-folder found there.
    Folder,
    /// A file Windows remembers having opened, or one found in a browsed folder.
    File,
    /// A y-pop command: About, Quit, Settings… (and, phase 8, the `>` ones).
    /// Ranked below everything else.
    Command,
}

/// One searchable thing.
#[derive(Clone, Debug)]
pub struct Entry {
    pub source: Source,
    pub kind: Kind,
    pub target: Target,
    /// The groups it sits in, outermost first. Empty for a tray icon's own
    /// group or app.
    pub ancestors: Vec<NodeId>,
    /// What the entry is made of, for deciding which actions apply to it.
    pub facts: Facts,
    /// In a tray menu that `<menus include>` leaves out: not in the tray menus
    /// section, nor in a plain search. `#` and `/` still see it.
    pub left_out: bool,
    name: Box<str>,
    keywords: Box<str>,
    exe: Box<str>,
    path: Box<str>,
    tooltip: Box<str>,
    hotkeys: Vec<KeyCombo>,
}

/// What an entry is made of, beyond its kind: enough to say which actions
/// make sense for it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Facts {
    /// A program that already launches elevated (`elevate="true"`), so
    /// "run as administrator" has nothing to add.
    pub elevated: bool,
    /// There is a file or folder behind it: Explorer can show it, and it has a
    /// path to copy.
    pub file: bool,
    /// A Store app, launched by its identity rather than a file.
    pub store: bool,
    /// Whether opening it goes into Windows's history. `None` when the history
    /// is off, and for what is not launched.
    pub recorded: Option<bool>,
    /// A folder that can be listed: a column can go inside it.
    pub browsable: bool,
}

/// Which field of an entry a query matched, for the second line of a result
/// ("matched keyword *mail*").
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Name,
    Keywords,
    Exe,
    /// The groups it sits in (`Work › Servers`).
    Path,
    Tooltip,
    Hotkey,
}

impl Field {
    /// How much a match in this field counts, in thousandths of the name's.
    /// (The hotkey has no weight: a combination typed in full is certain.)
    pub fn weight(self) -> u32 {
        match self {
            Self::Name | Self::Hotkey => 1000,
            Self::Keywords => 800,
            Self::Exe => 600,
            Self::Path => 450,
            Self::Tooltip => 400,
        }
    }
}

impl Entry {
    pub fn new(source: Source, id: NodeId, kind: Kind, name: &str) -> Self {
        Self {
            source,
            kind,
            target: Target::Node(id),
            ancestors: Vec::new(),
            facts: Facts::default(),
            left_out: false,
            name: fold(&plain(name)).into(),
            keywords: "".into(),
            exe: "".into(),
            path: "".into(),
            tooltip: "".into(),
            hotkeys: Vec::new(),
        }
    }

    /// The entry of item `number` of the history.
    pub fn from_history(number: u32, kind: Kind, name: &str) -> Self {
        let mut entry = Self::new(Source::History, NodeId::from_u32(0), kind, name);
        entry.target = Target::History(number);
        entry
    }

    /// The entry of file `number` of `/`. Its name is a file name, not a menu
    /// label: an `&` in it is a letter like the others.
    pub fn from_file(number: u32, kind: Kind, name: &str) -> Self {
        let mut entry = Self::new(Source::BrowsedFile, NodeId::from_u32(0), kind, "");
        entry.target = Target::File(number);
        entry.name = fold(name).into();
        entry
    }

    /// The tree node it stands for, if it stands for one.
    pub fn node(&self) -> Option<NodeId> {
        match self.target {
            Target::Node(id) => Some(id),
            Target::History(_) | Target::File(_) => None,
        }
    }

    /// The words `keywords=` adds to what is searched.
    pub fn with_keywords(mut self, keywords: &str) -> Self {
        self.keywords = fold(keywords).into();
        self
    }

    /// The program's file name (`cmd.exe`, not its folder).
    pub fn with_exe(mut self, exe: &str) -> Self {
        let file = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
        self.exe = fold(file).into();
        self
    }

    /// The names of the groups it sits in, outermost first.
    pub fn with_path(mut self, groups: &[&str]) -> Self {
        self.path = fold(&plain(&groups.join(" › "))).into();
        self
    }

    /// The tooltip text, which a query also matches.
    pub fn with_tooltip(mut self, tooltip: &str) -> Self {
        self.tooltip = fold(tooltip).into();
        self
    }

    /// Adds a hotkey of the item, for queries like `ctrl+shift+esc`.
    pub fn with_hotkey(mut self, hotkey: KeyCombo) -> Self {
        self.hotkeys.push(hotkey);
        self
    }

    /// The text fields a query word is tried against, with the field each
    /// is. Empty ones are left out.
    pub fn fields(&self) -> impl Iterator<Item = (Field, &str)> {
        [
            (Field::Name, &*self.name),
            (Field::Keywords, &*self.keywords),
            (Field::Exe, &*self.exe),
            (Field::Path, &*self.path),
            (Field::Tooltip, &*self.tooltip),
        ]
        .into_iter()
        .filter(|(_, text)| !text.is_empty())
    }

    /// The displayed name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The hotkeys of the item.
    pub fn hotkeys(&self) -> &[KeyCombo] {
        &self.hotkeys
    }
}

/// Everything searchable, in configuration order — which is what breaks a
/// tie between two equally good matches.
#[derive(Default, Debug)]
pub struct Index {
    entries: Vec<Entry>,
}

impl Index {
    /// The tray menus, then `<search>`'s own groups and folders.
    pub fn from_tree(tree: &ConfigTree) -> Self {
        let mut index = Self::default();
        let mut groups = Vec::new();
        for &root in &tree.roots {
            let first = index.entries.len();
            index.add_node(tree, root, Source::Menu, &mut groups);
            let name = &tree.node(root).name;
            if let Some(search) = &tree.search
                && !search.includes_menu(name)
            {
                for entry in &mut index.entries[first..] {
                    entry.left_out = true;
                }
            }
        }
        if let Some(search) = &tree.search {
            for node in search.nodes() {
                index.add_node(tree, node, Source::SearchOnly, &mut groups);
            }
        }
        index
    }

    /// `node`, then what is under it. `groups` is the chain of groups above.
    fn add_node(
        &mut self,
        tree: &ConfigTree,
        node: NodeId,
        source: Source,
        groups: &mut Vec<(NodeId, String)>,
    ) {
        let data = tree.node(node);
        let history = tree.search.as_ref().is_some_and(|search| search.history);
        let kind = match &data.kind {
            NodeKind::Separator | NodeKind::Break => return,
            NodeKind::Group => Kind::Group,
            NodeKind::App(app) if app.browse.is_some() => Kind::Folder,
            NodeKind::App(_) => Kind::App,
            NodeKind::About | NodeKind::Quit | NodeKind::Settings => Kind::Command,
        };

        let names: Vec<&str> = groups.iter().map(|(_, name)| name.as_str()).collect();
        let mut entry = Entry::new(source, node, kind, &data.name).with_path(&names);
        entry.ancestors = groups.iter().map(|&(id, _)| id).collect();
        if let Some(keywords) = &data.keywords {
            entry = entry.with_keywords(keywords);
        }
        if let Some(tooltip) = &data.tooltip {
            entry = entry.with_tooltip(tooltip);
        }
        if let NodeKind::App(app) = &data.kind
            && let Some(exe) = &app.exe
        {
            entry = entry.with_exe(exe);
        }
        if let NodeKind::App(app) = &data.kind {
            entry.facts = Facts {
                elevated: app.elevate,
                file: app.exe.is_some() && app.app_id.is_none(),
                store: app.app_id.is_some(),
                recorded: (kind == Kind::App && history).then_some(app.shell != Some(false)),
                browsable: kind == Kind::Folder,
            };
        }
        for binding in &data.hotkeys {
            // `Display` writes what `KeyCombo::parse` reads back.
            if let Some(combo) = KeyCombo::parse(&binding.hotkey.to_string()) {
                entry = entry.with_hotkey(combo);
            }
        }
        self.entries.push(entry);

        if matches!(data.kind, NodeKind::Group) {
            groups.push((node, data.name.to_string()));
            for child in tree.children(node) {
                self.add_node(tree, child, source, groups);
            }
            groups.pop();
        }
    }

    /// Adds `entry` after the others: order is configuration order.
    pub fn push(&mut self, entry: Entry) {
        self.entries.push(entry);
    }

    /// Every entry, in configuration order.
    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// How many entries there are.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there is no entry.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config;
    use crate::variables::Variable;

    fn tree(xml: &str) -> ConfigTree {
        let mut builtins: Vec<Variable> = Vec::new();
        let tree = config::load_str(xml, &mut builtins).expect("valid");
        assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
        tree
    }

    #[test]
    fn menus_come_first_in_document_order_then_search_only_nodes() {
        let tree = tree(
            r#"<y-pop>
                <search><group name="Admin"><app name="Regedit" exe="regedit.exe"/></group></search>
                <group name="Work"><app name="Mail" exe="mail.exe"/><separator/><quit/></group>
            </y-pop>"#,
        );
        let index = Index::from_tree(&tree);
        let names: Vec<(&str, Source, Kind)> = index
            .entries()
            .iter()
            .map(|entry| (entry.name(), entry.source, entry.kind))
            .collect();
        assert_eq!(
            names,
            [
                ("work", Source::Menu, Kind::Group),
                ("mail", Source::Menu, Kind::App),
                ("quit", Source::Menu, Kind::Command),
                ("admin", Source::SearchOnly, Kind::Group),
                ("regedit", Source::SearchOnly, Kind::App),
            ],
            "no separator or break entries"
        );
    }

    #[test]
    fn fields_are_folded_and_the_exe_is_a_file_name() {
        let tree = tree(
            r#"<y-pop><group name="Bureau"><group name="Réseau">
                <app name="Café" exe="C:\Windows\System32\CMD.EXE" keywords="Boisson CHAUDE" tooltip="Un Café">
                    <hotkey key="Win+Shift+N"/>
                </app>
            </group></group></y-pop>"#,
        );
        let index = Index::from_tree(&tree);
        let cafe = index.entries().iter().find(|e| e.name() == "cafe").unwrap();

        let fields: Vec<(Field, &str)> = cafe.fields().collect();
        assert_eq!(
            fields,
            [
                (Field::Name, "cafe"),
                (Field::Keywords, "boisson chaude"),
                (Field::Exe, "cmd.exe"),
                (Field::Path, "bureau › reseau"),
                (Field::Tooltip, "un cafe"),
            ]
        );
        assert_eq!(cafe.hotkeys(), [KeyCombo::parse("shift+win+n").unwrap()]);
        assert_eq!(cafe.ancestors.len(), 2);
    }

    #[test]
    fn a_browsed_folder_is_a_folder_and_its_files_are_not_listed() {
        let tree = tree(r#"<y-pop><app name="Scripts" exe="C:\Scripts" browse="true"/></y-pop>"#);
        let index = Index::from_tree(&tree);
        assert_eq!(index.len(), 1);
        assert_eq!(index.entries()[0].kind, Kind::Folder);
    }

    #[test]
    fn an_empty_tree_is_an_empty_index() {
        assert!(Index::from_tree(&ConfigTree::empty(Vec::new())).is_empty());
    }
}
