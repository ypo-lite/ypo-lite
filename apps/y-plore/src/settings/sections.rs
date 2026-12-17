//! The readers of the plain sections of `y-plore.xml`, one per element:
//! each sets what it knows in [`Loaded`] and warns of the rest.

use y_core::xml::Element;

use super::*;

/// `<operations>`.
pub(super) fn read_operations(operations: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in operations.attributes() {
        let slot = match name {
            "confirm-delete" => &mut loaded.settings.confirm_delete,
            "confirm-permanent-delete" => &mut loaded.settings.confirm_permanent_delete,
            _ => {
                loaded.warnings.push(format!(
                    "{FILE_NAME}: unknown setting \"{name}\" in <operations> (line {})",
                    operations.line()
                ));
                continue;
            }
        };
        match operations.attr_bool(name) {
            Some(on) => *slot = on,
            None => loaded.warnings.push(format!(
                "{FILE_NAME}: \"{value}\" is not yes or no for {name} (line {})",
                operations.line()
            )),
        }
    }
}

/// `<tabs>`.
pub(super) fn read_tabs(tabs: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in tabs.attributes() {
        match name {
            "new-tab" => {
                loaded.settings.new_tab = match value.trim() {
                    "same-folder" => NewTab::SameFolder,
                    "home" => NewTab::Home,
                    "start" => NewTab::Start,
                    "" => NewTab::SameFolder,
                    path => NewTab::Path(path.to_string()),
                }
            }
            "close-button" => match value.trim() {
                "all" => loaded.settings.close_button = CloseButton::All,
                "active" => loaded.settings.close_button = CloseButton::Active,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: close-button is \"all\" or \"active\", not \"{value}\" (line {})",
                    tabs.line()
                )),
            },
            "pinned" => match PinnedShow::from_name(value.trim()) {
                Some(show) => loaded.settings.pinned.show = show,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: pinned is \"name\" or \"icon\", not \"{value}\" (line {})",
                    tabs.line()
                )),
            },
            "pinned-width" => match PinnedWidth::from_name(value.trim()) {
                Some(width) => loaded.settings.pinned.width = width,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: pinned-width is \"30%\" to \"100%\" or \"44\" to \"220\", \
                     not \"{value}\" (line {})",
                    tabs.line()
                )),
            },
            "pinned-mark" => match PinnedMark::from_name(value.trim()) {
                Some(mark) => loaded.settings.pinned.mark = mark,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: pinned-mark is \"line\", \"pin\", \"both\" or \"none\", \
                     not \"{value}\" (line {})",
                    tabs.line()
                )),
            },
            "pinned-divider" => match tabs.attr_bool(name) {
                Some(on) => loaded.settings.pinned.divider = on,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: pinned-divider is \"yes\" or \"no\", not \"{value}\" (line {})",
                    tabs.line()
                )),
            },
            "icons" => icons(
                &mut loaded.settings.tab_icons,
                name,
                value,
                tabs.line(),
                &mut loaded.warnings,
            ),
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <tabs> (line {})",
                tabs.line()
            )),
        }
    }
}

/// `<session>`.
pub(super) fn read_session(session: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in session.attributes() {
        match name {
            "tree" => match session.attr_bool(name) {
                Some(on) => loaded.settings.session_tree = on,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: \"{value}\" is not yes or no for tree (line {})",
                    session.line()
                )),
            },
            "restore" => match value.trim() {
                "yes" => loaded.settings.restore = Restore::Yes,
                "pinned" => loaded.settings.restore = Restore::Pinned,
                "no" => loaded.settings.restore = Restore::No,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: restore is \"yes\", \"pinned\" or \"no\", not \"{value}\" (line {})",
                    session.line()
                )),
            },
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <session> (line {})",
                session.line()
            )),
        }
    }
}

/// `<instance>`.
pub(super) fn read_instance(instance: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in instance.attributes() {
        match name {
            "open" => match value.trim() {
                "auto" => loaded.settings.instance_open = InstanceOpen::Auto,
                "tab" => loaded.settings.instance_open = InstanceOpen::Tab,
                "window" => loaded.settings.instance_open = InstanceOpen::Window,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: open is \"auto\", \"tab\" or \"window\", not \"{value}\" (line {})",
                    instance.line()
                )),
            },
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <instance> (line {})",
                instance.line()
            )),
        }
    }
}

/// `<start-page>`.
pub(super) fn read_start_page(start: Element<'_>, loaded: &mut Loaded) {
    let (mut icon, mut color) = (None, None);
    for (name, value) in start.attributes() {
        match name {
            "title" if !value.trim().is_empty() => {
                loaded.settings.start_page.title = value.trim().to_string();
            }
            "title" => {}
            "icon" => icon = Some(value),
            "color" => color = Some(value),
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <start-page> (line {})",
                start.line()
            )),
        }
    }
    loaded.settings.start_page.look = crate::look::Look::parse(icon, color);
}

/// `<recent>`.
pub(super) fn read_recent(recent: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in recent.attributes() {
        match name {
            "keep" => match value.trim().parse::<usize>() {
                Ok(keep) if RECENT_KEEP.contains(&keep) => loaded.settings.recent_keep = keep,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: keep is a number of folders from 0 (none) to {}, not \"{value}\" (line {})",
                    RECENT_KEEP.end(),
                    recent.line()
                )),
            },
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <recent> (line {})",
                recent.line()
            )),
        }
    }
}

/// `<quick-jump>`.
pub(super) fn read_quick_jump(jump: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in jump.attributes() {
        match name {
            "sources" => match Sources::parse(value) {
                Ok(sources) => loaded.settings.quick_jump.sources = sources,
                Err(error) => loaded.warnings.push(format!(
                    "{FILE_NAME}: {error} for sources in <quick-jump> (line {})",
                    jump.line()
                )),
            },
            "max" => match value.trim().parse::<usize>() {
                Ok(max) if QUICK_JUMP_MAX.contains(&max) => loaded.settings.quick_jump.max = max,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: max is a number of rows from 1 to 100, not \"{value}\" (line {})",
                    jump.line()
                )),
            },
            "icons" => icons(
                &mut loaded.settings.jump_icons,
                name,
                value,
                jump.line(),
                &mut loaded.warnings,
            ),
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <quick-jump> (line {})",
                jump.line()
            )),
        }
    }
}

/// `<favourites>`.
pub(super) fn read_favourites(favourites: Element<'_>, loaded: &mut Loaded) {
    loaded.warnings.push(format!(
        "{FILE_NAME}: <favourites> is no longer read here: the favourites are in {} (line {})",
        crate::folders::FILE_NAME,
        favourites.line()
    ));
}

/// `<sidebar>`.
pub(super) fn read_sidebar(sidebar: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in sidebar.attributes() {
        match name {
            "tree-max-folders" => match value.trim().parse::<usize>() {
                Ok(max) if TREE_MAX_FOLDERS.contains(&max) => loaded.settings.tree_max_folders = max,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: tree-max-folders is a number of folders from 0 (no limit) to {}, not \"{value}\" (line {})",
                    TREE_MAX_FOLDERS.end(),
                    sidebar.line()
                )),
            },
            "tree-reveal" | "tree-network" => {
                let reveal = match value.trim() {
                    "list" => Reveal::List,
                    "path" => Reveal::Path,
                    _ => {
                        loaded.warnings.push(format!(
                            "{FILE_NAME}: {name} is \"list\" or \"path\", not \"{value}\" (line {})",
                            sidebar.line()
                        ));
                        continue;
                    }
                };
                if name == "tree-reveal" {
                    loaded.settings.tree_reveal = reveal;
                } else {
                    loaded.settings.tree_network = reveal;
                }
            }
            "places-icons" | "tree-icons" => {
                let slot = if name == "places-icons" {
                    &mut loaded.settings.places_icons
                } else {
                    &mut loaded.settings.tree_icons
                };
                icons(slot, name, value, sidebar.line(), &mut loaded.warnings);
            }
            "tree-dot-folders" => match value.trim() {
                "hide" => loaded.settings.tree_hide_dots = true,
                "show" => loaded.settings.tree_hide_dots = false,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: tree-dot-folders is \"hide\" or \"show\", not \"{value}\" (line {})",
                    sidebar.line()
                )),
            },
            // Gone (slice 13, D15): a drive's space is an overlay now.
            "free-space" => loaded.warnings.push(format!(
                "{FILE_NAME}: free-space of <sidebar> is gone: a drive's free space shows when the pointer rests on it (line {})",
                sidebar.line()
            )),
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <sidebar> (line {})",
                sidebar.line()
            )),
        }
    }
}

/// `<path-bar>`.
pub(super) fn read_path_bar(path_bar: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in path_bar.attributes() {
        match name {
            "icons" => icons(
                &mut loaded.settings.path_bar_icons,
                name,
                value,
                path_bar.line(),
                &mut loaded.warnings,
            ),
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <path-bar> (line {})",
                path_bar.line()
            )),
        }
    }
}

/// `<second-pane>`.
pub(super) fn read_second_pane(second: Element<'_>, loaded: &mut Loaded) {
    for (name, value) in second.attributes() {
        match name {
            "enabled" => match second.attr_bool(name) {
                Some(on) => loaded.settings.second_pane_enabled = on,
                None => loaded.warnings.push(format!(
                    "{FILE_NAME}: \"{value}\" is not yes or no for enabled in <second-pane> (line {})",
                    second.line()
                )),
            },
            "narrow" => match value.trim() {
                "sidebar" => loaded.settings.second_pane_narrow = Narrow::Sidebar,
                "second" => loaded.settings.second_pane_narrow = Narrow::Second,
                "nothing" => loaded.settings.second_pane_narrow = Narrow::Nothing,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: narrow is \"sidebar\", \"second\" or \"nothing\", not \"{value}\" (line {})",
                    second.line()
                )),
            },
            "address-min" => match value.trim().trim_end_matches('%').parse::<u8>() {
                Ok(min) if ADDRESS_MIN.contains(&min) => {
                    loaded.settings.second_pane_address_min = min;
                }
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: address-min is a percentage from 10 to 50, not \"{value}\" (line {})",
                    second.line()
                )),
            },
            "address-bar" => match value.trim() {
                "main" => loaded.settings.second_pane_address = AddressBar::Main,
                "focus" => loaded.settings.second_pane_address = AddressBar::Focus,
                "split" => loaded.settings.second_pane_address = AddressBar::Split,
                _ => loaded.warnings.push(format!(
                    "{FILE_NAME}: address-bar is \"main\", \"focus\" or \"split\", not \"{value}\" (line {})",
                    second.line()
                )),
            },
            _ => loaded.warnings.push(format!(
                "{FILE_NAME}: unknown setting \"{name}\" in <second-pane> (line {})",
                second.line()
            )),
        }
    }
}
