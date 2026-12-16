//! The colours of a page, after GitHub's Markdown style, light and dark.
//! Layouts keep colours in their items, so a new theme lays the page out
//! again ([`crate::Doc::set_theme`]).

use y_core::paint::Rgba;
use y_text::lexer::Kind;

/// The five kinds of GitHub alert (`> [!NOTE]`...), in that order.
pub const ALERTS: usize = 5;

/// Every colour a page is drawn with. All are opaque: GDI text has no alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// The page.
    pub bg: Rgba,
    /// Body text.
    pub text: Rgba,
    /// Quotes, level-six headings, footnotes, placeholders.
    pub muted: Rgba,
    /// Links and ticked task boxes.
    pub link: Rgba,
    /// Borders of tables, quote bars, frames.
    pub border: Rgba,
    /// The line under a level-one or level-two heading, and a rule.
    pub rule: Rgba,
    /// Behind a code block, a table's header and every other row.
    pub block_bg: Rgba,
    /// Behind inline code and keys.
    pub code_bg: Rgba,
    /// Behind selected text.
    pub selection: Rgba,
    /// The scrollbar's thumb.
    pub thumb: Rgba,
    /// Code: comments, strings, numbers, keywords.
    pub syntax: [Rgba; 4],
    /// Note, tip, important, warning, caution.
    pub alert: [Rgba; ALERTS],
}

impl Theme {
    /// GitHub's light colours.
    pub const fn light() -> Self {
        Self {
            bg: Rgba::rgb(0xFF_FFFF),
            text: Rgba::rgb(0x1F_2328),
            muted: Rgba::rgb(0x59_636E),
            link: Rgba::rgb(0x09_69DA),
            border: Rgba::rgb(0xD1_D9E0),
            rule: Rgba::rgb(0xD8_DEE4),
            block_bg: Rgba::rgb(0xF6_F8FA),
            code_bg: Rgba::rgb(0xEF_F1F3),
            selection: Rgba::rgb(0xB6_D7FF),
            thumb: Rgba(0x80, 0x80, 0x80, 0x70),
            syntax: [
                Rgba::rgb(0x59_636E),
                Rgba::rgb(0x0A_3069),
                Rgba::rgb(0x05_50AE),
                Rgba::rgb(0xCF_222E),
            ],
            alert: [
                Rgba::rgb(0x09_69DA),
                Rgba::rgb(0x1A_7F37),
                Rgba::rgb(0x82_50DF),
                Rgba::rgb(0x9A_6700),
                Rgba::rgb(0xCF_222E),
            ],
        }
    }

    /// GitHub's dark colours.
    pub const fn dark() -> Self {
        Self {
            bg: Rgba::rgb(0x0D_1117),
            text: Rgba::rgb(0xF0_F6FC),
            muted: Rgba::rgb(0x91_98A1),
            link: Rgba::rgb(0x44_93F8),
            border: Rgba::rgb(0x3D_444D),
            rule: Rgba::rgb(0x2F_353D),
            block_bg: Rgba::rgb(0x15_1B23),
            code_bg: Rgba::rgb(0x26_2C36),
            selection: Rgba::rgb(0x26_4F78),
            thumb: Rgba(0x90, 0x90, 0x90, 0x70),
            syntax: [
                Rgba::rgb(0x91_98A1),
                Rgba::rgb(0xA5_D6FF),
                Rgba::rgb(0x79_C0FF),
                Rgba::rgb(0xFF_7B72),
            ],
            alert: [
                Rgba::rgb(0x44_93F8),
                Rgba::rgb(0x3F_B950),
                Rgba::rgb(0xAB_7DF8),
                Rgba::rgb(0xD2_9922),
                Rgba::rgb(0xF8_5149),
            ],
        }
    }

    /// The colour of a run of code.
    pub(crate) fn code_color(&self, kind: Kind) -> Rgba {
        self.syntax[match kind {
            Kind::Comment => 0,
            // No Markdown inside a fence: these three are not met.
            Kind::Str | Kind::Code => 1,
            Kind::Number => 2,
            Kind::Keyword | Kind::Heading | Kind::Link => 3,
            Kind::Strong | Kind::Emphasis | Kind::StrongEmphasis => 3,
        }]
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}
