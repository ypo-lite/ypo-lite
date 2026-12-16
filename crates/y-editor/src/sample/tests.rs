use super::*;
use crate::config::Settings;

fn pixels(config: &Config, sample: Sample) -> Vec<u8> {
    let png = render_png(config, sample).expect("a picture");
    // For looking at the pictures by eye.
    if let Ok(folder) = std::env::var("Y_DIT_SAMPLES") {
        let name = format!(
            "{}-{}-{:?}.png",
            sample.language.name(),
            sample.dark,
            sample.marks
        );
        std::fs::write(std::path::Path::new(&folder).join(name), &png).unwrap();
    }
    y_core::png::decode_rgba(&png).expect("a PNG").rgba
}

#[test]
fn the_sample_follows_the_side_the_language_and_the_settings() {
    let config = Config::from(Settings::default());
    let dark = Sample {
        language: Language::named("Rust"),
        dark: true,
        width: 520,
        height: 300,
        dpi: 96,
        marks: Marks::None,
    };
    let code = pixels(&config, dark);
    assert_eq!(code.len(), 520 * 300 * 4);
    assert_ne!(
        code,
        pixels(
            &config,
            Sample {
                dark: false,
                ..dark
            }
        )
    );
    let prose = Sample {
        language: Language::MARKDOWN,
        ..dark
    };
    assert_ne!(code, pixels(&config, prose));
    for marks in [Marks::Found, Marks::Selected] {
        assert_ne!(code, pixels(&config, Sample { marks, ..dark }));
    }
    let mut settings = Settings::default();
    settings.editor.line_numbers = false;
    assert_ne!(code, pixels(&Config::from(settings), dark));
    assert!(render_png(&config, Sample { width: 0, ..dark }).is_none());
}
