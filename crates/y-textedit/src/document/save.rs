//! The document and its file: saving it (on a worker, so a big file does not
//! hold the window), reading it again, and noticing that another program
//! changed it.

use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc;

use y_text::buffer::{Buffer, Origin};
use y_text::encoding::{self, Encoding};
use y_text::lineindex::LineIndex;
use y_text::save::{Stamp, write_out};

use super::{Nature, Outside, TextView};

impl TextView {
    /// A save is running.
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Starts writing the text to its file. The text cannot be edited until
    /// [`TextView::poll_save`] says it is done.
    ///
    /// # Errors
    ///
    /// A save is already running, the document has no file, the file changed
    /// on disk since it was read, or the worker could not start; the text
    /// says which.
    pub fn begin_save(&mut self) -> Result<(), String> {
        let Some(path) = self.path.clone() else {
            return Err("This document has no file yet".to_string());
        };
        if self.is_read_only() || self.following {
            return Err("Read-only: not saved".to_string());
        }
        if self.changed_since_read() {
            return Err(
                "The file changed on disk: not saved (reload it, or Save As to write over it)"
                    .to_string(),
            );
        }
        self.start_save(path)
    }

    /// Starts writing the text to `target`, which becomes the document's file
    /// if it succeeds. The caller has asked before an existing file is
    /// written over.
    ///
    /// # Errors
    ///
    /// A save is already running, the text can no longer be put together (the
    /// file it is read from changed on disk), or the worker could not start.
    pub fn begin_save_as(&mut self, target: &Path) -> Result<(), String> {
        // What was followed is the other file's.
        self.following = false;
        self.start_save(target.to_path_buf())
    }

    /// Whether the file is there and is no longer what was read.
    fn changed_since_read(&self) -> bool {
        match (&self.path, self.stamp) {
            (Some(path), Some(then)) => Stamp::of(path).is_ok_and(|now| now != then),
            _ => false,
        }
    }

    fn start_save(&mut self, target: PathBuf) -> Result<(), String> {
        if self.saving.is_some() {
            return Err("Already saving".to_string());
        }
        let content = self.content.clone().or_else(|| self.path.clone());
        let mut plan = self.buffer.save_plan(content.as_deref(), &target);
        // Parts of the text are read from the file itself: if it changed,
        // what is at their offsets is something else.
        if content == self.path
            && self.changed_since_read()
            && plan.pieces.iter().any(|p| p.origin == Origin::File)
        {
            return Err(
                "The file changed on disk: the text cannot be put together any more (reload it)"
                    .to_string(),
            );
        }
        plan.format = self.save_format();
        // Undo goes on after the save: it must not need the file as it is.
        self.buffer.detach_history();
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("y-dit save".into())
            .spawn(move || {
                // The document may have been closed meanwhile: nobody to tell.
                let _ = sender.send(write_out(&plan));
            })
            .map_err(|e| e.to_string())?;
        self.saving = Some(receiver);
        self.save_target = Some(target);
        Ok(())
    }

    /// The end of a save, once, when it has ended: `Ok` if the file now has
    /// the text, the document being then the file as it is.
    pub fn poll_save(&mut self) -> Option<Result<(), String>> {
        let answer = match self.saving.as_ref()?.try_recv() {
            Ok(answer) => answer.map_err(|e| e.to_string()),
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("The save stopped".to_string()),
        };
        self.saving = None;
        let target = self.save_target.take();
        if answer.is_ok() {
            if let Some(target) = target {
                self.path = Some(target);
            }
            // Read as it was just written, whatever its start would suggest.
            // If it cannot be read back, the edited text stays as it is.
            // A binary file saved under another name is still one.
            let encoding = (!self.is_binary()).then_some(self.target.encoding);
            // Breaks of another kind make another text: its history ends.
            let same = self.target.line_ending == self.format.line_ending
                && self.target.mixed == self.format.mixed;
            if let Ok(Some(old)) = self.reread(encoding)
                && same
            {
                self.buffer.carry_history(old);
            }
        }
        Some(answer)
    }

    /// Reads the file again, the edits and their history dropped. The caret
    /// and the top stay where they were by bytes, the caret in its column.
    ///
    /// # Errors
    ///
    /// The document has no file, a save is running, or the file cannot be
    /// read; the document is then as it was.
    pub fn reload(&mut self) -> Result<(), String> {
        if self.saving.is_some() {
            return Err("A save is running".to_string());
        }
        if self.path.is_none() {
            return Err("This document has no file to reload".to_string());
        }
        self.reread(None).map(drop).map_err(|e| e.to_string())
    }

    /// [`TextView::reload`], reading the file in `encoding`: for one the
    /// detection got wrong.
    ///
    /// # Errors
    ///
    /// As [`TextView::reload`].
    pub fn reopen(&mut self, encoding: Encoding) -> Result<(), String> {
        if self.saving.is_some() {
            return Err("A save is running".to_string());
        }
        if self.path.is_none() {
            return Err("This document has no file to reopen".to_string());
        }
        self.reread(Some(encoding))
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The text is the file again, in a new buffer with no history (the one
    /// before is given back), and the lines are counted again.
    pub(super) fn reread(&mut self, encoding: Option<Encoding>) -> io::Result<Option<Buffer>> {
        let Some(path) = self.path.clone() else {
            return Ok(None);
        };
        // Bytes keep their offsets, text its column.
        let column = (!self.shows_bytes()).then(|| self.caret_column());
        let opened = encoding::open_as(&path, encoding)?;
        self.index = Some(LineIndex::start(&opened.content, opened.buffer.len()));
        let old = std::mem::replace(&mut self.buffer, opened.buffer);
        self.content = Some(opened.content);
        self.format = opened.format;
        self.target = opened.format;
        self.nature = Nature::of(opened.binary, encoding.is_some());
        self.stamp = Stamp::of(&path).ok();
        self.outside = None;
        // The new text's revision may be the old one's: it is measured anew.
        self.cache = Default::default();
        self.widest = 0;
        let top = self.top_for(self.top);
        self.set_top(top, 0);
        match column {
            Some(column) if !self.shows_bytes() => self.restore_caret(column),
            _ => {
                self.caret = self.caret.min(self.buffer.len());
                self.anchor = None;
                self.left = 0;
                self.single();
            }
        }
        Ok(Some(old))
    }

    /// Looks at the file: has another program changed or removed it since it
    /// was read? `true` if the answer is not the one of the last look.
    pub fn check_disk(&mut self) -> bool {
        let found = match &self.path {
            // A followed file is meant to change.
            _ if self.saving.is_some() || self.following => return false,
            None => None,
            Some(path) => match Stamp::of(path) {
                Ok(now) => (self.stamp != Some(now)).then_some(Outside::Changed),
                Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Outside::Deleted),
                // Out of reach for the moment: nothing is known.
                Err(_) => return false,
            },
        };
        std::mem::replace(&mut self.outside, found) != found
    }

    /// What the last [`TextView::check_disk`] found.
    pub fn outside(&self) -> Option<Outside> {
        self.outside
    }
}

#[cfg(test)]
mod tests;
