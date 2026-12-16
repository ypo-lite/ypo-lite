//! A document as its tab knows it, and what the tab shows: a text, or a tab
//! of the host's. What only a text has is asked through [`Document::text`] and
//! its like, which answer nothing for the other.

use std::path::Path;
use std::rc::Rc;

use y_textedit::{TextEdit, TextView};

use super::closing::Closing;
use crate::host::HostTab;
use crate::preview::Page;
use crate::preview::split::Viewing;

/// A tab: what every kind has, and its content.
pub(super) struct Document {
    /// Which it is, whatever its tab's place.
    pub(super) id: usize,
    pub(super) title: String,
    /// Small, first, and not closed until unpinned.
    pub(super) pinned: bool,
    /// A host's own tab (`Ask::OpenTab`): pinned for good, and first.
    pub(super) fixed: bool,
    /// What the tab's tooltip says: the file's path.
    pub(super) path: String,
    pub(super) content: Content,
    /// The fixed tab while it shows a file: what it showed before.
    pub(super) home: Option<Box<Home>>,
}

/// The host's content of the fixed tab, put aside.
pub(super) struct Home {
    pub(super) title: String,
    pub(super) path: String,
    pub(super) tab: Rc<dyn HostTab>,
}

/// What a tab shows.
// Nearly every tab is a text: boxing it would cost each one an allocation.
#[allow(clippy::large_enum_variant)]
pub(super) enum Content {
    Text(TextDoc),
    Host(Rc<dyn HostTab>),
}

/// A text, and how it is looked at.
pub(super) struct TextDoc {
    pub(super) view: TextEdit,
    pub(super) page: Page,
    /// The editor, the preview or both.
    pub(super) viewing: Viewing,
    pub(super) closing: Closing,
}

impl TextDoc {
    pub(super) fn new(view: TextEdit) -> Self {
        Self {
            view,
            page: Page::default(),
            viewing: Viewing::default(),
            closing: Closing::No,
        }
    }
}

impl Document {
    /// Gives back what painting it made, when it goes out of sight: the line's
    /// bitmap, the file's pages, the preview's layouts and pictures.
    pub(super) fn rest(&mut self) {
        if let Content::Text(text) = &mut self.content {
            text.view.rest();
            text.page.release();
        }
    }

    pub(super) fn text(&self) -> Option<&TextDoc> {
        match &self.content {
            Content::Text(text) => Some(text),
            Content::Host(_) => None,
        }
    }

    pub(super) fn text_mut(&mut self) -> Option<&mut TextDoc> {
        match &mut self.content {
            Content::Text(text) => Some(text),
            Content::Host(_) => None,
        }
    }

    pub(super) fn host_tab(&self) -> Option<&Rc<dyn HostTab>> {
        match &self.content {
            Content::Text(_) => None,
            Content::Host(tab) => Some(tab),
        }
    }

    /// The text, windowless.
    pub(super) fn view(&self) -> Option<&TextView> {
        self.text().map(|text| text.view.view())
    }

    pub(super) fn view_mut(&mut self) -> Option<&mut TextView> {
        self.text_mut().map(|text| text.view.view_mut())
    }

    /// The file the tab shows, if it shows one.
    pub(super) fn file(&self) -> Option<&Path> {
        self.view()?.path()
    }

    /// Whether closing the tab would lose something.
    pub(super) fn is_modified(&self) -> bool {
        self.view().is_some_and(TextView::is_modified)
    }

    pub(super) fn is_saving(&self) -> bool {
        self.view().is_some_and(TextView::is_saving)
    }

    pub(super) fn closing(&self) -> Closing {
        self.text().map_or(Closing::No, |text| text.closing)
    }

    pub(super) fn set_closing(&mut self, closing: Closing) {
        if let Some(text) = self.text_mut() {
            text.closing = closing;
        }
    }
}

// These borrow the documents alone, not the whole window: the preview and the
// rest stay free beside the text.

/// The text of tab `index`, if it shows one.
pub(super) fn text_at(documents: &[Document], index: usize) -> Option<&TextDoc> {
    documents.get(index).and_then(Document::text)
}

/// [`text_at`], to change it.
pub(super) fn text_at_mut(documents: &mut [Document], index: usize) -> Option<&mut TextDoc> {
    documents.get_mut(index).and_then(Document::text_mut)
}
