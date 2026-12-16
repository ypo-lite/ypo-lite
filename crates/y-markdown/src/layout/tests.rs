use super::*;

/// Every character is half its size wide.
struct Fixed;

impl Measure for Fixed {
    fn text_width(&mut self, text: &str, _font: Font, size: f32) -> f32 {
        text.chars().count() as f32 * size * 0.5
    }
}

struct NoPictures;

impl Pictures for NoPictures {
    fn picture_size(&mut self, src: &str) -> Option<(u32, u32)> {
        (src == "here.png").then_some((2000, 1000))
    }
}

fn lay_at(text: &str, width: f32) -> Layout {
    let theme = Theme::light();
    build(
        &mut Fixed,
        &mut NoPictures,
        text,
        Page {
            theme: &theme,
            width,
            scale: 1.0,
            height: 0.0,
        },
    )
}

fn lay(text: &str) -> Layout {
    lay_at(text, 600.0)
}

fn runs(layout: &Layout) -> Vec<&TextRun> {
    layout
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Text(run) => Some(run),
            _ => None,
        })
        .collect()
}

fn run<'a>(layout: &'a Layout, text: &str) -> &'a TextRun {
    runs(layout)
        .into_iter()
        .find(|r| r.text == text)
        .unwrap_or_else(|| panic!("no run {text:?}"))
}

fn texts(layout: &Layout) -> Vec<&str> {
    runs(layout).into_iter().map(|r| r.text.as_str()).collect()
}

/// The source bytes the first piece of a run stands for.
fn source_of<'a>(text: &'a str, run: &TextRun) -> &'a str {
    let first = run.map.first().unwrap();
    let last = run.map.last().unwrap();
    &text[first.src as usize..(last.src + last.len) as usize]
}

#[test]
fn every_run_knows_its_source() {
    let text = "# Title\n\nsome **bold** and `code` here\n";
    let layout = lay(text);
    for shown in ["Title", "some", "bold", "and", "code", "here"] {
        assert_eq!(source_of(text, run(&layout, shown)), shown);
    }
}

#[test]
fn an_entity_stands_for_the_whole_of_what_wrote_it() {
    let text = "a &amp; b\n";
    let layout = lay(text);
    let all: String = texts(&layout).concat();
    assert_eq!(all, "a & b");
}

#[test]
fn a_bare_address_is_a_link_without_the_full_stop() {
    let layout = lay("see (https://example.com/a). and www.example.org\n");
    assert_eq!(
        layout.links,
        ["https://example.com/a", "https://www.example.org"]
    );
    assert!(run(&layout, "https://example.com/a").link.is_some());
}

#[test]
fn an_alert_has_its_title_and_not_its_mark() {
    let layout = lay("> [!WARNING]\n> Be careful.\n");
    assert!(texts(&layout).contains(&"Warning"));
    assert!(!texts(&layout).iter().any(|t| t.contains("[!")));
}

#[test]
fn table_columns_follow_their_alignment() {
    let layout = lay("| aaaaaaaaaa | bbbbbbbbbb |\n|:--|--:|\n| x | y |\n");
    let (head_left, head_right) = (run(&layout, "aaaaaaaaaa"), run(&layout, "bbbbbbbbbb"));
    let (left, right) = (run(&layout, "x"), run(&layout, "y"));
    assert_eq!(left.x, head_left.x);
    assert!(right.x > head_right.x, "pushed to the right edge");
    assert_eq!(left.join, Join::Line);
    assert_eq!(right.join, Join::Cell);
}

#[test]
fn a_known_language_is_coloured_and_keeps_its_places() {
    let theme = Theme::light();
    let text = "```rust\n\tlet a = 1; // one\n\nx\n```\n";
    let layout = lay(text);
    assert_eq!(run(&layout, "let").color, theme.syntax[3]);
    assert_eq!(run(&layout, "// one").color, theme.syntax[0]);
    assert_eq!(source_of(text, run(&layout, "let")), "let");
    assert!(
        runs(&layout).iter().any(|r| r.text.is_empty()),
        "the empty line"
    );
    assert_eq!(run(&layout, "x").join, Join::Line);
}

#[test]
fn a_long_code_line_wraps() {
    let layout = lay_at(&format!("```\n{}\n```\n", "a".repeat(100)), 300.0);
    let lines = runs(&layout);
    assert!(lines.len() > 1);
    assert_eq!(lines.iter().map(|r| r.text.len()).sum::<usize>(), 100);
    assert!(
        lines[1..].iter().all(|r| r.join == Join::Glue),
        "one line when copied"
    );
}

#[test]
fn html_tags_are_understood_or_hidden() {
    let layout = lay("Press <kbd>Ctrl</kbd>+<kbd>C</kbd><!-- not shown --> <span>now</span>.\n");
    assert_eq!(texts(&layout).concat(), "PressCtrl+Cnow.");
    assert_eq!(run(&layout, "Ctrl").font, Font::Mono);
}

#[test]
fn an_html_block_can_centre_and_hold_a_picture() {
    let layout =
        lay("<p align=\"center\">\n  <img src=\"here.png\" width=\"100\" alt=\"logo\">\n</p>\n");
    let picture = layout.items.iter().find_map(|item| match item {
        Item::Picture { x, w, h, .. } => Some((*x, *w, *h)),
        _ => None,
    });
    assert_eq!(picture, Some((250.0, 100.0, 50.0)));
}

#[test]
fn a_picture_is_no_wider_than_the_column_and_a_missing_one_shows_its_name() {
    let layout = lay("![big](here.png)\n\n![the alt](gone.png)\n");
    assert!(
        layout
            .items
            .iter()
            .any(|i| matches!(i, Item::Picture { w, .. } if *w == 600.0))
    );
    assert!(texts(&layout).contains(&"the alt"));
}

#[test]
fn a_picture_asked_huge_is_held_to_a_height_that_can_be_decoded() {
    let layout = lay("<img src=\"here.png\" width=\"100\" height=\"100000000\">\n");
    assert!(
        layout
            .items
            .iter()
            .any(|i| matches!(i, Item::Picture { h, .. } if *h <= 4096.0))
    );
}

/// The pictures of `text` in a column 600 wide and a view `height` high, where
/// `here.png` is 2000 by 1000.
fn pictures_in(text: &str, height: f32) -> Vec<(f32, f32, f32)> {
    let theme = Theme::light();
    let page = Page {
        theme: &theme,
        width: 600.0,
        scale: 1.0,
        height,
    };
    let layout = build(&mut Fixed, &mut NoPictures, text, page);
    let pictures = layout.items.iter().filter_map(|i| match i {
        Item::Picture { x, w, h, .. } => Some((*x, *w, *h)),
        _ => None,
    });
    pictures.collect()
}

#[test]
fn a_picture_is_shrunk_to_the_column_and_to_the_view() {
    let text = "![a](here.png)\n";
    assert_eq!(pictures_in(text, 0.0), [(0.0, 600.0, 300.0)]);
    assert_eq!(pictures_in(text, 200.0), [(0.0, 336.0, 168.0)]);
    // A view smaller than any picture still shows one.
    assert_eq!(pictures_in(text, 40.0), [(0.0, 240.0, 120.0)]);
}

#[test]
fn pictures_in_a_table_stay_inside_it() {
    let text = "| a | b |\n|---|---|\n| ![a](here.png) | ![b](here.png) |\n";
    let pictures = pictures_in(text, 0.0);
    assert_eq!(pictures.len(), 2);
    assert!(
        pictures.iter().all(|(x, w, _)| x + w <= 600.0),
        "{pictures:?}"
    );
}

#[test]
fn details_are_open_and_comments_hidden() {
    let layout =
        lay("<details>\n<summary>More</summary>\n\nHidden text.\n\n</details>\n\n<!-- x -->\n");
    let all = texts(&layout).join(" ");
    assert!(all.contains("More") && all.contains("Hidden text."));
    assert!(!all.contains('<'));
}

#[test]
fn marked_elements_are_kept_for_copying() {
    let text = "a **bold** [link](u) `c`\n";
    let layout = lay(text);
    let spans: Vec<(&str, &str)> = layout
        .spans
        .iter()
        .map(|s| {
            let of = |r: &std::ops::Range<u32>| &text[r.start as usize..r.end as usize];
            (of(&s.outer), of(&s.inner))
        })
        .collect();
    assert_eq!(
        spans,
        [("**bold**", "bold"), ("[link](u)", "link"), ("`c`", "c")]
    );
}

#[test]
fn html_attributes_are_read() {
    let parts = html::parts("<a href='x y' download>t</a> 1 < 2");
    assert_eq!(parts.len(), 4);
    assert_eq!(
        html::unescape("&lt;a&gt; &#x41; &nope; &"),
        "<a> A &nope; &"
    );
}
