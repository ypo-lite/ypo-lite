//! Writing: [`Writer`], which puts back what [`Document`](super::Document)
//! reads, comments included.

/// Writes the subset of XML [`Document`](super::Document) reads: tab-indented elements,
/// escaped attributes, and comments.
///
/// ```
/// use y_core::xml::Writer;
///
/// let mut writer = Writer::new();
/// writer.open("config");
/// writer.comment("one binding");
/// writer.open("hotkey");
/// writer.attr("key", "Win+Space");
/// writer.close();
/// writer.close();
/// assert_eq!(
///     writer.finish(),
///     "<config>\n\t<!-- one binding -->\n\t<hotkey key=\"Win+Space\"/>\n</config>\n",
/// );
/// ```
///
/// An element is a start tag that stays open for [`attr`](Writer::attr) until
/// the next thing is written; closing an element that got no content makes it
/// self-closing. Calls that don't fit (an attribute after content, more
/// closes than opens) are bugs in the caller and panic in debug builds.
#[derive(Debug, Default)]
pub struct Writer {
    out: String,
    /// Names of the elements still open.
    open: Vec<String>,
    /// The innermost start tag has not been finished with `>` yet.
    tag_open: bool,
    /// The output ends right after a start tag, so a blank line there would
    /// only push the first child away from its parent.
    fresh: bool,
}

impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    /// `<?xml version="1.0" encoding="utf-8"?>`, for the top of a file.
    pub fn declaration(&mut self) {
        self.out
            .push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    }

    /// Starts an element; set its attributes with [`attr`](Writer::attr).
    pub fn open(&mut self, name: &str) {
        self.finish_tag();
        self.indent(self.open.len());
        self.out.push('<');
        self.out.push_str(name);
        self.open.push(name.to_owned());
        self.tag_open = true;
        self.fresh = false;
    }

    /// Adds an attribute to the element just opened.
    pub fn attr(&mut self, name: &str, value: &str) {
        debug_assert!(self.tag_open, "attribute after the element's content");
        self.out.push(' ');
        self.out.push_str(name);
        self.out.push_str("=\"");
        for character in value.chars() {
            match character {
                '&' => self.out.push_str("&amp;"),
                '<' => self.out.push_str("&lt;"),
                '>' => self.out.push_str("&gt;"),
                '"' => self.out.push_str("&quot;"),
                // Kept as references, so they survive being read back.
                '\n' => self.out.push_str("&#10;"),
                '\r' => self.out.push_str("&#13;"),
                '\t' => self.out.push_str("&#9;"),
                other => self.out.push(other),
            }
        }
        self.out.push('"');
    }

    /// Closes the innermost element: `/>` if it has no content, else its end
    /// tag.
    pub fn close(&mut self) {
        let name = self.open.pop();
        self.fresh = false;
        debug_assert!(name.is_some(), "close without a matching open");
        let Some(name) = name else { return };

        if self.tag_open {
            self.out.push_str("/>\n");
            self.tag_open = false;
        } else {
            self.indent(self.open.len());
            self.out.push_str("</");
            self.out.push_str(&name);
            self.out.push_str(">\n");
        }
    }

    /// An element with no content, closed at once: `open` + `close`.
    pub fn empty(&mut self) {
        debug_assert!(self.tag_open, "empty() after the element's content");
        self.close();
    }

    /// A comment at the current depth.
    ///
    /// `--` isn't allowed inside a comment, so it is written `- -`. A text of
    /// one line stays on one line; a longer one gets the delimiters on lines
    /// of their own and every line indented to the depth.
    pub fn comment(&mut self, text: &str) {
        self.finish_tag();
        self.fresh = false;
        let depth = self.open.len();

        let mut safe = text.replace("\r\n", "\n");
        while safe.contains("--") {
            safe = safe.replace("--", "- -");
        }
        let safe = safe.trim();

        self.indent(depth);
        if safe.contains('\n') {
            self.out.push_str("<!--\n");
            for line in safe.split('\n') {
                let line = line.trim_end();
                if !line.is_empty() {
                    self.indent(depth + 1);
                    self.out.push_str(line);
                }
                self.out.push('\n');
            }
            self.indent(depth);
            self.out.push_str("-->\n");
        } else {
            self.out.push_str("<!-- ");
            self.out.push_str(safe);
            self.out.push_str(" -->\n");
        }
    }

    /// An empty line, unless the output already ends in one, is empty, or
    /// ends right after a start tag (the first child of an element has
    /// nothing to be separated from).
    pub fn blank_line(&mut self) {
        self.finish_tag();
        if !self.fresh && !self.out.is_empty() && !self.out.ends_with("\n\n") {
            self.out.push('\n');
        }
    }

    /// The document written so far.
    pub fn finish(self) -> String {
        debug_assert!(self.open.is_empty(), "unclosed elements: {:?}", self.open);
        self.out
    }

    /// Ends a pending start tag because content follows it.
    fn finish_tag(&mut self) {
        if self.tag_open {
            self.out.push_str(">\n");
            self.tag_open = false;
            self.fresh = true;
        }
    }

    fn indent(&mut self, depth: usize) {
        for _ in 0..depth {
            self.out.push('\t');
        }
    }
}
