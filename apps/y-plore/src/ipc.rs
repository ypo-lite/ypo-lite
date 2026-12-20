//! The names y-plore and its settings app share (`apps/y-plore-config/docs/
//! design/plan.md`, Phase 2): the executable, the single-instance name, the
//! window title, the screens a `--screen` opens, and how to tell whether
//! y-plore runs. In the library so both programs derive them from the same
//! constants, as `y_coustic::ipc` and `y_pop::ipc` do.
//!
//! **No reload message** (D3): y-plore watches its two files and applies a
//! change by itself, so the settings app has nothing to ask.

use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::PCWSTR;

/// The class of y-plore's windows: a running y-plore has at least one.
pub const CLASS: &str = "YpoLite.YPlore.Main";

/// The settings app's executable, looked for next to `y-plore.exe`.
pub const CONFIG_EXE: &str = "y-plore-config.exe";

/// The settings app's single-instance name.
pub const CONFIG_INSTANCE: &str = "YpoLite.YPloreConfig";

/// The settings app's window title: what a second launch finds the open one
/// by (a WinUI window's class name is the framework's).
pub const CONFIG_TITLE: &str = "Y-Plore - Settings";

/// A screen of the settings app, as `--screen` names it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    General,
    Tabs,
    Sidebar,
    FileList,
    OpenWith,
    Marks,
    Catalog,
    Git,
    Keys,
    Favourites,
    Looks,
    GitTrust,
    Missing,
    Places,
}

impl Screen {
    /// In the navigation pane's order: the nine of `y-plore.xml`, then the
    /// five of `y-plore-folders.xml`.
    pub const ALL: [Screen; 14] = [
        Screen::General,
        Screen::Tabs,
        Screen::Sidebar,
        Screen::FileList,
        Screen::OpenWith,
        Screen::Marks,
        Screen::Catalog,
        Screen::Git,
        Screen::Keys,
        Screen::Places,
        Screen::Favourites,
        Screen::Looks,
        Screen::GitTrust,
        Screen::Missing,
    ];

    /// Its `--screen` word.
    pub fn word(self) -> &'static str {
        match self {
            Screen::General => "general",
            Screen::Tabs => "tabs",
            Screen::Sidebar => "sidebar",
            Screen::FileList => "file-list",
            Screen::OpenWith => "open-with",
            Screen::Marks => "marks",
            Screen::Catalog => "icons",
            Screen::Git => "git",
            Screen::Keys => "keys",
            Screen::Favourites => "favourites",
            Screen::Looks => "looks",
            Screen::GitTrust => "git-trust",
            Screen::Missing => "missing",
            Screen::Places => "places",
        }
    }

    /// The screen `word` names (case does not count).
    pub fn parse(word: &str) -> Option<Screen> {
        let word = word.trim();
        Self::ALL
            .into_iter()
            .find(|screen| screen.word().eq_ignore_ascii_case(word))
    }

    /// Whether it edits `y-plore-folders.xml` (live) rather than
    /// `y-plore.xml` (Save).
    pub fn is_folders(self) -> bool {
        matches!(
            self,
            Screen::Places
                | Screen::Favourites
                | Screen::Looks
                | Screen::GitTrust
                | Screen::Missing
        )
    }
}

/// Whether y-plore runs in this session (a window of its class is there).
pub fn is_running() -> bool {
    let class: Vec<u16> = CLASS.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a plain search among the top-level windows, with a
    // NUL-terminated class name that outlives the call.
    unsafe { FindWindowW(PCWSTR(class.as_ptr()), PCWSTR::null()) }.is_ok()
}

/// What the settings app is given: `--config <y-plore.xml>` and `--screen
/// <word>`, both optional. Read from `arguments` (the command line without
/// the program), pure for the tests.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfigArgs {
    pub config: Option<std::path::PathBuf>,
    pub screen: Option<Screen>,
}

impl ConfigArgs {
    pub fn parse(arguments: impl IntoIterator<Item = String>) -> ConfigArgs {
        let mut args = ConfigArgs::default();
        let mut arguments = arguments.into_iter();
        while let Some(argument) = arguments.next() {
            if argument.eq_ignore_ascii_case("--config") {
                args.config = arguments.next().map(Into::into);
            } else if argument.eq_ignore_ascii_case("--screen") {
                args.screen = arguments.next().as_deref().and_then(Screen::parse);
            }
        }
        args
    }

    /// The two files: `--config`'s (else where y-plore finds it, see
    /// [`crate::settings::path`]) and the folders file next to it.
    pub fn files(&self) -> (std::path::PathBuf, std::path::PathBuf) {
        let settings = self.config.clone().unwrap_or_else(crate::settings::path);
        let folders = settings.with_file_name(crate::folders::FILE_NAME);
        (settings, folders)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_screen_reads_back_from_its_word() {
        for screen in Screen::ALL {
            assert_eq!(Screen::parse(screen.word()), Some(screen));
        }
        assert_eq!(Screen::parse(" GIT-TRUST "), Some(Screen::GitTrust));
        assert_eq!(Screen::parse("nope"), None);
        let folders = Screen::ALL.iter().filter(|s| s.is_folders()).count();
        assert_eq!(folders, 5);
    }

    #[test]
    fn the_settings_app_reads_its_command_line() {
        let args = |line: &str| ConfigArgs::parse(line.split_whitespace().map(String::from));
        let given = args(r"--config D:\cfg\y-plore.xml --screen looks");
        assert_eq!(given.screen, Some(Screen::Looks));
        let (settings, folders) = given.files();
        assert_eq!(settings, std::path::PathBuf::from(r"D:\cfg\y-plore.xml"));
        assert_eq!(
            folders,
            std::path::PathBuf::from(r"D:\cfg\y-plore-folders.xml")
        );
        assert_eq!(args("--screen what").screen, None, "an unknown screen");
        assert_eq!(args("").config, None);
    }

    #[test]
    fn names_belong_to_y_plore() {
        assert!(CONFIG_INSTANCE.starts_with("YpoLite.YPlore"));
        assert!(CONFIG_EXE.starts_with("y-plore"));
        assert!(CONFIG_TITLE.starts_with("Y-Plore"));
    }
}
