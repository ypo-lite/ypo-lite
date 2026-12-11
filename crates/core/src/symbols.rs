//! The symbols and colours a user can pick by name for a thing of theirs: a
//! folder of y-plore, a tab of y-dit. One list, so a name means the same in
//! every app.

/// Characters of the icon font (Segoe Fluent Icons; also in Segoe MDL2
/// Assets, which Windows 10 has), by name.
pub const SYMBOLS: [(&str, char); 25] = [
    ("star", '\u{E734}'),
    ("heart", '\u{E006}'),
    ("home", '\u{E80F}'),
    ("work", '\u{E821}'),
    ("code", '\u{E943}'),
    ("music", '\u{E8D6}'),
    ("photo", '\u{E91B}'),
    ("video", '\u{E714}'),
    ("game", '\u{E7FC}'),
    ("book", '\u{E8F1}'),
    ("mail", '\u{E715}'),
    ("calendar", '\u{E787}'),
    ("camera", '\u{E722}'),
    ("cloud", '\u{E753}'),
    ("globe", '\u{E774}'),
    ("lock", '\u{E72E}'),
    ("shop", '\u{E719}'),
    ("settings", '\u{E713}'),
    ("flag", '\u{E7C1}'),
    ("tag", '\u{E8EC}'),
    ("package", '\u{E7B8}'),
    ("download", '\u{E896}'),
    ("document", '\u{E8A5}'),
    ("history", '\u{E81C}'),
    ("app", '\u{ECAA}'),
];

/// Colours by name, as 0xRRGGBB for a light theme and for a dark one.
pub const COLORS: [(&str, u32, u32); 8] = [
    ("red", 0xC42B1C, 0xFF7B72),
    ("orange", 0xC75B12, 0xFFA657),
    ("yellow", 0x9A6700, 0xE3B341),
    ("green", 0x107C10, 0x6CCB5F),
    ("teal", 0x00727A, 0x4DD0D6),
    ("blue", 0x0F6CBD, 0x60CDFF),
    ("purple", 0x6B4FBB, 0xB4A0FF),
    ("pink", 0xBF2F7A, 0xFF8CC6),
];
