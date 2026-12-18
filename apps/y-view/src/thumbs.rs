//! The thumbnails held: those on screen and a few around them, whatever the
//! size of the folder.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use crate::decode::{Picture, Reply, Request, Setting};

#[derive(Default)]
pub struct Thumbs {
    setting: Option<Setting>,
    wanted: HashSet<PathBuf>,
    /// None for a file that cannot be shown.
    held: HashMap<PathBuf, Option<Picture>>,
}

impl Thumbs {
    /// Says which are wanted, the most needed first; gives what has to be
    /// decoded.
    pub fn want(&mut self, files: Vec<PathBuf>, setting: Setting) -> Vec<Request> {
        if self.setting != Some(setting) {
            self.held.clear();
            self.setting = Some(setting);
        }
        self.wanted = files.iter().cloned().collect();
        let wanted = &self.wanted;
        self.held.retain(|file, _| wanted.contains(file));
        files
            .into_iter()
            .filter(|file| !self.held.contains_key(file))
            .map(|file| Request {
                file,
                setting,
                urgent: false,
            })
            .collect()
    }

    /// Takes a reply; true if it is one still wanted.
    pub fn receive(&mut self, reply: Reply) -> bool {
        let Reply { request, result } = reply;
        let wanted = self.setting == Some(request.setting) && self.wanted.contains(&request.file);
        if wanted {
            self.held.insert(request.file, result.ok());
        }
        wanted
    }

    pub fn get(&self, file: &Path) -> Option<&Picture> {
        self.held.get(file)?.as_ref()
    }

    /// Lets go of what was read from `file`, which has been written since.
    pub fn forget(&mut self, file: &Path) {
        self.held.remove(file);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backdrop::Backdrop;
    use crate::decode::Depth;
    use crate::orientation::Orientation;

    const SETTING: Setting = Setting {
        room: (80, 80),
        backdrop: Backdrop::Plain(0),
        depth: Depth::Bits24,
        turn: Orientation::UPRIGHT,
        part: None,
    };

    fn files(names: &[&str]) -> Vec<PathBuf> {
        names.iter().map(PathBuf::from).collect()
    }

    fn failed(request: &Request) -> Reply {
        Reply {
            request: request.clone(),
            result: Err("no".into()),
        }
    }

    #[test]
    fn only_what_is_wanted_is_asked_and_kept() {
        let mut thumbs = Thumbs::default();
        let asked = thumbs.want(files(&["a", "b"]), SETTING);
        assert_eq!(asked.len(), 2);
        assert!(thumbs.receive(failed(&asked[0])));
        // A file that failed is not asked again.
        assert_eq!(thumbs.want(files(&["a", "c"]), SETTING).len(), 1);
        assert!(!thumbs.receive(failed(&asked[1])), "b has scrolled away");
        thumbs.forget(Path::new("a"));
        assert_eq!(thumbs.want(files(&["a"]), SETTING).len(), 1);
    }
}
