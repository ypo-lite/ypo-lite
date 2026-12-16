//! `<marks>` of `y-plore.xml`: how the file list marks the files cut or copied
//! (own list plan, N1b). One `<mark>` per kind; a ready-made `style`, then the
//! attributes that change it.
//!
//! ```xml
//! <marks>
//!   <mark kind="cut" style="bar" bar="dashed"/>
//!   <mark kind="copy" style="tint" background="blue" opacity="15"/>
//! </marks>
//! ```

use std::sync::Arc;

use y_core::xml::{Element, kept};
pub use y_explorer::list::marks::{Bar, MarkColor, MarkIcon, MarkStyle, MarkStyles, STYLES};

use super::{FILE_NAME, Loaded, warn};

/// A colour as written: `accent`, or a name of `<colors>`.
fn color(value: &str) -> Option<MarkColor> {
    match value.trim() {
        "" | "none" => None,
        "accent" => Some(MarkColor::Accent),
        name => Some(MarkColor::Named(Arc::from(name))),
    }
}

/// Reads `<marks>` into `loaded`.
pub(super) fn read(marks: Element<'_>, loaded: &mut Loaded) {
    for (name, _) in marks.attributes() {
        warn(
            loaded,
            format!("unknown setting \"{name}\" in <marks>"),
            marks.line(),
        );
    }
    let (items, tail) = kept::walk(marks, |element| {
        let line = element.line();
        if element.name() != "mark" {
            warn(
                loaded,
                format!("<{}> is not expected in <marks>, <mark> is", element.name()),
                line,
            );
            return None;
        }
        let cut = match element.attr("kind").map(str::trim) {
            Some("cut") => true,
            Some("copy") => false,
            other => {
                warn(
                    loaded,
                    format!(
                        "a <mark> needs kind=\"cut\" or kind=\"copy\", not {}: it is ignored",
                        other.map_or("nothing".to_string(), |k| format!("\"{k}\""))
                    ),
                    line,
                );
                return None;
            }
        };
        // The style first, wherever it is written; the attributes change it.
        let defaults = MarkStyles::default();
        let mut mark = if cut { defaults.cut } else { defaults.copied };
        if let Some(name) = element.attr("style") {
            match MarkStyle::preset(name.trim(), cut) {
                Some(preset) => mark = preset,
                None => warn(
                    loaded,
                    format!(
                        "style is one of {}, not \"{name}\"",
                        STYLES.map(|s| format!("\"{s}\"")).join(", ")
                    ),
                    line,
                ),
            }
        }
        for (name, value) in element.attributes() {
            mark_attribute(&mut mark, name, value.trim(), line, loaded);
        }
        if cut {
            loaded.settings.marks.cut = mark;
        } else {
            loaded.settings.marks.copied = mark;
        }
        Some((cut, MARK_ATTRS))
    });
    loaded.kept.marks = items;
    loaded.kept.section_mut("marks").tail = tail;
}

/// One attribute of a `<mark>` (at `line`), changing `mark`; `kind` and
/// `style` are read before.
fn mark_attribute(mark: &mut MarkStyle, name: &str, value: &str, line: u32, loaded: &mut Loaded) {
    match name {
        "kind" | "style" => {}
        "bar" => match value {
            "solid" => mark.bar = Bar::Solid,
            "dashed" => mark.bar = Bar::Dashed,
            "dotted" => mark.bar = Bar::Dotted,
            "none" => mark.bar = Bar::None,
            _ => warn(
                loaded,
                format!("bar is \"solid\", \"dashed\", \"dotted\" or \"none\", not \"{value}\""),
                line,
            ),
        },
        "color" => match color(value) {
            Some(color) => mark.color = color,
            None => warn(
                loaded,
                "color needs a colour; bar=\"none\" takes the bar away".to_string(),
                line,
            ),
        },
        "background" => mark.background = color(value),
        "text-color" => mark.text = color(value),
        "opacity" => match value.parse::<u8>() {
            Ok(opacity) if super::MARK_OPACITY.contains(&opacity) => mark.opacity = opacity,
            _ => warn(loaded, format!("opacity is 5 to 60, not \"{value}\""), line),
        },
        "icon" => match value {
            "normal" => mark.icon = MarkIcon::Normal,
            "faded" => mark.icon = MarkIcon::Faded,
            "own" => mark.icon = MarkIcon::Own,
            _ => warn(
                loaded,
                format!("icon is \"normal\", \"faded\" or \"own\", not \"{value}\""),
                line,
            ),
        },
        _ => warn(
            loaded,
            format!("unknown setting \"{name}\" in <mark>"),
            line,
        ),
    }
}

/// What `<mark>` reads: the rest is kept as it is written.
pub(super) const MARK_ATTRS: &[&str] = &[
    "kind",
    "style",
    "bar",
    "color",
    "background",
    "opacity",
    "text-color",
    "icon",
];

/// The colour names `<marks>` uses that `<colors>` does not have: they are
/// drawn in the accent colour. Once the catalog is read.
pub(super) fn check_names(loaded: &mut Loaded) {
    let marks = &loaded.settings.marks;
    let catalog = &loaded.settings.catalog;
    let mut missing: Vec<String> = Vec::new();
    for name in marks.cut.names().chain(marks.copied.names()) {
        let warning = format!(
            "{FILE_NAME}: a <mark> has the colour \"{name}\", which is not in the list of \
             colours: the accent is used"
        );
        if catalog.color(name).is_none() && !missing.contains(&warning) {
            missing.push(warning);
        }
    }
    loaded.warnings.extend(missing);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Settings;

    #[test]
    fn without_marks_a_cut_has_a_dashed_bar_and_a_copy_a_whole_one() {
        let loaded = Settings::parse("<y-plore/>");
        let marks = loaded.settings.marks;
        assert_eq!(marks, MarkStyles::default());
        assert_eq!(marks.cut.bar, Bar::Dashed);
        assert_eq!(marks.copied.bar, Bar::Solid);
        assert_eq!(marks.cut.color, MarkColor::Accent);
        assert!(marks.cut.background.is_none() && marks.cut.text.is_none());
        assert_eq!(marks.cut.icon, MarkIcon::Normal);
    }

    #[test]
    fn a_style_is_taken_then_changed_by_the_attributes_whatever_their_order() {
        let loaded = Settings::parse(
            r##"<y-plore><colors><color name="mint" value="#3EB489"/></colors><marks>
  <mark opacity="35" kind="cut" background="mint" style="tint" bar="dotted"/>
  <mark kind="copy" style="text" text-color="none" icon="own"/>
</marks></y-plore>"##,
        );
        assert!(loaded.warnings.is_empty(), "{:?}", loaded.warnings);
        let cut = &loaded.settings.marks.cut;
        assert_eq!(cut.bar, Bar::Dotted);
        assert_eq!(cut.background, Some(MarkColor::Named("mint".into())));
        assert_eq!(cut.opacity, 35);
        let copied = &loaded.settings.marks.copied;
        assert_eq!(copied.text, None, "taken away");
        assert_eq!(copied.icon, MarkIcon::Own);
        assert_eq!(copied.bar, Bar::None, "text has no bar");
    }

    #[test]
    fn the_ready_made_styles() {
        let explorer = |cut| MarkStyle::preset("explorer", cut).expect("a style");
        assert_eq!(explorer(true).icon, MarkIcon::Faded);
        assert!(explorer(false).is_nothing(), "Explorer shows no copy");
        assert!(
            MarkStyle::preset("none", true)
                .expect("a style")
                .is_nothing()
        );
        assert_eq!(
            MarkStyle::preset("tint", false)
                .expect("a style")
                .background,
            Some(MarkColor::Accent)
        );
        for name in STYLES {
            assert!(MarkStyle::preset(name, true).is_some(), "{name}");
        }
        assert!(MarkStyle::preset("loud", true).is_none());
    }

    #[test]
    fn what_is_wrong_warns_and_the_rest_stays() {
        let loaded = Settings::parse(
            r#"<y-plore><marks size="2">
  <mark kind="paste" bar="solid"/>
  <mark bar="solid"/>
  <mark kind="cut" style="loud" bar="wavy" opacity="90" icon="gone" color="none"
        text-color="mauve" width="3"/>
  <frame/>
</marks></y-plore>"#,
        );
        // <marks>'s attribute; two marks without a right kind; the style, the
        // bar, the opacity, the icon, the colour, the width; the element; the
        // colour name the catalog has not.
        assert_eq!(loaded.warnings.len(), 11, "{:#?}", loaded.warnings);
        let cut = &loaded.settings.marks.cut;
        assert_eq!(cut.bar, Bar::Dashed, "kept");
        assert_eq!(cut.opacity, 20, "kept");
        assert_eq!(cut.text, Some(MarkColor::Named("mauve".into())));
        assert_eq!(loaded.settings.marks.copied, MarkStyles::default().copied);
    }
}
