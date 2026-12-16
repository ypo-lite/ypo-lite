use std::os::windows::fs::{MetadataExt, OpenOptionsExt};

use super::*;

const HIDDEN: u32 = 2;

fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("y-text-replace-{}-{name}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

fn save(text: &str, target: &Path) {
    let temp = target.with_extension("draft");
    std::fs::write(&temp, text).unwrap();
    put_in_place(&temp, &resolved(target)).unwrap();
    assert!(!temp.exists());
}

#[test]
fn what_was_on_the_file_stays() {
    let folder = folder("kept");
    let file = folder.join("a.txt");
    OpenOptions::new()
        .write(true)
        .create_new(true)
        .attributes(HIDDEN)
        .open(&file)
        .unwrap();
    let stream = folder.join("a.txt:note");
    std::fs::write(&stream, "beside").unwrap();
    let created = std::fs::metadata(&file).unwrap().creation_time();
    std::thread::sleep(std::time::Duration::from_millis(30));

    save("new", &file);

    let now = std::fs::metadata(&file).unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    assert_eq!(std::fs::read_to_string(&stream).unwrap(), "beside");
    assert_eq!(now.file_attributes() & HIDDEN, HIDDEN);
    assert_eq!(now.creation_time(), created);
    std::fs::remove_dir_all(folder).ok();
}

#[test]
fn the_other_names_of_a_file_get_the_text() {
    let folder = folder("names");
    let (file, other) = (folder.join("a.txt"), folder.join("b.txt"));
    std::fs::write(&file, "an old and longer text").unwrap();
    std::fs::hard_link(&file, &other).unwrap();

    save("new", &file);

    assert_eq!(std::fs::read_to_string(&other).unwrap(), "new");
    assert_eq!(names_of(&file).unwrap(), 2);
    std::fs::remove_dir_all(folder).ok();
}

#[test]
fn a_link_stays_a_link() {
    let folder = folder("link");
    let (file, link) = (folder.join("a.txt"), folder.join("link.txt"));
    std::fs::write(&file, "old").unwrap();
    // Making a link needs a right that not every account has.
    if std::os::windows::fs::symlink_file(&file, &link).is_ok() {
        save("new", &link);
        assert!(std::fs::symlink_metadata(&link).unwrap().is_symlink());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    }
    std::fs::remove_dir_all(folder).ok();
}

#[test]
fn a_new_file_is_made() {
    let folder = folder("new");
    let file = folder.join("a.txt");
    save("new", &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "new");
    std::fs::remove_dir_all(folder).ok();
}
