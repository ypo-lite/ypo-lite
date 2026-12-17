use super::*;

/// `rsc/y-plore.xml` documents every setting at its default: it must say
/// what the code does.
const SHIPPED: &str = super::DEFAULT_XML;

#[test]
fn the_second_pane_is_off_unless_enabled() {
    assert!(!Settings::default().second_pane_enabled);
    let loaded = Settings::parse(r#"<y-plore><second-pane enabled="yes"/></y-plore>"#);
    assert!(loaded.settings.second_pane_enabled);
    let loaded = Settings::parse(r#"<y-plore><second-pane enabled="maybe"/></y-plore>"#);
    assert!(!loaded.settings.second_pane_enabled);
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn the_second_pane_gives_way_as_said_and_the_sidebar_by_default() {
    assert_eq!(Settings::default().second_pane_narrow, Narrow::Sidebar);
    let loaded = Settings::parse(r#"<y-plore><second-pane narrow="second"/></y-plore>"#);
    assert_eq!(loaded.settings.second_pane_narrow, Narrow::Second);
    assert!(loaded.warnings.is_empty());
    let loaded = Settings::parse(r#"<y-plore><second-pane narrow="wide" x="1"/></y-plore>"#);
    assert_eq!(loaded.settings.second_pane_narrow, Narrow::Sidebar);
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn the_address_bar_follows_the_focus_unless_said() {
    assert_eq!(Settings::default().second_pane_address, AddressBar::Focus);
    for (word, mode) in [
        ("main", AddressBar::Main),
        ("focus", AddressBar::Focus),
        ("split", AddressBar::Split),
    ] {
        let xml = format!(r#"<y-plore><second-pane address-bar="{word}"/></y-plore>"#);
        let loaded = Settings::parse(&xml);
        assert_eq!(loaded.settings.second_pane_address, mode);
        assert!(loaded.warnings.is_empty());
    }
    let loaded = Settings::parse(r#"<y-plore><second-pane address-bar="both"/></y-plore>"#);
    assert_eq!(loaded.settings.second_pane_address, AddressBar::Focus);
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn the_other_path_keeps_a_share_of_the_bar() {
    assert_eq!(Settings::default().second_pane_address_min, 20);
    let loaded = Settings::parse(r#"<y-plore><second-pane address-min="30"/></y-plore>"#);
    assert_eq!(loaded.settings.second_pane_address_min, 30);
    assert!(loaded.warnings.is_empty());
    for bad in ["5", "80", "lots"] {
        let xml = format!(r#"<y-plore><second-pane address-min="{bad}"/></y-plore>"#);
        let loaded = Settings::parse(&xml);
        assert_eq!(loaded.settings.second_pane_address_min, 20);
        assert_eq!(loaded.warnings.len(), 1, "{bad}");
    }
}

#[test]
fn the_shipped_file_is_the_defaults() {
    let loaded = Settings::parse(SHIPPED);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert!(!loaded.malformed);
    assert_eq!(loaded.settings, Settings::default());
}

#[test]
fn favourites_left_in_the_settings_are_said_to_have_moved() {
    let loaded =
        Settings::parse(r#"<y-plore><favourites><folder path="C:\Dev"/></favourites></y-plore>"#);
    assert!(loaded.settings.favourites.is_empty());
    assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
    assert!(loaded.warnings[0].contains("y-plore-folders.xml"));
}

#[test]
fn both_files_make_the_settings() {
    let loaded = Settings::parse_both(
        Some(r#"<y-plore><git enabled="yes"/></y-plore>"#),
        Some(
            r#"<y-plore-folders>
  <favourites><folder path="C:\Dev" icon="code"/></favourites>
  <looks><folder path="D:\Photos" color="orange"/></looks>
  <git-trust><folder path="C:\Dev" trust="yes"/></git-trust>
</y-plore-folders>"#,
        ),
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let settings = loaded.settings;
    assert!(settings.git.enabled && settings.git.folders.is_trusted(r"C:\Dev"));
    assert_eq!(settings.favourites[0].path, r"C:\Dev");
    assert!(settings.looks.get(r"D:\Photos").is_some());
    let broken = Settings::parse_both(None, Some("<y-plore-folders><looks>"));
    assert!(!broken.malformed, "the settings are not the broken file");
    assert_eq!(broken.warnings.len(), 1, "{:?}", broken.warnings);
    assert!(broken.settings.git.folders.0.is_empty());
}

#[test]
fn without_a_file_every_deletion_is_confirmed() {
    let defaults = Settings::default();
    assert!(defaults.confirm_delete && defaults.confirm_permanent_delete);
    let loaded = Settings::parse("<y-plore/>");
    assert_eq!(loaded.settings, defaults);
    assert!(loaded.warnings.is_empty());
}

#[test]
fn a_confirmation_can_be_turned_off_on_its_own() {
    let loaded = Settings::parse(r#"<y-plore><operations confirm-delete="no"/></y-plore>"#);
    assert!(!loaded.settings.confirm_delete);
    assert!(loaded.settings.confirm_permanent_delete);
    assert!(loaded.warnings.is_empty());
}

#[test]
fn a_wrong_value_or_name_warns_and_the_rest_loads() {
    let loaded = Settings::parse(
        r#"<y-plore>
  <operations confirm-delete="maybe" confirm-permanent-delete="off" colour="red"/>
</y-plore>"#,
    );
    assert!(loaded.settings.confirm_delete, "kept its default");
    assert!(!loaded.settings.confirm_permanent_delete);
    assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
}

#[test]
fn tabs_open_in_the_same_folder_with_a_close_button_each_by_default() {
    let defaults = Settings::default();
    assert_eq!(defaults.new_tab, NewTab::SameFolder);
    assert_eq!(defaults.close_button, CloseButton::All);
}

#[test]
fn the_start_page_has_a_title_and_a_look() {
    let defaults = Settings::default().start_page;
    assert_eq!(defaults.title, "Start");
    assert!(defaults.look.is_default());
    let loaded = Settings::parse(
        r#"<y-plore><start-page title="Home" icon="star" color="blue" x="1"/></y-plore>"#,
    );
    assert_eq!(loaded.settings.start_page.title, "Home");
    assert_eq!(
        loaded.settings.start_page.look,
        crate::look::Look::parse(Some("star"), Some("blue"))
    );
    assert_eq!(loaded.warnings.len(), 1, "{:?}", loaded.warnings);
    let unknown = Settings::parse(r#"<y-plore><start-page title=" " icon="nope"/></y-plore>"#);
    assert_eq!(unknown.settings.start_page.title, "Start", "an empty title");
    assert!(
        unknown.warnings[0].contains("\"nope\""),
        "{:?}",
        unknown.warnings
    );
}

#[test]
fn the_tab_settings_are_read() {
    let loaded =
        Settings::parse(r#"<y-plore><tabs new-tab="home" close-button="active"/></y-plore>"#);
    assert_eq!(loaded.settings.new_tab, NewTab::Home);
    assert_eq!(loaded.settings.close_button, CloseButton::Active);
    assert!(loaded.warnings.is_empty());
    let loaded = Settings::parse(r#"<y-plore><tabs new-tab="D:\Work"/></y-plore>"#);
    assert_eq!(loaded.settings.new_tab, NewTab::Path(r"D:\Work".into()));
    let loaded = Settings::parse(r#"<y-plore><tabs new-tab="start"/></y-plore>"#);
    assert_eq!(loaded.settings.new_tab, NewTab::Start);
    let loaded = Settings::parse(r#"<y-plore><tabs close-button="sometimes" x="1"/></y-plore>"#);
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn the_session_is_restored_unless_said_otherwise() {
    assert_eq!(Settings::default().restore, Restore::Yes);
    let loaded = Settings::parse(r#"<y-plore><session restore="pinned"/></y-plore>"#);
    assert_eq!(loaded.settings.restore, Restore::Pinned);
    assert!(loaded.warnings.is_empty());
    let loaded = Settings::parse(r#"<y-plore><session restore="no"/></y-plore>"#);
    assert_eq!(loaded.settings.restore, Restore::No);
    let loaded = Settings::parse(r#"<y-plore><session restore="always" x="1"/></y-plore>"#);
    assert_eq!(loaded.settings.restore, Restore::Yes, "kept its default");
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn an_old_free_space_setting_is_a_warning_and_the_rest_still_loads() {
    let loaded = Settings::parse(
        r#"<y-plore><sidebar free-space="no" side="right"/><recent keep="7"/></y-plore>"#,
    );
    assert_eq!(loaded.warnings.len(), 2, "{:?}", loaded.warnings);
    assert!(loaded.warnings[0].contains("free-space") && loaded.warnings[0].contains("gone"));
    assert!(loaded.warnings[1].contains("side"));
    assert_eq!(loaded.settings.recent_keep, 7);
    assert!(!loaded.malformed);
}

#[test]
fn quick_jump_searches_everything_by_default_and_reads_its_sources_and_rows() {
    let defaults = Settings::default().quick_jump;
    assert_eq!((defaults.sources, defaults.max), (Sources::ALL, 12));
    let loaded =
        Settings::parse(r#"<y-plore><quick-jump sources="tabs recent" max="20"/></y-plore>"#);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let jump = loaded.settings.quick_jump;
    assert!(jump.sources.tabs && jump.sources.recent && !jump.sources.drives);
    assert_eq!(jump.max, 20);
    let wrong = Settings::parse(
        r#"<y-plore><quick-jump sources="tabs bookmarks" max="0" colour="red"/></y-plore>"#,
    );
    assert_eq!(wrong.warnings.len(), 3, "{:?}", wrong.warnings);
    assert_eq!(
        wrong.settings.quick_jump,
        QuickJump::default(),
        "what is wrong keeps its default"
    );
}

#[test]
fn fifty_recent_folders_are_kept_unless_said_otherwise() {
    assert_eq!(Settings::default().recent_keep, 50);
    let loaded = Settings::parse(r#"<y-plore><recent keep="0"/></y-plore>"#);
    assert_eq!(loaded.settings.recent_keep, 0);
    assert!(loaded.warnings.is_empty());
    let loaded = Settings::parse(r#"<y-plore><recent keep="many" days="3"/></y-plore>"#);
    assert_eq!(loaded.settings.recent_keep, 50, "kept its default");
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn the_tree_lists_a_hundred_folders_unless_said_otherwise() {
    assert_eq!(Settings::default().tree_max_folders, 100);
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-max-folders="0"/></y-plore>"#);
    assert_eq!(loaded.settings.tree_max_folders, 0);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-max-folders="all"/></y-plore>"#);
    assert_eq!(loaded.settings.tree_max_folders, 100, "kept its default");
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn the_tree_lists_the_way_to_the_current_folder_unless_said_otherwise() {
    let settings = Settings::default();
    assert_eq!(
        (settings.tree_reveal, settings.tree_network),
        (Reveal::List, Reveal::List)
    );
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-network="path"/></y-plore>"#);
    assert_eq!(loaded.settings.tree_reveal, Reveal::List);
    assert_eq!(loaded.settings.tree_network, Reveal::Path);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-reveal="path"/></y-plore>"#);
    assert_eq!(loaded.settings.tree_reveal, Reveal::Path);
    assert_eq!(loaded.settings.tree_network, Reveal::List);
    let loaded =
        Settings::parse(r#"<y-plore><sidebar tree-reveal="no" tree-network="yes"/></y-plore>"#);
    assert_eq!(
        loaded.settings.tree_reveal,
        Reveal::List,
        "kept its default"
    );
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn the_sidebar_shows_windows_icons_unless_said_otherwise() {
    let settings = Settings::default();
    assert_eq!(
        (settings.places_icons, settings.tree_icons),
        (ListIcons::Windows, ListIcons::Windows)
    );
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-icons="glyphs"/></y-plore>"#);
    assert_eq!(loaded.settings.places_icons, ListIcons::Windows);
    assert_eq!(loaded.settings.tree_icons, ListIcons::Glyphs);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let loaded = Settings::parse(r#"<y-plore><sidebar places-icons="big"/></y-plore>"#);
    assert_eq!(loaded.settings.places_icons, ListIcons::Windows);
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn tabs_quick_jump_and_the_path_bar_show_windows_icons_unless_said_otherwise() {
    let all = |s: &Settings| [s.tab_icons, s.jump_icons, s.path_bar_icons];
    assert_eq!(all(&Settings::default()), [ListIcons::Windows; 3]);
    let loaded = Settings::parse(
        r#"<y-plore><tabs icons="glyphs"/><quick-jump icons="glyphs"/><path-bar icons="glyphs"/></y-plore>"#,
    );
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    assert_eq!(all(&loaded.settings), [ListIcons::Glyphs; 3]);
    let loaded = Settings::parse(
        r#"<y-plore><tabs icons="no"/><quick-jump icons=""/><path-bar icons="x" size="2"/></y-plore>"#,
    );
    assert_eq!(loaded.warnings.len(), 4, "{:?}", loaded.warnings);
    assert_eq!(all(&loaded.settings), [ListIcons::Windows; 3]);
}

#[test]
fn the_tree_hides_dot_folders_unless_said_otherwise() {
    assert!(Settings::default().tree_hide_dots);
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-dot-folders="show"/></y-plore>"#);
    assert!(!loaded.settings.tree_hide_dots);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let loaded = Settings::parse(r#"<y-plore><sidebar tree-dot-folders="no"/></y-plore>"#);
    assert!(loaded.settings.tree_hide_dots, "kept its default");
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn the_trees_open_folders_are_not_written_unless_asked() {
    assert!(!Settings::default().session_tree);
    let loaded = Settings::parse(r#"<y-plore><session tree="yes" restore="pinned"/></y-plore>"#);
    assert!(loaded.settings.session_tree);
    assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
    let loaded = Settings::parse(r#"<y-plore><session tree="maybe"/></y-plore>"#);
    assert!(!loaded.settings.session_tree);
    assert_eq!(loaded.warnings.len(), 1);
}

#[test]
fn where_a_second_start_opens_is_read() {
    assert_eq!(Settings::default().instance_open, InstanceOpen::Auto);
    let loaded = Settings::parse(r#"<y-plore><instance open="window"/></y-plore>"#);
    assert_eq!(loaded.settings.instance_open, InstanceOpen::Window);
    assert!(loaded.warnings.is_empty());
    let loaded = Settings::parse(r#"<y-plore><instance open="tab"/></y-plore>"#);
    assert_eq!(loaded.settings.instance_open, InstanceOpen::Tab);
    let loaded = Settings::parse(r#"<y-plore><instance open="new" single="no"/></y-plore>"#);
    assert_eq!(
        loaded.settings.instance_open,
        InstanceOpen::Auto,
        "kept its default"
    );
    assert_eq!(loaded.warnings.len(), 2);
}

#[test]
fn a_malformed_file_uses_the_defaults_and_says_where() {
    let loaded = Settings::parse("<y-plore><operations");
    assert_eq!(loaded.settings, Settings::default());
    assert_eq!(loaded.warnings.len(), 1);
    assert!(loaded.warnings[0].contains("line"));
}
