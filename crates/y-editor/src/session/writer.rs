//! One writing of a window's session: the changes' records, the copies of the
//! files they are over, the tabs, then what is no longer used goes. Everything
//! it needs is owned, so that a worker can do it. No window.

use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::PathBuf;

use y_text::save::Stamp;

use super::{COPIED, Session, Store};

/// The unsaved changes of one document.
pub(crate) struct Record {
    pub file: PathBuf,
    pub bytes: Vec<u8>,
    pub copy: Option<Copy>,
}

/// The copy to make of the file the changes are over.
pub(crate) struct Copy {
    pub from: PathBuf,
    pub to: PathBuf,
    /// The size and time it must still have after reading, for a file that
    /// others write too.
    pub unchanged: Option<(u64, u64)>,
}

pub(crate) struct Job {
    pub sessions_file: PathBuf,
    pub folder: PathBuf,
    pub records: Vec<Record>,
    pub used: HashSet<PathBuf>,
    pub last: Session,
    /// The records and copies are written compressed.
    pub compress: bool,
}

impl Job {
    /// # Errors
    ///
    /// A file cannot be read or written; nothing is cleaned then.
    pub(crate) fn run(self) -> io::Result<()> {
        for record in &self.records {
            super::put_backup(&record.file, &record.bytes, self.compress)?;
            if let Some(copy) = &record.copy {
                make(copy, self.compress)?;
            }
        }
        let mut store = Store::load(&self.sessions_file)?;
        store.last = self.last;
        store.save(&self.sessions_file)?;
        super::clean(&self.folder, &self.used);
        Ok(())
    }
}

fn make(copy: &Copy, compress: bool) -> io::Result<()> {
    if copy.to.is_file() || fs::metadata(&copy.from).is_ok_and(|m| m.len() > COPIED) {
        return Ok(());
    }
    // Gone or changed since: there is no copy to make, the record stands.
    let Ok(bytes) = fs::read(&copy.from) else {
        return Ok(());
    };
    if let Some(then) = copy.unchanged {
        let now = Stamp::of(&copy.from).map(Stamp::parts);
        if !now.is_ok_and(|(len, time)| (len, time.unwrap_or(0)) == then) {
            return Ok(());
        }
    }
    super::put_backup(&copy.to, &bytes, compress)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::Tab;

    #[test]
    fn a_job_writes_the_records_and_the_tabs_and_cleans() {
        let root = std::env::temp_dir().join(format!("y-dit-job-{}", std::process::id()));
        let folder = root.join("backup");
        let (old, file) = (folder.join("9.changes"), folder.join("1.changes"));
        crate::session::put(&old, b"old").unwrap();
        let original = root.join("a.txt");
        fs::write(&original, b"text").unwrap();
        let copy = folder.join("1.orig");
        let last = Session {
            tabs: vec![Tab {
                backup: Some(1),
                ..Tab::default()
            }],
            ..Session::default()
        };
        let job = Job {
            sessions_file: root.join("sessions.xml"),
            folder: folder.clone(),
            records: vec![Record {
                file: file.clone(),
                bytes: b"new".to_vec(),
                copy: Some(Copy {
                    from: original,
                    to: copy.clone(),
                    unchanged: None,
                }),
            }],
            used: HashSet::from([file.clone(), copy.clone()]),
            last: last.clone(),
            compress: true,
        };
        job.run().unwrap();
        assert_eq!(fs::read(file).unwrap(), b"new");
        assert_eq!(fs::read(copy).unwrap(), b"text");
        assert!(!old.exists());
        let store = Store::load(&root.join("sessions.xml")).unwrap();
        assert_eq!(store.last, last);
        fs::remove_dir_all(root).ok();
    }
}
