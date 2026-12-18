//! What is decoded and kept: the picture to be seen and its neighbours, for
//! the window as it is now. Anything else is let go at once.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use crate::decode::{Picture, Reply, Request, Setting};

struct Kept {
    file: PathBuf,
    setting: Setting,
    result: Result<Rc<Picture>, String>,
}

impl Kept {
    fn answers(&self, (file, setting): &(PathBuf, Setting)) -> bool {
        self.file == *file && self.setting == *setting
    }
}

#[derive(Default)]
pub struct Ahead {
    /// The one to be seen first, each with what it is wanted for.
    wanted: Vec<(PathBuf, Setting)>,
    kept: Vec<Kept>,
    /// The picture on screen. The last one stays while the next is read.
    pub picture: Option<Rc<Picture>>,
    /// Why the file to be seen is not.
    pub error: Option<String>,
}

impl Ahead {
    /// Says what is wanted now; gives what has to be decoded.
    pub fn want(&mut self, wanted: Vec<(PathBuf, Setting)>) -> Vec<Request> {
        self.kept
            .retain(|kept| wanted.iter().any(|want| kept.answers(want)));
        self.wanted = wanted;
        self.error = None;
        if self.wanted.is_empty() {
            self.picture = None;
        }
        self.show();
        let kept = &self.kept;
        self.wanted
            .iter()
            .enumerate()
            .filter(|(_, want)| !kept.iter().any(|kept| kept.answers(want)))
            .map(|(at, (file, setting))| Request {
                file: file.clone(),
                setting: *setting,
                urgent: at == 0,
            })
            .collect()
    }

    /// Lets go of what was read from `file`, which has been written since.
    pub fn forget(&mut self, file: &Path) {
        self.kept.retain(|kept| kept.file != file);
    }

    /// What is held of `file` for `setting`.
    pub fn held(&self, file: &Path, setting: Setting) -> Option<&Picture> {
        let kept = self
            .kept
            .iter()
            .find(|kept| kept.file == file && kept.setting == setting)?;
        kept.result.as_deref().ok()
    }

    /// Takes a reply; true if what is on screen changed.
    pub fn receive(&mut self, reply: Reply) -> bool {
        let Reply { request, result } = reply;
        let result = result.map(Rc::new);
        let want = (request.file, request.setting);
        if self.wanted.contains(&want) {
            let seen = self.wanted.first() == Some(&want);
            self.kept.retain(|kept| !kept.answers(&want));
            self.kept.push(Kept {
                file: want.0,
                setting: want.1,
                result,
            });
            if seen {
                self.show();
            }
            return seen;
        }
        // Overtaken. While a key is held, it is still shown in passing, until
        // the one wanted now is there.
        let waiting = self
            .wanted
            .first()
            .is_some_and(|seen| !self.kept.iter().any(|kept| kept.answers(seen)));
        match result {
            Ok(picture) if request.urgent && waiting => {
                self.picture = Some(picture);
                true
            }
            _ => false,
        }
    }

    fn show(&mut self) {
        let seen = self.wanted.first();
        let Some(kept) = seen.and_then(|seen| self.kept.iter().find(|k| k.answers(seen))) else {
            return;
        };
        match &kept.result {
            Ok(picture) => {
                self.picture = Some(picture.clone());
                self.error = None;
            }
            Err(error) => {
                self.picture = None;
                self.error = Some(error.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
