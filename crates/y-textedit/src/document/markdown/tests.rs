use super::*;

fn view_with(text: &str) -> TextView {
    let mut view = TextView::empty();
    view.type_pasted(text);
    view.set_language(Language::MARKDOWN);
    view.move_doc_start();
    view.rows(20);
    view
}

fn text(view: &mut TextView) -> String {
    String::from_utf8_lossy(&view.buffer.read(0, 4000)).replace("\r\n", "\n")
}

/// The text with `«` and `»` around the selection, or `^` at the caret.
fn shown(view: &mut TextView) -> String {
    let mut all = String::from_utf8_lossy(&view.buffer.read(0, 4000)).into_owned();
    match view.selection() {
        Some((from, to)) => {
            all.insert(to as usize, '»');
            all.insert(from as usize, '«');
        }
        None => all.insert(view.caret as usize, '^'),
    }
    all.replace("\r\n", "\n")
}

/// `markup` done on `text` with the selection `at` (the caret where both are).
/// Offsets are those of the document, whose breaks are two bytes.
fn done(text: &str, at: (u64, u64), markup: Markup) -> String {
    let mut view = view_with(text);
    view.anchor = (at.0 != at.1).then_some(at.0);
    view.caret = at.1;
    view.markup(markup);
    shown(&mut view)
}

#[test]
fn emphasis_goes_around_and_comes_off() {
    assert_eq!(
        done("a word here", (4, 4), Markup::Bold),
        "a **wo^rd** here"
    );
    assert_eq!(
        done("a **word** here", (6, 6), Markup::Bold),
        "a wo^rd here"
    );
    assert_eq!(
        done("a word here", (2, 7), Markup::Italic),
        "a *«word»* here"
    );
    assert_eq!(done("**x**", (2, 3), Markup::Italic), "***«x»***");
    assert_eq!(done("***x***", (3, 4), Markup::Italic), "**«x»**");
    assert_eq!(done("a `b c` d", (2, 7), Markup::Code), "a «b c» d");
    assert_eq!(done("", (0, 0), Markup::Strike), "~~^~~");
    assert_eq!(done("~~~~", (2, 2), Markup::Strike), "^");
}

#[test]
fn several_lines_are_marked_one_by_one_and_code_is_fenced() {
    assert_eq!(
        done("- a\n\n- b", (0, 10), Markup::Bold),
        "«- **a**\n\n- **b**»"
    );
    assert_eq!(done("a\nb", (0, 4), Markup::Code), "«```\na\nb\n```»");
    assert_eq!(done("```\na\n```", (0, 11), Markup::Code), "«a\n»");
}

#[test]
fn lines_take_marks_and_lose_them() {
    assert_eq!(done("Title", (2, 2), Markup::Heading(2)), "## Ti^tle");
    assert_eq!(done("## Title", (5, 5), Markup::Heading(2)), "Ti^tle");
    assert_eq!(done("## Title", (3, 3), Markup::Heading(3)), "### ^Title");
    assert_eq!(done("# T", (3, 3), Markup::Heading(0)), "T^");
    assert_eq!(
        done("a\nb\n c", (0, 8), Markup::Numbered),
        "«1. a\n2. b\n 1. c»"
    );
    assert_eq!(done("- a\n- b", (0, 8), Markup::Task), "«- [ ] a\n- [ ] b»");
    assert_eq!(done("- a\n- b", (0, 8), Markup::List), "«a\nb»");
    assert_eq!(done("a\n\nb", (0, 6), Markup::Quote), "«> a\n>\n> b»");
    assert_eq!(done("> a", (3, 3), Markup::Quote), "a^");
    assert_eq!(done("", (0, 0), Markup::List), "- ^");
}

#[test]
fn a_link_leaves_the_caret_where_something_is_missing() {
    assert_eq!(done("see docs", (4, 8), Markup::Link), "see [docs](^)");
    assert_eq!(done("http://a.b", (0, 10), Markup::Link), "[^](http://a.b)");
    assert_eq!(done("", (0, 0), Markup::Image), "![^]()");
    assert_eq!(done("a [b](c) d", (4, 4), Markup::Link), "a «b» d");
    let mut view = view_with("");
    view.insert_image(r"img\my cat.png");
    assert_eq!(text(&mut view), "![](<img/my cat.png>)");
}

#[test]
fn a_new_table_starts_apart_with_its_first_title_selected() {
    let expected = "text\n\n|«Column 1»|Column 2|\n|---|---|\n|||";
    assert_eq!(done("text", (1, 1), Markup::Table), expected);
}

#[test]
fn a_table_is_known_and_grown_where_the_caret_is() {
    let mut view = view_with("x\n\n|a|\n|---|\n|1|\n\ny");
    assert!(!view.in_table());
    view.caret = 6;
    assert!(view.in_table());
    assert_eq!(
        view.markup(Markup::Cells(CellEdit::RowBelow)),
        Edited::Changed
    );
    assert_eq!(text(&mut view), "x\n\n|a|\n|---|\n||\n|1|\n\ny");
    view.undo();
    assert_eq!(text(&mut view), "x\n\n|a|\n|---|\n|1|\n\ny");
}

#[test]
fn the_columns_of_a_table_are_lined_up() {
    let source = "a|long title\n:-|-:\n`x|y`|1";
    let mut view = view_with(source);
    view.caret = 2;
    assert_eq!(view.markup(Markup::AlignTable), Edited::Changed);
    assert_eq!(
        text(&mut view),
        "| a     | long title |\n| :---- | ---------: |\n| `x|y` |          1 |"
    );
    assert!(shown(&mut view).starts_with("| a     | ^long"));
    assert_eq!(view.markup(Markup::AlignTable), Edited::Same);
    view.undo();
    assert_eq!(text(&mut view), "a|long title\n:-|-:\n`x|y`|1");
}

#[test]
fn enter_goes_on_with_a_list_and_ends_it_on_an_empty_item() {
    let enter = |start: &str| {
        let mut view = view_with(start);
        view.continue_lists = true;
        view.moving(false, TextView::move_doc_end);
        view.type_break(true);
        text(&mut view)
    };
    assert_eq!(enter("- a"), "- a\n- ");
    assert_eq!(enter("  9. a"), "  9. a\n  10. ");
    assert_eq!(enter("- [x] a"), "- [x] a\n- [ ] ");
    assert_eq!(enter("> a"), "> a\n> ");
    assert_eq!(enter("- a\n- "), "- a\n");
    assert_eq!(enter("# a"), "# a\n");
}

#[test]
fn an_address_pasted_over_words_makes_a_link() {
    let mut view = view_with("see docs");
    view.paste_link = true;
    view.anchor = Some(4);
    view.caret = 8;
    assert!(!view.paste_link("two words"));
    assert!(view.paste_link(" https://a.b\n"));
    assert_eq!(text(&mut view), "see [docs](https://a.b)");
}

#[test]
fn another_kind_of_document_is_left_alone() {
    let mut view = view_with("a");
    view.set_language(Language::PLAIN);
    assert_eq!(view.markup(Markup::Bold), Edited::Same);
}

#[test]
fn bytes_that_are_no_characters_are_left_as_they_are() {
    let mut view = view_with("");
    view.buffer.insert(0, b"caf\xE9 au lait");
    for markup in [Markup::Bold, Markup::List, Markup::Link] {
        (view.anchor, view.caret) = (Some(0), 4);
        view.markup(markup);
        assert!(view.take_refused().is_some(), "{markup:?}");
        assert_eq!(view.buffer.read(0, 100), b"caf\xE9 au lait", "{markup:?}");
    }
}
