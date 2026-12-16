use std::path::{Path, PathBuf};
use std::time::Duration;

use super::*;

/// A file of this test's own, removed when it ends.
struct Temp(PathBuf);

impl Temp {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("y-textedit-{}-{name}", std::process::id()));
        let _ = std::fs::remove_file(&path);
        Self(path)
    }
}

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

fn finish(view: &mut TextView) -> Result<(), String> {
    for _ in 0..500 {
        if let Some(answer) = view.poll_save() {
            return answer;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!("the save did not end");
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).expect("read")
}

#[test]
fn save_as_gives_a_new_document_its_file() {
    let file = Temp::new("new.rs");
    let mut view = TextView::empty();
    view.type_text("fn a() {}");
    assert!(view.begin_save().is_err(), "no file yet");
    view.begin_save_as(&file.0).expect("started");
    finish(&mut view).expect("saved");
    assert_eq!(read(&file.0), "fn a() {}");
    assert_eq!(view.path(), Some(file.0.as_path()));
    assert!(!view.is_modified() && view.language().is_code());
}

#[test]
fn a_change_outside_is_noticed_and_reload_takes_it() {
    let file = Temp::new("outside.txt");
    std::fs::write(&file.0, "one\ntwo\n").expect("write");
    let mut view = TextView::open(&file.0).expect("open");
    view.move_doc_end();
    view.type_text("mine");
    assert!(!view.check_disk());
    std::fs::write(&file.0, "one\ntwo\nthree\n").expect("write");
    assert!(view.check_disk());
    assert_eq!(view.outside(), Some(Outside::Changed));
    assert!(view.begin_save().is_err(), "not written over");
    let other = Temp::new("copy.txt");
    assert!(
        view.begin_save_as(&other.0).is_err(),
        "nor spliced elsewhere"
    );
    view.reload().expect("reloaded");
    assert_eq!(view.outside(), None);
    assert!(!view.is_modified());
    assert_eq!(view.buffer_mut().len(), 14);
    std::fs::remove_file(&file.0).expect("remove");
    assert!(view.check_disk());
    assert_eq!(view.outside(), Some(Outside::Deleted));
}

#[test]
fn undo_and_bookmarks_go_on_after_a_save() {
    let path = std::env::temp_dir().join(format!("y-textedit-kept-{}", std::process::id()));
    std::fs::write(&path, "one\ntwo\n").unwrap();
    let mut view = TextView::open(&path).unwrap();
    view.buffer.add_mark(4);
    view.buffer.delete(0, 2);
    view.begin_save().unwrap();
    let answer = loop {
        if let Some(answer) = view.poll_save() {
            break answer;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    };
    assert_eq!(answer, Ok(()));
    assert!(!view.is_modified());
    assert_eq!(view.buffer.marks().collect::<Vec<_>>(), [2]);
    view.buffer.undo();
    assert_eq!(view.buffer.read(0, 99), b"one\ntwo\n");
    assert!(view.is_modified());
    assert_eq!(view.buffer.marks().collect::<Vec<_>>(), [4]);
}
