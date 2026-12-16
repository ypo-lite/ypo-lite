//! `<clipboard>`: what the program's own clipboard does. The list itself is
//! `crate::clipboard`.

/// The entries the list may be set to hold.
pub const ENTRIES: std::ops::RangeInclusive<usize> = 1..=500;

/// What happens to text copied in another program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum System {
    /// It stays apart: `paste-system` pastes it.
    #[default]
    Separate,
    /// It becomes the newest entry.
    Import,
    /// It is in the panel's own entry, and nowhere else.
    Panel,
}

/// `<clipboard internal keep entries max-size system/>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Whether the program starts with its own list.
    pub internal: bool,
    /// The list is written to disk and back at the next start.
    pub keep: bool,
    /// How many entries the list holds.
    pub entries: usize,
    /// The bytes of all the entries together.
    pub max_size: u64,
    /// What becomes of Windows' clipboard meanwhile.
    pub system: System,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            internal: false,
            keep: false,
            entries: 50,
            max_size: 16 << 20,
            system: System::Separate,
        }
    }
}
