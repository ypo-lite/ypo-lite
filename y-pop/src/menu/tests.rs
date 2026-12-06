use std::sync::Mutex;

use windows::Win32::UI::WindowsAndMessaging::{
    GetMenuItemCount, GetMenuItemID, GetMenuItemInfoW, GetMenuStringW, GetSubMenu, MENUITEMINFOW,
    MF_BYPOSITION, MFT_MENUBREAK, MIIM_BITMAP, MIIM_FTYPE,
};

use y_pop::config;
use y_pop::model::ConfigTree;
use y_pop::variables::Variable;

use super::*;

/// Same reasoning as `y_core::icon`'s own test module: the shell/COM
/// machinery behind icon extraction is not safe to call concurrently
/// from multiple uninitialized threads, which is exactly how `cargo
/// test`'s default runner gives each test its own. `build` and
/// `on_init_menu_popup` both resolve icons unconditionally now, not
/// just in the tests this module named for it, so every test that calls
/// either takes this — confirmed necessary, not just cautious: an
/// earlier, narrower version of this lock (icon-specific tests only)
/// still saw one of *this* module's non-icon tests interfere.
static SHELL_CALLS: Mutex<()> = Mutex::new(());

fn serialized() -> std::sync::MutexGuard<'static, ()> {
    SHELL_CALLS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A throwaway directory under the system temp folder, removed on drop.
struct TempDir(std::path::PathBuf);

impl TempDir {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("y-pop-menu-test-{name}"));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir(&path).expect("create temp dir");
        Self(path)
    }

    fn path(&self) -> String {
        self.0
            .to_str()
            .expect("temp dir path is valid UTF-8")
            .to_owned()
    }

    fn touch(&self, name: &str) {
        std::fs::write(self.0.join(name), b"").expect("create file");
    }

    fn mkdir(&self, name: &str) {
        std::fs::create_dir(self.0.join(name)).expect("create subdir");
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A tree with one root `<group>` containing one `browse="true"` `<app>`
/// pointing at `dir` — the shape `build` needs to reach the lazy path.
fn tree_with_browse(dir: &str, extra_attrs: &str) -> (ConfigTree, NodeId) {
    let xml = format!(
        r#"<y-pop><group name="Root"><app name="Files" exe="{dir}" browse="true" {extra_attrs}/></group></y-pop>"#
    );
    let tree = config::load_str(&xml, &mut Vec::<Variable>::new()).expect("valid XML");
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let root = tree.roots[0];
    (tree, root)
}

/// A tree with one root `<group>` containing one plain `<app>` — the
/// shape the icon tests need, distinct from `tree_with_browse`'s.
fn tree_with_app(exe: &str) -> (ConfigTree, NodeId) {
    let xml = format!(r#"<y-pop><group name="Root"><app name="App" exe="{exe}"/></group></y-pop>"#);
    let tree = config::load_str(&xml, &mut Vec::<Variable>::new()).expect("valid XML");
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    let root = tree.roots[0];
    (tree, root)
}

fn item_count(menu: HMENU) -> i32 {
    unsafe { GetMenuItemCount(Some(menu)) }
}

fn item_text(menu: HMENU, index: u32) -> String {
    let mut buffer = [0u16; 256];
    let len = unsafe { GetMenuStringW(menu, index, Some(&mut buffer), MF_BYPOSITION) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn tree_from(xml: &str) -> ConfigTree {
    let tree = config::load_str(xml, &mut Vec::<Variable>::new()).expect("valid XML");
    assert!(tree.warnings.is_empty(), "{:?}", tree.warnings);
    tree
}

fn all_items(menu: HMENU) -> Vec<String> {
    (0..item_count(menu) as u32)
        .map(|index| item_text(menu, index))
        .collect()
}

#[test]
fn a_right_click_menu_is_the_menu_then_a_rule_then_search_configuration_about_and_quit() {
    let _guard = serialized();
    let tree = tree_from(
        r#"<y-pop><search/><group name="Work"><app name="A" exe="a.exe"/></group></y-pop>"#,
    );
    let root = tree.roots[0];
    let extras = tree.tray_extras(root);

    let (popup, mut session) = build_with(&tree, Some(root), Some(extras));
    let texts = all_items(popup.handle());
    assert_eq!(texts.len(), 6, "{texts:?}");
    assert_eq!(texts[0], "A");
    assert_eq!(texts[1], "", "the rule");
    assert_eq!(texts[2], "Open Search");
    assert_eq!(texts[3], "Configuration");
    assert_eq!(texts[4], "About");
    assert_eq!(texts[5], "Quit");

    // And each one resolves to what it says.
    for (position, expected) in [(2, Extra::Search), (4, Extra::About), (5, Extra::Quit)] {
        let id = unsafe { GetMenuItemID(popup.handle(), position) };
        assert!(
            matches!(
                resolve_selection(id, &mut session),
                Some(Selection::Extra(found)) if found == expected
            ),
            "item {position}"
        );
    }
}

#[test]
fn what_the_menu_already_holds_is_not_added_again() {
    let _guard = serialized();
    let tree = tree_from(
        r#"<y-pop><group name="Work"><app name="A" exe="a.exe"/><quit/></group></y-pop>"#,
    );
    let root = tree.roots[0];
    let (popup, _session) = build_with(&tree, Some(root), Some(tree.tray_extras(root)));
    // Its own Quit, then the rule, then About — no second Quit and, with
    // no <search>, no Open Search.
    let texts = all_items(popup.handle());
    assert_eq!(
        texts,
        ["A", "Quit", "", "Configuration", "About"],
        "{texts:?}"
    );
}

#[test]
fn the_configuration_submenu_holds_settings_edit_reload_and_startup() {
    let _guard = serialized();
    let tree =
        tree_from(r#"<y-pop><group name="Work"><app name="A" exe="a.exe"/></group></y-pop>"#);
    let root = tree.roots[0];
    let (popup, mut session) = build_with(&tree, Some(root), Some(tree.tray_extras(root)));
    let submenu = unsafe { GetSubMenu(popup.handle(), 2) };
    assert!(!submenu.is_invalid(), "Configuration is item 2");
    let texts = all_items(submenu);
    assert_eq!(texts.len(), 5, "{texts:?}");
    assert!(texts[1].starts_with("Edit "), "{texts:?}");
    assert_eq!(texts[2], "Reload configuration");
    assert_eq!(texts[3], "", "the rule");
    assert!(texts[4].starts_with("Start with Windows"), "{texts:?}");

    for (position, expected) in [
        (0, Extra::Settings),
        (1, Extra::EditConfig),
        (2, Extra::Reload),
        (4, Extra::Startup),
    ] {
        let id = unsafe { GetMenuItemID(submenu, position) };
        assert!(
            matches!(
                resolve_selection(id, &mut session),
                Some(Selection::Extra(found)) if found == expected
            ),
            "item {position}"
        );
    }
}

#[test]
fn a_menu_with_its_own_settings_entry_gets_no_configuration_submenu() {
    let _guard = serialized();
    let tree = tree_from(r#"<y-pop><group name="W"><settings/></group></y-pop>"#);
    let root = tree.roots[0];
    let (popup, _session) = build_with(&tree, Some(root), Some(tree.tray_extras(root)));
    let texts = all_items(popup.handle());
    assert!(
        !texts.iter().any(|text| text == "Configuration"),
        "{texts:?}"
    );
}

#[test]
fn an_icon_with_no_menu_gets_the_extras_without_a_rule() {
    let _guard = serialized();
    let tree = tree_from(r#"<y-pop><search/><app name="A" exe="a.exe"/></y-pop>"#);
    let root = tree.roots[0];
    let (popup, _session) = build_with(&tree, None, Some(tree.tray_extras(root)));
    let texts = all_items(popup.handle());
    assert_eq!(
        texts,
        ["Open Search", "Configuration", "About", "Quit"],
        "{texts:?}"
    );
}

#[test]
fn without_extras_nothing_is_added() {
    let _guard = serialized();
    let tree =
        tree_from(r#"<y-pop><group name="Work"><app name="A" exe="a.exe"/></group></y-pop>"#);
    let (popup, _session) = build_with(&tree, Some(tree.roots[0]), None);
    assert_eq!(all_items(popup.handle()), ["A"]);
}

#[test]
fn the_search_entry_shows_the_search_hotkey() {
    let _guard = serialized();
    let tree = tree_from(
        r#"<y-pop><search hotkey="Alt+Space"/><group name="Work"><app name="A" exe="a.exe"/></group></y-pop>"#,
    );
    let root = tree.roots[0];
    let (popup, _session) = build_with(&tree, Some(root), Some(tree.tray_extras(root)));
    let texts = all_items(popup.handle());
    assert!(
        texts[2].starts_with("Open Search") && texts[2].contains("Alt+Space"),
        "{texts:?}"
    );
}

fn item_has_icon(menu: HMENU, id: u32) -> bool {
    has_icon(menu, id, false)
}

fn item_has_icon_by_position(menu: HMENU, position: u32) -> bool {
    has_icon(menu, position, true)
}

fn has_icon(menu: HMENU, item: u32, by_position: bool) -> bool {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_BITMAP;
    let ok = unsafe { GetMenuItemInfoW(menu, item, by_position, &mut info) };
    ok.is_ok() && !info.hbmpItem.is_invalid()
}

/// Whether the item at `position` starts a new menu column —
/// `MFT_MENUBREAK`, what [`NodeKind::Break`] turns into.
fn item_starts_new_column(menu: HMENU, position: u32) -> bool {
    let mut info: MENUITEMINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MENUITEMINFOW>() as u32;
    info.fMask = MIIM_FTYPE;
    let ok = unsafe { GetMenuItemInfoW(menu, position, true, &mut info) };
    ok.is_ok() && info.fType.contains(MFT_MENUBREAK)
}

/// The one `browse` submenu's raw handle — panics if `session` doesn't
/// have exactly one pending entry, which every test here arranges for.
fn only_pending_handle(session: &Session) -> HMENU {
    assert_eq!(
        session.pending.len(),
        1,
        "expected exactly one pending folder"
    );
    let &raw = session.pending.keys().next().unwrap();
    HMENU(raw as *mut _)
}

#[test]
fn a_browse_app_gets_an_empty_placeholder_submenu_up_front() {
    let _guard = serialized();
    let dir = TempDir::new("empty-up-front");
    dir.touch("file.txt");
    let (tree, root) = tree_with_browse(&dir.path(), "");

    let (_popup, session) = build(&tree, root);
    let submenu = only_pending_handle(&session);
    // Nothing listed yet — the whole point of laziness (see the module
    // doc): build() must not have touched the filesystem at all.
    assert_eq!(item_count(submenu), 0);
}

#[test]
fn opening_the_submenu_lists_its_folder_alphabetically() {
    let _guard = serialized();
    let dir = TempDir::new("lists-folder");
    dir.touch("b.txt");
    dir.touch("a.txt");
    let (tree, root) = tree_with_browse(&dir.path(), "");

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);

    on_init_menu_popup(&mut session, submenu);

    assert_eq!(item_count(submenu), 2);
    assert_eq!(item_text(submenu, 0), "a.txt");
    assert_eq!(item_text(submenu, 1), "b.txt");
    assert!(session.pending.is_empty(), "consumed once populated");
}

#[test]
fn a_second_open_does_not_duplicate_items() {
    let _guard = serialized();
    let dir = TempDir::new("no-duplicate");
    dir.touch("only.txt");
    let (tree, root) = tree_with_browse(&dir.path(), "");

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);

    on_init_menu_popup(&mut session, submenu);
    on_init_menu_popup(&mut session, submenu); // Windows can re-send this

    assert_eq!(item_count(submenu), 1);
}

#[test]
fn an_empty_folder_shows_a_disabled_placeholder() {
    let _guard = serialized();
    let dir = TempDir::new("truly-empty");
    let (tree, root) = tree_with_browse(&dir.path(), "");

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);
    on_init_menu_popup(&mut session, submenu);

    assert_eq!(item_count(submenu), 1);
    assert_eq!(item_text(submenu, 0), "(empty)");
}

#[test]
fn selecting_a_discovered_file_resolves_to_a_launchable_app() {
    let _guard = serialized();
    let dir = TempDir::new("resolve-selection");
    dir.touch("notes.txt");
    let (tree, root) = tree_with_browse(&dir.path(), r#"shell="true""#);

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);
    on_init_menu_popup(&mut session, submenu);

    let id = unsafe { GetMenuItemID(submenu, 0) };
    assert!(
        id >= DISCOVERED_ID_BASE,
        "a discovered file's id must come from its own range, not IDM_FIRST + NodeId"
    );

    match resolve_selection(id, &mut session).expect("a known id") {
        Selection::Launch(app) => {
            assert_eq!(
                app.shell,
                Some(true),
                "inherited from the browse node's own shell=\"true\""
            );
            assert!(app.exe.unwrap().ends_with("notes.txt"));
        }
        Selection::Node(_) | Selection::Extra(_) => {
            panic!("expected a discovered file, not a tree node")
        }
    }
}

#[test]
fn depth_lists_subfolders_and_they_stay_lazy_too() {
    let _guard = serialized();
    let dir = TempDir::new("depth");
    dir.mkdir("Sub");
    dir.touch("top.txt");
    let (tree, root) = tree_with_browse(&dir.path(), r#"depth="1""#);

    let (_popup, mut session) = build(&tree, root);
    let top = only_pending_handle(&session);
    on_init_menu_popup(&mut session, top);

    assert_eq!(item_count(top), 2, "the Sub folder, then top.txt");
    assert_eq!(item_text(top, 0), "Sub");

    // The subfolder is its own pending entry, not listed eagerly along
    // with its parent.
    assert_eq!(session.pending.len(), 1);
    let sub = HMENU(*session.pending.keys().next().unwrap() as *mut _);
    assert_eq!(item_count(sub), 0);

    on_init_menu_popup(&mut session, sub); // opening it in turn still works
    assert_eq!(item_count(sub), 1); // Sub itself is empty -> the placeholder
    assert_eq!(item_text(sub, 0), "(empty)");
}

/// A folder exactly at `depth` is shown, but flattened: a plain item —
/// not a submenu, and not one more entry in `session.pending` — that
/// resolves to opening the folder itself. Needs two levels of nesting:
/// with `depth="1"`, the *first* level (`Sub`) is still a real,
/// browsable submenu — it's `Sub`'s own child (`SubSub`, level 2) that
/// has run out of room.
#[test]
fn a_folder_past_max_depth_is_flattened_and_opens_via_the_shell() {
    let _guard = serialized();
    let dir = TempDir::new("max-depth-flatten");
    dir.mkdir("Sub");
    dir.mkdir("Sub/SubSub");
    let (tree, root) = tree_with_browse(&dir.path(), r#"depth="1""#);

    let (_popup, mut session) = build(&tree, root);
    let top = only_pending_handle(&session);
    on_init_menu_popup(&mut session, top);
    assert_eq!(item_text(top, 0), "Sub");
    assert_eq!(
        session.pending.len(),
        1,
        "Sub is still browsable at level 1"
    );

    let sub = HMENU(*session.pending.keys().next().unwrap() as *mut _);
    on_init_menu_popup(&mut session, sub);
    assert_eq!(item_count(sub), 1);
    assert_eq!(item_text(sub, 0), "SubSub");

    // Not a submenu this time — level 2 is past `depth`, so nothing was
    // registered in `session.pending` for it.
    assert!(session.pending.is_empty());

    let id = unsafe { GetMenuItemID(sub, 0) };
    match resolve_selection(id, &mut session).expect("a known id") {
        Selection::Launch(app) => {
            assert_eq!(
                app.shell,
                Some(true),
                "a directory can only be launched via the shell"
            );
            assert!(app.exe.unwrap().ends_with("SubSub"));
        }
        Selection::Node(_) | Selection::Extra(_) => {
            panic!("expected a discovered folder, not a tree node")
        }
    }
}

/// `open-folder="never"` drops a folder past `depth` entirely rather
/// than flattening it — there would be nothing left the user could do
/// with it (no submenu, and no "open" affordance either). Same two-level
/// nesting as the flattening test above: `Sub` (level 1) is still a real
/// submenu regardless of `open-folder`; it's `SubSub` (level 2, past
/// `depth`) that gets dropped.
#[test]
fn open_folder_never_drops_a_folder_past_max_depth() {
    let _guard = serialized();
    let dir = TempDir::new("open-folder-never");
    dir.mkdir("Sub");
    dir.mkdir("Sub/SubSub");
    dir.touch("Sub/inside.txt");
    let (tree, root) = tree_with_browse(&dir.path(), r#"depth="1" open-folder="never""#);

    let (_popup, mut session) = build(&tree, root);
    let top = only_pending_handle(&session);
    on_init_menu_popup(&mut session, top);
    assert_eq!(item_text(top, 0), "Sub");

    let sub = HMENU(*session.pending.keys().next().unwrap() as *mut _);
    on_init_menu_popup(&mut session, sub);

    assert_eq!(item_count(sub), 1, "inside.txt only — SubSub is dropped");
    assert_eq!(item_text(sub, 0), "inside.txt");
}

/// `open-folder="all"` adds an "Open folder" entry (and a separator)
/// ahead of a real submenu's own listing.
#[test]
fn open_folder_all_adds_an_open_entry_ahead_of_the_listing() {
    let _guard = serialized();
    let dir = TempDir::new("open-folder-all");
    dir.touch("top.txt");
    let (tree, root) = tree_with_browse(&dir.path(), r#"open-folder="all""#);

    let (_popup, mut session) = build(&tree, root);
    let top = only_pending_handle(&session);
    on_init_menu_popup(&mut session, top);

    assert_eq!(item_text(top, 0), "Open folder");
    // Position 1 is the separator this adds ahead of the (empty, since
    // depth defaults to 0 and this folder has no other files) listing —
    // `open-folder` doesn't change `depth`'s own default.
    assert_eq!(item_count(top), 3, "Open folder, a separator, then top.txt");
    assert_eq!(item_text(top, 2), "top.txt");

    let id = unsafe { GetMenuItemID(top, 0) };
    match resolve_selection(id, &mut session).expect("a known id") {
        Selection::Launch(app) => {
            assert_eq!(app.shell, Some(true));
            assert!(app.exe.unwrap().ends_with("open-folder-all"));
        }
        Selection::Node(_) | Selection::Extra(_) => {
            panic!("expected the discovered open-folder entry")
        }
    }
}

#[test]
fn a_filter_is_applied_lazily_too() {
    let _guard = serialized();
    let dir = TempDir::new("filtered");
    dir.touch("keep.sln");
    dir.touch("skip.txt");
    let (tree, root) = tree_with_browse(&dir.path(), r#"filter="sln""#);

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);
    on_init_menu_popup(&mut session, submenu);

    assert_eq!(item_count(submenu), 1);
    assert_eq!(item_text(submenu, 0), "keep.sln");
}

#[test]
fn a_leaf_item_gets_the_icon_from_its_own_exe() {
    let _guard = serialized();
    let notepad =
        std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_owned()) + r"\notepad.exe";
    let (tree, root) = tree_with_app(&notepad);
    let app_id = tree.children(root).next().expect("one child");

    let (popup, _session) = build(&tree, root);
    assert!(item_has_icon(popup.handle(), IDM_FIRST + app_id.as_u32()));
}

#[test]
fn a_group_gets_the_folder_icon_by_default() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root"><group name="Sub"><quit/></group></group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];

    let (popup, _session) = build(&tree, root);
    // A submenu item has no command id of its own to address it by
    // (`AppendMenuW`'s `MF_POPUP` slot is the submenu's own handle
    // instead — see `PopupMenu::set_item_icon_by_position`'s doc
    // comment) — position 0, the only item this popup has.
    assert!(item_has_icon_by_position(popup.handle(), 0));
}

#[test]
fn quit_gets_a_stock_icon_by_default() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root"><quit/></group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];
    let quit_id = tree.children(root).next().expect("one child");

    let (popup, _session) = build(&tree, root);
    assert!(item_has_icon(popup.handle(), IDM_FIRST + quit_id.as_u32()));
}

/// The bug report this feature exists for: `show-shortcuts="true"` (the
/// default) plus a node with a hotkey must actually draw the hint — on
/// the native (unthemed) popup `build` uses by default, that means
/// `add_item_with_shortcut`'s `"{text}\t{shortcut}"` composition
/// actually reached `AppendMenuW`, not just that `NodeData::hotkeys`
/// parsed correctly (see `config`'s own hotkey tests for that half).
#[test]
fn a_node_with_a_hotkey_shows_a_shortcut_by_default() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root"><app name="Notepad" exe="notepad.exe"><hotkey key="Win+N"/></app></group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];

    let (popup, _session) = build(&tree, root);
    assert_eq!(item_text(popup.handle(), 0), "Notepad\tWin+N");
}

/// `show-shortcuts="false"` on the node itself overrides the (on-by-
/// default) global setting — see [`shortcut_text`]'s own doc comment.
#[test]
fn show_shortcuts_false_on_a_node_suppresses_its_own_hint() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root"><app name="Notepad" exe="notepad.exe" show-shortcuts="false"><hotkey key="Win+N"/></app></group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];

    let (popup, _session) = build(&tree, root);
    assert_eq!(item_text(popup.handle(), 0), "Notepad");
}

/// A node with no hotkey at all shows no hint even with `show-shortcuts`
/// on — PortAL's own `getHotkeyText` returns `NULL` for exactly this
/// (see `hotKey.cpp`), not an empty string drawn anyway.
#[test]
fn a_node_with_no_hotkey_shows_no_shortcut() {
    let _guard = serialized();
    let (tree, root) = tree_with_app("notepad.exe");

    let (popup, _session) = build(&tree, root);
    assert_eq!(item_text(popup.handle(), 0), "App");
}

#[test]
fn a_discovered_file_gets_an_icon_once_the_submenu_opens() {
    let _guard = serialized();
    let dir = TempDir::new("icon-file");
    dir.touch("notes.txt");
    let (tree, root) = tree_with_browse(&dir.path(), "");

    let (_popup, mut session) = build(&tree, root);
    let submenu = only_pending_handle(&session);
    on_init_menu_popup(&mut session, submenu);

    let id = unsafe { GetMenuItemID(submenu, 0) };
    assert!(item_has_icon(submenu, id));
}

#[test]
fn a_discovered_subfolder_gets_the_generic_folder_icon() {
    let _guard = serialized();
    let dir = TempDir::new("icon-folder");
    dir.mkdir("Sub");
    let (tree, root) = tree_with_browse(&dir.path(), r#"depth="1""#);

    let (_popup, mut session) = build(&tree, root);
    let top = only_pending_handle(&session);
    on_init_menu_popup(&mut session, top);

    // Folders sort before files (see `browse`), and this folder is the
    // only entry — position 0.
    assert!(item_has_icon_by_position(top, 0));
}

/// `<break/>` appends nothing of its own — item_count only ever grows by
/// two, not three — but arms `MFT_MENUBREAK` on whichever sibling comes
/// right after it.
#[test]
fn a_break_starts_a_new_column_on_the_item_right_after_it() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root">
            <app name="Before" exe="notepad.exe"/>
            <break/>
            <app name="After" exe="notepad.exe"/>
        </group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];

    let (popup, _session) = build(&tree, root);
    assert_eq!(
        item_count(popup.handle()),
        2,
        "<break/> adds no item of its own"
    );
    assert_eq!(item_text(popup.handle(), 0), "Before");
    assert_eq!(item_text(popup.handle(), 1), "After");
    assert!(!item_starts_new_column(popup.handle(), 0));
    assert!(item_starts_new_column(popup.handle(), 1));
}

/// A `<break/>` with nothing after it (the last child of its parent) has
/// nothing to visibly do — the flag it arms is simply never consumed,
/// not a dangling break carried onto whatever gets added to this menu
/// next by some *other* caller.
#[test]
fn a_trailing_break_is_harmless() {
    let _guard = serialized();
    let tree = config::load_str(
        r#"<y-pop><group name="Root">
            <app name="Only" exe="notepad.exe"/>
            <break/>
        </group></y-pop>"#,
        &mut Vec::<Variable>::new(),
    )
    .expect("valid");
    let root = tree.roots[0];

    let (popup, _session) = build(&tree, root);
    assert_eq!(item_count(popup.handle()), 1);
    assert!(!item_starts_new_column(popup.handle(), 0));
}

fn named(tree: &ConfigTree, name: &str) -> NodeId {
    tree.all_nodes()
        .find(|&id| tree.node(id).name.as_ref() == name)
        .unwrap_or_else(|| panic!("no node named {name:?}"))
}

const TREE: &str = r#"<y-pop theme="native">
    <group name="Work">
        <app name="First" exe="a.exe"/>
        <separator/>
        <separator name="Tools"/>
        <break/>
        <group name="Dev">
            <app name="Editor" exe="e.exe"/>
            <group name="Deep"><app name="Target" exe="t.exe"/></group>
        </group>
    </group>
    <app name="Alone" exe="x.exe"/>
    <search><group name="Hidden"><app name="Lost" exe="l.exe"/></group></search>
</y-pop>"#;

#[test]
fn revealing_an_item_counts_the_items_above_it_and_goes_down_the_submenus() {
    use Step::{Down, Right};
    let tree = tree_from(TREE);
    let work = tree.roots[0];

    // The first item: one Down gets on it.
    assert_eq!(
        reveal_steps(&tree, named(&tree, "First")),
        Some((work, vec![Down]))
    );
    // Dev: First, the rule (skipped), Tools (a greyed item in a native
    // menu, so counted), the break (nothing) — two above it, one more to
    // start. Then into it.
    assert_eq!(
        reveal_steps(&tree, named(&tree, "Dev")),
        Some((work, vec![Down, Down, Down]))
    );
    // Through Dev (Right, and its first item is already lit), past Editor
    // to Deep, in, and the first item there is Target.
    assert_eq!(
        reveal_steps(&tree, named(&tree, "Target")),
        Some((work, vec![Down, Down, Down, Right, Down, Right]))
    );
}

#[test]
fn a_themed_menus_titled_separators_are_skipped_too() {
    use Step::Down;
    let tree = tree_from(&TREE.replace(r#"theme="native""#, r#"theme="dark""#));
    assert_eq!(
        reveal_steps(&tree, named(&tree, "Dev")).map(|(_, steps)| steps),
        Some(vec![Down, Down]),
        "only First is above it"
    );
}

#[test]
fn a_tray_icon_is_revealed_by_opening_its_menu() {
    let tree = tree_from(TREE);
    let work = tree.roots[0];
    assert_eq!(reveal_steps(&tree, work), Some((work, vec![])));
    let alone = named(&tree, "Alone");
    assert_eq!(reveal_steps(&tree, alone), Some((alone, vec![])));
}

#[test]
fn what_no_tray_menu_holds_cannot_be_revealed() {
    let tree = tree_from(TREE);
    assert_eq!(reveal_steps(&tree, named(&tree, "Lost")), None);
    assert_eq!(reveal_steps(&tree, named(&tree, "Hidden")), None);
}

// `resolve_design` and the three built-in skins have their own test
// suite alongside the code that implements them — see `crate::skins`'s
// own `mod tests`.
