use super::*;

fn empty() -> SettingsFile {
    crate::tests::ours();
    SettingsFile::parse("<y-dit/>").expect("valid XML").0
}

#[test]
fn what_a_control_reports_when_it_is_first_set_changes_nothing() {
    let mut file = empty();
    let settings = file.settings.clone();
    let face = settings.editor.face.clone();
    let format = settings.new_format;
    let (amount, unit) = split(settings.read_only_above);
    let unchanged = [
        Edit::Restore(settings.restore_session),
        Edit::RecentFiles(settings.recent_files as u32),
        Edit::Encoding((format.encoding, format.bom)),
        Edit::ReadOnlyAbove(Size::Amount(amount)),
        Edit::ReadOnlyAbove(Size::Unit(unit)),
        Edit::PinnedKind(WidthKind::of(settings.pinned.width)),
        Edit::PinnedSize(70),
        Edit::Toolbar(settings.toolbar),
        Edit::Font(face.font.clone()),
        Edit::FontSize(face.size as u32),
        Edit::LineHeight(shown(face.line_height)),
        Edit::Spacing(shown(face.letter_spacing)),
        Edit::Font("  ".to_string()),
    ];
    for edit in unchanged {
        assert!(!apply(&mut file, edit.clone()), "{edit:?}");
    }
    assert_eq!(file.settings, settings);
}

#[test]
fn numbers_stay_in_the_readers_ranges() {
    let mut file = empty();
    assert!(apply(&mut file, Edit::RecentFiles(1000)));
    assert_eq!(file.settings.recent_files, RECENT_FILES_MAX);
    assert!(apply(&mut file, Edit::Entries(0)));
    assert_eq!(file.settings.clipboard.entries, *ENTRIES.start());
    assert!(apply(&mut file, Edit::PinnedSize(1000)));
    assert_eq!(file.settings.pinned.width, PinnedWidth::Share(100));
    assert!(apply(&mut file, Edit::PinnedKind(WidthKind::Pixels)));
    assert!(apply(&mut file, Edit::PinnedSize(1)));
    assert_eq!(file.settings.pinned.width, PinnedWidth::Pixels(44));
    assert!(apply(&mut file, Edit::LineHeight(9.0)));
    assert_eq!(file.settings.editor.face.line_height, 3.0);
}

#[test]
fn a_size_is_a_number_and_the_largest_exact_unit() {
    assert_eq!(split(0), (0, Unit::Mega));
    assert_eq!(split(512), (512, Unit::Bytes));
    assert_eq!(split(1536 << 10), (1536, Unit::Kilo));
    assert_eq!(split(10 << 20), (10, Unit::Mega));
    let mut file = empty();
    assert!(apply(
        &mut file,
        Edit::ReadOnlyAbove(Size::Unit(Unit::Giga))
    ));
    assert_eq!(file.settings.read_only_above, 10 << 30);
    assert!(apply(&mut file, Edit::MaxSize(Size::Amount(u64::MAX))));
    assert_eq!(file.settings.clipboard.max_size, u64::MAX);
}

#[test]
fn a_language_takes_its_comment_along_and_is_listed_once() {
    crate::tests::ours();
    let text = "<y-dit><!-- prose --><language name=\"Markdown\" line-height=\"1.333\"/></y-dit>";
    let mut file = SettingsFile::parse(text).unwrap().0;
    let change = |at, change| Edit::Language(at, change);
    // Looking at a value with more decimals than are shown keeps it.
    assert!(!apply(
        &mut file,
        change(0, LanguageEdit::LineHeight(Some(1.33)))
    ));
    assert!(!apply(&mut file, change(0, LanguageEdit::Size(None))));
    assert!(!apply(
        &mut file,
        change(0, LanguageEdit::Font(Some(" ".into())))
    ));
    assert!(apply(&mut file, Edit::AddLanguage));
    assert_ne!(file.settings.editor.fonts[1].language, Language::MARKDOWN);
    assert!(!apply(
        &mut file,
        change(1, LanguageEdit::Language(Language::MARKDOWN))
    ));
    assert!(apply(&mut file, change(1, LanguageEdit::Size(Some(200.0)))));
    assert_eq!(file.settings.editor.fonts[1].size, Some(72.0));
    assert!(apply(&mut file, Edit::RemoveLanguage(0)));
    assert!(!file.to_xml().contains("prose"));
}
