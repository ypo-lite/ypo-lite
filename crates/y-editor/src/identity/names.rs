//! Everything that says which application this is: the names of its files,
//! windows and settings app. The application gives them at start ([`set`]);
//! the rest of the code asks [`get`] and writes none of them.

use std::sync::OnceLock;

use crate::commands::HostCommand;

/// One application's names.
pub struct Names {
    /// Its folder, the root element of its settings, and what its state files
    /// start with.
    pub name: &'static str,
    /// What the window, menus and messages call it.
    pub title: &'static str,
    /// The settings file, next to which the state files are.
    pub settings_file: &'static str,
    /// What is written when the user asks for the settings and has no file:
    /// every setting at its default.
    pub default_settings: &'static str,
    /// What the window classes and mutex names start with.
    pub class_prefix: &'static str,
    /// The class of a main window.
    pub main_class: &'static str,
    /// The class of the picture of a tab being dragged.
    pub ghost_class: &'static str,
    /// Marks a tab carried from one window to another.
    pub carry_magic: usize,
    /// The settings app: its executable, looked for next to the application's,
    pub config_exe: &'static str,
    /// its single-instance mutex name,
    pub config_instance: &'static str,
    /// and its window title, which a second launch finds the open one by.
    pub config_title: &'static str,
    /// The commands it adds to the editor's.
    pub commands: &'static [HostCommand],
    /// The command of [`Names::commands`] the title bar's magnifier runs;
    /// without one there is no magnifier.
    pub magnifier: Option<u16>,
    /// The sections of its settings that are the host's: the editor keeps
    /// them, and gives them to [`crate::Host::settings`].
    pub host_sections: &'static [&'static str],
}

impl Names {
    /// The class (or mutex name) `of` this application.
    pub fn class(&self, of: &str) -> String {
        format!("{}.{of}", self.class_prefix)
    }
}

static SET: OnceLock<&'static Names> = OnceLock::new();

/// Says which application is running, before anything asks; the first call
/// wins.
pub fn set(names: &'static Names) {
    let _ = SET.set(names);
}

/// The names of the application that is running.
///
/// # Panics
///
/// [`set`] was not called.
pub fn get() -> &'static Names {
    #[cfg(test)]
    set(&TEST);
    SET.get()
        .expect("names::set was not called at the start of the process")
}

/// The names this crate's tests run under: nobody's.
#[cfg(test)]
static TEST: Names = Names {
    name: "test-editor",
    title: "Test-Editor",
    settings_file: "test-editor.xml",
    default_settings: "<test-editor/>",
    class_prefix: "YpoLite.TestEditor",
    main_class: "YpoLite.TestEditor.Main",
    ghost_class: "YpoLite.TestEditor.TabGhost",
    carry_magic: 0x5445_5354,
    config_exe: "test-editor-config.exe",
    config_instance: "YpoLite.TestEditorConfig",
    config_title: "test-editor \u{2014} Configuration",
    commands: &[],
    host_sections: &[],
    magnifier: None,
};
