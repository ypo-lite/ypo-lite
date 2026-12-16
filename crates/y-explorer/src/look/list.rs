//! How the file list draws its icons (`docs/design/icons.md`, §2): the
//! Windows icons of the types, or glyphs of the [`Catalog`](super::Catalog),
//! chosen by extension (`<list>`, `<file-types>`).
//!
//! No window, no disk (unit tested): the drawing is the UI's.

use super::Look;

/// The extensions of the rule for the files no other rule names.
pub const OTHERS: &str = "*";

/// The default rules: extensions, then the names of an icon and of a colour
/// of the default catalog (an empty colour: the text's).
const TYPES: [(&str, &str, &str); 8] = [
    (
        "txt md rtf pdf doc docx odt xls xlsx ods csv ppt pptx odp",
        "document",
        "blue",
    ),
    (
        "png jpg jpeg gif bmp webp svg ico tif tiff heic avif psd",
        "photo",
        "green",
    ),
    ("mp3 flac wav aac ogg opus m4a wma mid", "music", "purple"),
    ("mp4 mkv avi mov wmv webm m4v mpg mpeg", "video", "pink"),
    ("zip 7z rar tar gz bz2 xz zst cab iso", "package", "red"),
    (
        "rs c h cpp hpp cs java kt go py rb php js jsx ts tsx html css scss \
         xml json toml yaml yml ini sql sh ps1 psm1 bat cmd",
        "code",
        "orange",
    ),
    ("exe com scr msi msix appx lnk", "app", "teal"),
    (OTHERS, "document", ""),
];

/// The default colour of a folder in glyph style.
const FOLDER_COLOR: &str = "yellow";

/// What the list draws.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ListIcons {
    /// The Windows icon of each type.
    #[default]
    Windows,
    /// Glyphs of the catalog, for folders and files.
    Glyphs,
}

/// One `<file-type>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileType {
    /// In ASCII lower case, without the dot; or [`OTHERS`].
    pub extensions: Vec<String>,
    pub look: Look,
}

/// `<list>` and `<file-types>`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ListStyle {
    pub icons: ListIcons,
    /// Programs, icons and shortcuts show their own icon, in both styles.
    pub program_icons: bool,
    /// In glyph style, what a folder without a look of its own is drawn as:
    /// the folder glyph (no icon) in this colour.
    pub folder: Look,
    /// In order: of two rules for one extension, the first counts.
    pub types: Vec<FileType>,
}

impl ListIcons {
    /// `windows` or `glyphs`, as the file writes them.
    pub fn parse(word: &str) -> Option<ListIcons> {
        match word.trim() {
            "windows" => Some(ListIcons::Windows),
            "glyphs" => Some(ListIcons::Glyphs),
            _ => None,
        }
    }
}

impl Default for ListStyle {
    fn default() -> Self {
        Self {
            icons: ListIcons::default(),
            program_icons: true,
            folder: Look::parse(None, Some(FOLDER_COLOR)),
            types: TYPES
                .iter()
                .map(|&(extensions, icon, color)| FileType {
                    extensions: extensions.split_whitespace().map(String::from).collect(),
                    look: Look::parse(Some(icon), Some(color)),
                })
                .collect(),
        }
    }
}

/// What follows the last dot of a file's name (`.gitignore` is all
/// extension, as Windows sees it).
fn extension(name: &str) -> Option<&str> {
    name.rsplit_once('.')
        .map(|(_, extension)| extension)
        .filter(|extension| !extension.is_empty())
}

impl ListStyle {
    /// The look of the file called `name`: its extension's rule, else the
    /// rule for the others. `None`: no rule at all.
    pub fn of_file(&self, name: &str) -> Option<&Look> {
        let rule = |wanted: &str| {
            self.types
                .iter()
                .find(|t| t.extensions.iter().any(|e| e.eq_ignore_ascii_case(wanted)))
        };
        extension(name)
            .and_then(rule)
            .or_else(|| rule(OTHERS))
            .map(|t| &t.look)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Catalog;

    #[test]
    fn the_default_rules_name_what_the_default_catalog_has() {
        let (style, catalog) = (ListStyle::default(), Catalog::default());
        assert_eq!(style.icons, ListIcons::Windows);
        let looks = style.types.iter().map(|t| &t.look).chain([&style.folder]);
        for look in looks {
            if let Some(icon) = look.icon_text() {
                assert!(catalog.icon(icon).is_some(), "{icon}");
            }
            if let Some(color) = look.color_text() {
                assert!(catalog.color(color).is_some(), "{color}");
            }
        }
        let mut all: Vec<&String> = style.types.iter().flat_map(|t| &t.extensions).collect();
        let count = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), count, "no extension in two rules");
    }

    #[test]
    fn a_file_takes_its_extensions_rule_else_the_others() {
        let style = ListStyle::default();
        let icon = |name| style.of_file(name).and_then(Look::icon_text);
        assert_eq!(icon("Main.RS"), Some("code"));
        assert_eq!(icon("a.tar.gz"), Some("package"), "the last part");
        assert_eq!(icon(".toml"), Some("code"), "all extension");
        for other in ["rs", "notes.", "a.unknown", ""] {
            assert_eq!(style.of_file(other), style.of_file("*.nothing"), "{other}");
        }
        assert_eq!(icon("rs"), Some("document"));
    }

    #[test]
    fn without_a_rule_for_the_others_a_file_has_none() {
        let mut style = ListStyle::default();
        style.types.retain(|t| t.extensions != [OTHERS]);
        assert!(style.of_file("a.unknown").is_none());
        assert!(style.of_file("a.zip").is_some());
    }
}
