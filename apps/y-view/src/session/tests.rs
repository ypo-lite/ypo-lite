use super::*;

fn folders(name: &str) -> Folders {
    let root = std::env::temp_dir().join(format!("y-view-session-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    Folders::at(root)
}

/// A pasted picture and its tab.
fn pasted_tab(folders: &Folders, name: &str) -> (Page, Held) {
    let held = pasted::create(&folders.pictures()).expect("made");
    fs::write(held.path(), name).expect("written");
    let page = Page {
        place: Place::Unsaved {
            file: held.path().to_path_buf(),
            name: name.to_string(),
        },
        ..Page::default()
    };
    (page, held)
}

fn file_tab(name: &str) -> Page {
    Page::of(Path::new(r"C:\nowhere").join(name))
}

fn titles(restored: &Restored) -> Vec<String> {
    restored.tabs.iter().map(|(page, _)| page.title()).collect()
}

/// A keeper's window with two files and one unsaved picture, closed.
fn saved(folders: &Folders) -> Held {
    let (unsaved, held) = pasted_tab(folders, "Pasted.png");
    let pages = [file_tab("a.jpg"), unsaved, file_tab("b.jpg")];
    let mut first = Keeper::start(folders.clone(), true, None).keeper;
    assert!(first.owns());
    first.write(&pages, 2).expect("written");
    held
}

#[test]
fn what_was_written_comes_back_to_the_next_window_only() {
    let folders = folders("back");
    drop(saved(&folders));
    let next = Keeper::start(folders.clone(), true, None);
    assert_eq!(titles(&next), ["a.jpg", "Pasted.png", "b.jpg"]);
    assert_eq!(next.active, 2);
    assert!(next.tabs[1].1.is_some(), "its file is held");
    // A second window while the first lives has nothing.
    let other = Keeper::start(folders.clone(), true, None);
    assert!(!other.keeper.owns() && other.tabs.is_empty());
    drop((next, other));
    fs::remove_dir_all(folders.root).expect("removed");
}

#[test]
fn a_start_with_a_file_takes_what_the_setting_says() {
    let folders = folders("file");
    drop(saved(&folders));
    let alone = Keeper::start(folders.clone(), true, Some(FileStart::File));
    assert!(!alone.keeper.owns() && alone.tabs.is_empty());

    let mut some = Keeper::start(folders.clone(), true, Some(FileStart::Unsaved));
    assert_eq!(titles(&some), ["Pasted.png"]);
    // The others are written back with what the window shows.
    let shown = [some.tabs[0].0.clone(), file_tab("c.jpg")];
    some.keeper.write(&shown, 1).expect("written");
    drop(some);

    let all = Keeper::start(folders.clone(), true, Some(FileStart::Everything));
    assert_eq!(titles(&all), ["a.jpg", "b.jpg", "Pasted.png", "c.jpg"]);
    assert_eq!(all.active, 3);
    drop(all);
    let bare = Keeper::start(folders.clone(), false, None);
    assert_eq!(titles(&bare), ["Pasted.png"], "only unsaved without it");
    drop(bare);
    fs::remove_dir_all(folders.root).expect("removed");
}

#[test]
fn a_window_gone_without_closing_leaves_its_pictures_to_the_session() {
    let folders = folders("gone");
    let mut first = Keeper::start(folders.clone(), true, None);
    let mut second = Keeper::other(folders.clone());
    let (unsaved, held) = pasted_tab(&folders, "Pasted.png");
    let pages = [file_tab("seen.jpg"), unsaved];
    second.write(&pages, 0).expect("written");
    first
        .keeper
        .write(&[file_tab("a.jpg")], 0)
        .expect("written");
    drop((first, second, held));

    let next = Keeper::start(folders.clone(), true, None);
    assert_eq!(titles(&next), ["a.jpg", "Pasted.png"]);
    drop(next);
    let again = Keeper::start(folders.clone(), true, None);
    assert_eq!(titles(&again), ["a.jpg", "Pasted.png"], "taken in once");
    drop(again);
    fs::remove_dir_all(folders.root).expect("removed");
}

#[test]
fn a_sweep_leaves_what_a_window_holds_or_a_session_names() {
    let folders = folders("sweep");
    let kept = saved(&folders);
    let named = kept.path().to_path_buf();
    drop(kept);
    let (_, open) = pasted_tab(&folders, "open");
    let (_, left) = pasted_tab(&folders, "left");
    let left_file = left.path().to_path_buf();
    drop(left);
    folders.sweep();
    assert!(named.exists() && open.path().exists() && !left_file.exists());

    // Nothing goes while a session cannot be read.
    fs::write(folders.session().join(FILE), "damaged").expect("written");
    folders.sweep();
    assert!(named.exists());
    let damaged = Keeper::start(folders.clone(), true, None);
    assert!(!damaged.keeper.owns() && damaged.warning.is_some());
    fs::remove_dir_all(folders.root).expect("removed");
}

#[test]
fn a_change_of_tabs_is_noted_and_a_change_of_picture_is_not() {
    let folders = folders("noted");
    let mut keeper = Keeper::start(folders.clone(), true, None).keeper;
    let names = |folders: &Folders| {
        let tabs = read(&folders.session()).expect("read").tabs;
        tabs.iter().map(Page::title).collect::<Vec<_>>()
    };
    let mut pages = Pages::default();
    keeper.note(&pages).expect("noted");
    pages.put(file_tab("a.jpg"));
    keeper.note(&pages).expect("noted");
    assert_eq!(names(&folders), ["a.jpg"], "its first file");
    pages.put(file_tab("b.jpg"));
    keeper.note(&pages).expect("noted");
    assert_eq!(names(&folders), ["a.jpg"], "the next picture");
    pages.insert(1, file_tab("c.jpg"));
    keeper.note(&pages).expect("noted");
    assert_eq!(names(&folders), ["b.jpg", "c.jpg"]);
    drop(keeper);
    fs::remove_dir_all(folders.root).expect("removed");
}

#[test]
fn a_window_with_nothing_to_keep_leaves_no_file() {
    let folders = folders("empty");
    let mut keeper = Keeper::start(folders.clone(), true, None).keeper;
    keeper.write(&[Page::default()], 0).expect("written");
    assert!(!folders.session().join(FILE).exists());
    keeper.write(&[file_tab("a.jpg")], 0).expect("written");
    keeper.forget().expect("forgotten");
    assert!(!folders.session().join(FILE).exists());

    let mut other = Keeper::other(folders.clone());
    other.write(&[file_tab("a.jpg")], 0).expect("nothing");
    assert!(!folders.windows().exists(), "files alone need no folder");
    drop((keeper, other));
    fs::remove_dir_all(folders.root).expect("removed");
}
