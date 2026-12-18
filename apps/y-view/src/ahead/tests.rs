use super::*;
use crate::backdrop::Backdrop;
use crate::decode::Depth;
use crate::orientation::Orientation;
use crate::view::Rect;

const SETTING: Setting = Setting {
    room: (100, 100),
    backdrop: Backdrop::Plain(0),
    depth: Depth::Bits24,
    turn: Orientation::UPRIGHT,
    part: None,
};

fn files(names: &[&str]) -> Vec<(PathBuf, Setting)> {
    sized(names, SETTING)
}

fn sized(names: &[&str], setting: Setting) -> Vec<(PathBuf, Setting)> {
    names.iter().map(|name| (name.into(), setting)).collect()
}

fn reply(request: &Request) -> Reply {
    Reply {
        request: request.clone(),
        result: Ok(Picture {
            pixels: Vec::new(),
            depth: Depth::Bits24,
            size: (1, 1),
            natural: (1, 1),
            rect: Rect::whole((1, 1)),
            turn: Orientation::UPRIGHT,
            file: request.file.clone(),
            bytes: 0,
        }),
    }
}

fn on_screen(ahead: &Ahead) -> &str {
    let picture = ahead.picture.as_ref().expect("a picture");
    picture.file.to_str().expect("UTF-8")
}

#[test]
fn a_neighbour_read_ahead_is_shown_at_once() {
    let mut ahead = Ahead::default();
    let asked = ahead.want(files(&["a", "b"]));
    assert_eq!(asked.len(), 2);
    assert!(asked[0].urgent && !asked[1].urgent);
    assert!(ahead.receive(reply(&asked[0])));
    assert!(!ahead.receive(reply(&asked[1])));
    assert_eq!(on_screen(&ahead), "a");
    let asked = ahead.want(files(&["b", "c", "a"]));
    assert_eq!(on_screen(&ahead), "b");
    assert_eq!(asked.len(), 1, "only c is missing");
}

#[test]
fn an_overtaken_picture_passes_by_and_is_not_kept() {
    let mut ahead = Ahead::default();
    let first = ahead.want(files(&["a"]));
    ahead.want(files(&["d"]));
    assert!(ahead.receive(reply(&first[0])));
    assert_eq!(on_screen(&ahead), "a");
    assert_eq!(ahead.want(files(&["a"])).len(), 1);
}

#[test]
fn another_window_size_reads_again_and_keeps_the_picture_meanwhile() {
    let mut ahead = Ahead::default();
    let asked = ahead.want(files(&["a"]));
    ahead.receive(reply(&asked[0]));
    let larger = Setting {
        room: (200, 200),
        ..SETTING
    };
    assert_eq!(ahead.want(sized(&["a"], larger)).len(), 1);
    assert_eq!(on_screen(&ahead), "a");
    ahead.forget(Path::new("a"));
    assert_eq!(ahead.want(Vec::new()).len(), 0);
    assert!(ahead.picture.is_none());
}
