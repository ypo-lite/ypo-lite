//! Saving a document: on a worker, so a big file does not hold the window.

use std::sync::mpsc;

use y_dit::buffer::Buffer;
use y_dit::lineindex::LineIndex;
use y_dit::save::{Stamp, write_out};

use super::TextView;

impl TextView {
    pub fn is_saving(&self) -> bool {
        self.saving.is_some()
    }

    /// Starts writing the text to its file. The text cannot be edited until
    /// [`TextView::poll_save`] says it is done.
    pub fn begin_save(&mut self) -> Result<(), String> {
        if self.saving.is_some() {
            return Err("Already saving".to_string());
        }
        let Some(path) = self.path.clone() else {
            return Err("This document has no file yet (Save As comes later)".to_string());
        };
        if let (Some(then), Ok(now)) = (self.stamp, Stamp::of(&path))
            && then != now
        {
            return Err("The file changed on disk since it was read: not saved".to_string());
        }
        let plan = self.buffer.save_plan(Some(&path), &path);
        let (sender, receiver) = mpsc::channel();
        std::thread::Builder::new()
            .name("y-dit save".into())
            .spawn(move || {
                let _ = sender.send(write_out(&plan));
            })
            .map_err(|e| e.to_string())?;
        self.saving = Some(receiver);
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
        if answer.is_ok() {
            self.reread();
        }
        Some(answer)
    }

    /// The file was written: the text is the file again (the history of
    /// edits ends here), the lines are counted again.
    fn reread(&mut self) {
        let Some(path) = self.path.clone() else {
            return;
        };
        let Ok(buffer) = Buffer::open(&path) else {
            return;
        };
        self.index = Some(LineIndex::start(&path, buffer.len()));
        self.buffer = buffer;
        self.stamp = Stamp::of(&path).ok();
        self.caret = self.caret.min(self.buffer.len());
        self.top = self.buffer.line_start(self.top.min(self.buffer.len()));
    }
}
