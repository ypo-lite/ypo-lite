use super::*;

fn parse(text: &str) -> (Config, Vec<String>) {
    Config::parse(text).expect("valid XML")
}

fn save() -> Command {
    Command::Save
}

#[test]
fn the_default_file_is_valid_and_says_the_defaults() {
    let (config, warnings) = parse(DEFAULT_TEXT);
    assert_eq!(warnings, Vec::<String>::new());
    assert_eq!(config, Config::default());
}

#[test]
fn settings_are_read() {
    let (config, warnings) = parse(
        r#"<y-dit>
            <editor font="Cascadia Mono" font-size="12" tab-width="2" indent="spaces" colours="false" wrap="true" wrap-indent="left" auto-indent="false" auto-close="true" detect-indent="false"/>
            <preview renderer="gdi" sync-scroll="false"/>
            <show line-numbers="false" whitespace="true" control="true" current-line="false"/>
            <files new-encoding="utf-16le" new-line-ending="lf" read-only-above="64 kb"/>
            <keys><key action="save" keys="F2, Ctrl+Alt+S"/><key action="preview" keys=""/></keys>
        </y-dit>"#,
    );
    assert_eq!(warnings, Vec::<String>::new());
    assert_eq!(config.editor.face.font, "Cascadia Mono");
    assert_eq!(
        (config.editor.face.size, config.editor.tab_width),
        (12.0, 2)
    );
    assert!(config.editor.indent_spaces && !config.editor.colours);
    assert_eq!((config.editor.wrap, config.editor.wrap_indent), (true, WrapIndent::Left));
    assert!(!config.editor.line_numbers);
    assert!(config.editor.show_whitespace && config.editor.show_control && !config.editor.show_eol);
    assert!(!config.editor.auto_indent);
    assert!(config.editor.auto_close && !config.editor.detect_indent && !config.editor.current_line);
    assert_eq!(config.read_only_above, 64 * 1024);
    let format = config.new_format;
    assert_eq!((format.encoding_label(), format.line_ending.label()), ("UTF-16 LE BOM", "LF"));
    assert_eq!(
        (config.renderer, config.sync_scroll),
        (Renderer::Gdi, false)
    );
    let labels: Vec<String> = config.keys.keys_of(save()).map(|k| k.label()).collect();
    assert_eq!(labels, ["F2", "Ctrl+Alt+S"]);
    assert_eq!(config.keys.keys_of(Command::Preview).count(), 0);
}

#[test]
fn what_is_wrong_is_said_and_the_rest_is_read() {
    let (config, warnings) = parse(
        r#"<y-dit>
            <editor tab-width="99" indent="both" size="3"/>
            <keys>
                <key action="fly" keys="F9"/>
                <key action="save" keys="S"/>
                <key action="new" keys="Ctrl+Nope"/>
                <key action="close-tab" keys="Ctrl+P"/>
                <key action="preview" keys="Ctrl+P"/>
            </keys>
            <colours/>
        </y-dit>"#,
    );
    // size, tab-width, indent, fly, S, Ctrl+Nope, the clash, <colours>.
    assert_eq!(warnings.len(), 8, "{warnings:#?}");
    assert_eq!(config.editor.tab_width, 16);
    assert_eq!(
        config.keys.keys_of(save()).next().map(|k| k.label()),
        Some("Ctrl+S".to_string())
    );
    assert_eq!(config.keys.keys_of(Command::Preview).count(), 0);
}

#[test]
fn a_file_that_is_not_xml_is_refused_with_its_line() {
    let error = Config::parse("<y-dit>\n<editor").expect_err("refused");
    assert_eq!(error.line, 2);
}

#[test]
fn faces_by_language_and_the_themes_named() {
    let (mut config, warnings) = parse(
        r##"<y-dit>
            <editor theme="monokai" theme-light="none" line-height="1.2" letter-spacing="1" font-weight="300"/>
            <language name="markdown" font="Cascadia Code" font-size="16"/>
            <language name="Markdown"/>
            <language name="Rust" line-height="9"/>
        </y-dit>"##,
    );
    assert_eq!(warnings.len(), 2, "{warnings:#?}");
    let face = &config.editor.face;
    assert_eq!((face.line_height, face.letter_spacing, face.weight), (1.2, 1.0, 300));
    let markdown = config.editor.fonts[0].over(face);
    assert_eq!((markdown.font.as_str(), markdown.size, markdown.weight), ("Cascadia Code", 16.0, 300));
    assert_eq!(config.load_themes(std::path::Path::new("nowhere")).len(), 1);
    assert!(config.themes[0].is_none() && config.themes[1].is_some());
}
