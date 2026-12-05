use super::*;

const SAMPLE: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<!-- a settings file -->
<y-snap>
	<hotkeys>
		<hotkey key="Win+Space" action="overlay" target="pointed"/>
		<hotkey key='Win+Escape' action='close'/>
	</hotkeys>
	<overlay columns="4" focus-border="yes">
		<action key="M" action="minimize" label="Minimize &amp; hide"/>
	</overlay>
</y-snap>
"#;

#[test]
fn reads_a_settings_file() {
    let document = Document::parse(SAMPLE).expect("valid");
    let root = document.root();
    assert_eq!(root.name(), "y-snap");

    let hotkeys: Vec<_> = root
        .child("hotkeys")
        .expect("present")
        .children_named("hotkey")
        .collect();
    assert_eq!(hotkeys.len(), 2);
    assert_eq!(hotkeys[0].attr("key"), Some("Win+Space"));
    assert_eq!(hotkeys[0].attr("target"), Some("pointed"));
    assert_eq!(hotkeys[1].attr("action"), Some("close"));
    assert_eq!(hotkeys[1].attr("target"), None);

    let overlay = root.child("overlay").expect("present");
    assert_eq!(overlay.attr_u32("columns"), Some(4));
    assert_eq!(overlay.attr_bool("focus-border"), Some(true));

    let action = overlay.child("action").expect("present");
    assert_eq!(action.attr("label"), Some("Minimize & hide"));
}

#[test]
fn reports_the_line_of_the_mistake() {
    let error = Document::parse("<a>\n  <b>\n  <c/>\n</a>").expect_err("mismatched");
    assert_eq!(error.line, 4);
    assert!(error.to_string().starts_with("line 4:"));
}

#[test]
fn keeps_attributes_in_order_for_reporting() {
    let document = Document::parse(r#"<a one="1" two="2"/>"#).expect("valid");
    let names: Vec<_> = document.root().attributes().map(|(name, _)| name).collect();
    assert_eq!(names, ["one", "two"]);
}

#[test]
fn reads_text_comments_and_cdata() {
    let document =
        Document::parse("<a>one <!-- ignored --><![CDATA[& <two>]]> three</a>").expect("valid");
    assert_eq!(document.root().text(), "one & <two> three");
}

#[test]
fn resolves_character_references() {
    let document = Document::parse(r#"<a v="&#65;&#x42;&lt;&gt;&quot;&apos;"/>"#).expect("valid");
    assert_eq!(document.root().attr("v"), Some("AB<>\"'"));
}

#[test]
fn rejects_malformed_documents() {
    for text in [
        "",
        "<a>",
        "<a></b>",
        "<a/><b/>",
        "<a x/>",
        "<a x=1/>",
        r#"<a x="unterminated/>"#,
        "<a>&nope;</a>",
        "<!-- unterminated",
    ] {
        assert!(Document::parse(text).is_err(), "{text:?} should not parse");
    }
}

#[test]
fn refuses_to_recurse_without_end() {
    let deep = "<a>".repeat(MAX_DEPTH + 2);
    let error = Document::parse(&deep).expect_err("too deep");
    assert_eq!(error.message, "elements nested too deeply");
}

fn texts<'a>(comments: impl Iterator<Item = Comment<'a>>) -> Vec<&'a str> {
    comments.map(|comment| comment.text()).collect()
}

#[test]
fn keeps_comments_around_the_root() {
    let document = Document::parse(
        "<?xml version=\"1.0\"?>\n<!-- one -->\n\n<!-- two -->\n<a/>\n<!-- after -->",
    )
    .expect("valid");
    assert_eq!(texts(document.prolog_comments()), ["one", "two"]);
    assert_eq!(texts(document.epilog_comments()), ["after"]);

    let blanks: Vec<_> = document
        .prolog_comments()
        .map(|c| c.blank_before())
        .collect();
    assert_eq!(blanks, [false, true]);
    assert!(!document.root().blank_before());
    assert_eq!(document.root().name(), "a");
}

#[test]
fn a_comment_stays_out_of_the_element_view() {
    let document = Document::parse("<a><!-- x --><b/><!-- y --><c/></a>").expect("valid");
    let names: Vec<_> = document.root().children().map(|e| e.name()).collect();
    assert_eq!(names, ["b", "c"]);
    assert_eq!(document.root().children_with_comments().count(), 4);
}

#[test]
fn keeps_comments_between_children_in_order() {
    let document =
        Document::parse("<a>\n\t<!-- first -->\n\t<b/>\n\n\t<!-- second -->\n\t<c/>\n</a>")
            .expect("valid");

    let mut seen = Vec::new();
    for node in document.root().children_with_comments() {
        match node {
            Node::Comment(c) => seen.push(format!("#{} {}", c.text(), c.blank_before())),
            Node::Element(e) => seen.push(format!("{} {}", e.name(), e.blank_before())),
        }
    }
    assert_eq!(seen, ["#first false", "b false", "#second true", "c false"],);
}

#[test]
fn a_comment_can_be_the_only_content() {
    let document = Document::parse("<a>\n\t<!-- only -->\n</a>").expect("valid");
    assert_eq!(document.root().children().count(), 0);
    let Some(Node::Comment(comment)) = document.root().children_with_comments().next() else {
        panic!("expected a comment");
    };
    assert_eq!(comment.text(), "only");
    assert_eq!(comment.line(), 2);
}

#[test]
fn dedents_a_multi_line_comment() {
    let document = Document::parse(
        "<a>\n\t\t<!--\n\t\t\tline one\n\t\t\t  indented\n\n\t\t\tline three\n\t\t-->\n</a>",
    )
    .expect("valid");
    let Some(Node::Comment(comment)) = document.root().children_with_comments().next() else {
        panic!("expected a comment");
    };
    assert_eq!(comment.text(), "line one\n  indented\n\nline three");
}

#[test]
fn a_comment_opened_alone_keeps_the_step_of_its_later_lines() {
    let document =
        Document::parse("<a>\n  <!--\n    title\n      deeper\n      deeper too\n  -->\n</a>")
            .expect("valid");
    let Some(Node::Comment(comment)) = document.root().children_with_comments().next() else {
        panic!("expected a comment");
    };
    assert_eq!(comment.text(), "title\n  deeper\n  deeper too");
    // On one line with its delimiters, the first line does not count.
    let document = Document::parse("<a><!-- title\n      next --></a>").expect("valid");
    let Some(Node::Comment(comment)) = document.root().children_with_comments().next() else {
        panic!("expected a comment");
    };
    assert_eq!(comment.text(), "title\nnext");
}

#[test]
fn writes_what_it_is_told() {
    let mut writer = Writer::new();
    writer.declaration();
    writer.open("a");
    writer.attr("v", "x & <y> \"z\"");
    writer.comment("note");
    writer.open("b");
    writer.empty();
    writer.blank_line();
    writer.blank_line();
    writer.open("c");
    writer.open("d");
    writer.close();
    writer.close();
    writer.close();

    assert_eq!(
        writer.finish(),
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <a v=\"x &amp; &lt;y&gt; &quot;z&quot;\">\n\
         \t<!-- note -->\n\
         \t<b/>\n\
         \n\
         \t<c>\n\
         \t\t<d/>\n\
         \t</c>\n\
         </a>\n"
    );
}

#[test]
fn no_blank_line_right_after_a_start_tag() {
    let mut writer = Writer::new();
    writer.open("a");
    writer.blank_line();
    writer.open("b");
    writer.empty();
    writer.close();
    assert_eq!(
        writer.finish(),
        "<a>
	<b/>
</a>
"
    );
}

#[test]
fn never_writes_a_double_hyphen_in_a_comment() {
    let mut writer = Writer::new();
    writer.open("a");
    writer.comment("a -- b --- c");
    writer.comment("ends with -");
    writer.close();
    let text = writer.finish();

    let document = Document::parse(&text).expect("a well-formed document");
    let Some(Node::Comment(first)) = document.root().children_with_comments().next() else {
        panic!("expected a comment");
    };
    assert_eq!(first.text(), "a - - b - - - c");
}

#[test]
fn indents_a_multi_line_comment_to_its_depth() {
    let mut writer = Writer::new();
    writer.open("a");
    writer.open("b");
    writer.comment("one\n  two\n\nthree");
    writer.close();
    writer.close();
    let text = writer.finish();
    assert_eq!(
        text,
        "<a>\n\t<b>\n\t\t<!--\n\t\t\tone\n\t\t\t  two\n\n\t\t\tthree\n\t\t-->\n\t</b>\n</a>\n"
    );

    let document = Document::parse(&text).expect("valid");
    let Some(Node::Comment(comment)) = document
        .root()
        .child("b")
        .expect("present")
        .children_with_comments()
        .next()
    else {
        panic!("expected a comment");
    };
    assert_eq!(comment.text(), "one\n  two\n\nthree");
}

#[test]
fn parse_write_parse_keeps_elements_and_comments() {
    fn write(element: Element<'_>, writer: &mut Writer) {
        writer.open(element.name());
        for (name, value) in element.attributes() {
            writer.attr(name, value);
        }
        for node in element.children_with_comments() {
            match node {
                Node::Comment(comment) => {
                    if comment.blank_before() {
                        writer.blank_line();
                    }
                    writer.comment(comment.text());
                }
                Node::Element(child) => {
                    if child.blank_before() {
                        writer.blank_line();
                    }
                    write(child, writer);
                }
            }
        }
        writer.close();
    }

    let source = "<!-- head -->\n<a x=\"1 &amp; 2\">\n\t<!-- one -->\n\t<b y=\"&#10;\"/>\n\n\t<g>\n\t\t<!--\n\t\t\tdeep\n\t\t\ttext\n\t\t-->\n\t\t<c/>\n\t</g>\n</a>\n";
    let first = Document::parse(source).expect("valid");

    let mut writer = Writer::new();
    for comment in first.prolog_comments() {
        writer.comment(comment.text());
    }
    write(first.root(), &mut writer);
    let written = writer.finish();

    // Writing is stable: the second pass reproduces the first.
    let second = Document::parse(&written).expect("valid");
    let mut again = Writer::new();
    for comment in second.prolog_comments() {
        again.comment(comment.text());
    }
    write(second.root(), &mut again);
    assert_eq!(again.finish(), written);
    assert_eq!(written, source);
}
