use super::*;
use crate::settings::Settings;
use crate::vcs::trust::{Allowed, Entry};

fn load(text: &str) -> (GitSettings, Vec<String>) {
    let loaded = Settings::parse(text);
    (loaded.settings.git, loaded.warnings)
}

#[test]
fn git_is_off_and_trusts_nothing_by_default() {
    let (git, warnings) = load("<y-plore/>");
    assert_eq!(git, GitSettings::default());
    assert!(!git.enabled && !git.folders.is_trusted(r"C:\a"));
    assert!(warnings.is_empty());
}

/// Where git may run, from a folders file holding `inside` in its
/// `<git-trust>`.
fn trust(inside: &str) -> (TrustList, Vec<String>) {
    let loaded = crate::folders::parse(&format!(
        "<y-plore-folders><git-trust>{inside}</git-trust></y-plore-folders>"
    ));
    (loaded.folders.trust, loaded.warnings)
}

#[test]
fn the_folders_and_what_was_accepted_are_read() {
    let (folders, warnings) = trust(
        r#"
  <folder path="C:/Dev" trust="yes" subfolders="yes" show="yes"/>
  <folder path="C:\Dev\tool" trust="yes">
    <allow in=".git/config" key="core.fsmonitor" value="a &quot;b&quot;&#10;c"/>
  </folder>
"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(folders.is_trusted(r"C:\Dev\x"));
    assert!(folders.is_shown(r"C:\Dev\tool"));
    let tool = folders.entry(r"C:\Dev\tool").expect("its entry");
    assert_eq!(tool.allow[0].value, "a \"b\"\nc");
}

#[test]
fn a_folder_left_in_git_is_said_to_have_moved_and_grants_nothing() {
    let (git, warnings) = load(
        r#"<y-plore><git enabled="yes">
  <folder path="C:\Dev" trust="yes"/>
  <folder path="D:\" trust="yes"/>
  <state name="staged" shape="dot"/>
</git></y-plore>"#,
    );
    assert_eq!(warnings.len(), 1, "once: {warnings:?}");
    assert!(warnings[0].contains("y-plore-folders.xml"), "{warnings:?}");
    assert!(git.enabled && git.folders.0.is_empty());
}

#[test]
fn the_badges_are_read_and_a_wrong_value_keeps_the_default() {
    let plain = GitSettings::default();
    assert_eq!(plain.badges(), Some(BadgeLook::default()));

    let (git, warnings) = load(
        r#"<y-plore><git badge-size="10" badge-edge="disc" folder-badge="hollow"/></y-plore>"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    assert_eq!(
        git.badges(),
        Some(BadgeLook {
            size: 10,
            edge: Edge::Disc,
            folder: FolderBadge::Hollow,
        })
    );
    // Only the look differs: nothing has to be read again.
    assert!(git.runs_as(&plain) && git != plain);

    let (git, warnings) = load(r#"<y-plore><git overlay="no"/></y-plore>"#);
    assert!(warnings.is_empty() && git.badges().is_none());

    for wrong in [
        r#"overlay="maybe""#,
        r#"badge-size="4""#,
        r#"badge-size="15""#,
        r#"badge-size="big""#,
        r#"badge-edge="red""#,
        r#"folder-badge="""#,
    ] {
        let (git, warnings) = load(&format!("<y-plore><git {wrong}/></y-plore>"));
        assert_eq!(warnings.len(), 1, "{wrong}");
        assert_eq!(git, plain, "{wrong}");
    }
    let (on, _) = load(r#"<y-plore><git enabled="yes"/></y-plore>"#);
    assert!(!on.runs_as(&plain));
}

#[test]
fn the_look_of_the_states_is_read() {
    use crate::vcs::marks::Shape;
    use crate::vcs::status::State;

    let (git, warnings) = load(
        r#"<y-plore><git enabled="yes" shape="dot" name-color="yes" status-text="words"
                 column="no" folders="no" ignored="yes" timeout="30"
                 priority="untracked modified">
              <state name="staged" shape="diamond"/>
              <state name="modified" icon="star" color="purple"/>
              <state name="ignored" show="no"/>
            </git></y-plore>"#,
    );
    assert!(warnings.is_empty(), "{warnings:?}");
    let style = &git.style;
    assert_eq!(style.symbol(State::Staged), Symbol::Shape(Shape::Diamond));
    assert_eq!(style.symbol(State::Modified), Symbol::Icon("star".into()));
    assert_eq!(style.symbol(State::Deleted), Symbol::Shape(Shape::Dot));
    assert_eq!(style.of(State::Modified).color.as_deref(), Some("purple"));
    assert!(style.of(State::Ignored).hidden);
    assert!(style.name_color && style.words && !style.column && !style.folders);
    assert_eq!(
        style.order.order()[..2],
        [State::Untracked, State::Modified]
    );
    assert!(git.ignored && git.timeout == 30);
    // How it looks is not how it runs; what git is asked is.
    let mut looks = git.clone();
    looks.style = GitStyle::default();
    assert!(looks.runs_as(&git));
    looks.ignored = false;
    assert!(!looks.runs_as(&git));
}

#[test]
fn a_wrong_look_warns_keeps_the_default_and_grants_nothing() {
    let plain = GitSettings::default();
    for wrong in [
        r#"<git shape="star"/>"#,
        r#"<git name-color="x"/>"#,
        r#"<git column="x"/>"#,
        r#"<git folders="x"/>"#,
        r#"<git ignored="x"/>"#,
        r#"<git status-text="both"/>"#,
        r#"<git priority="modified clean"/>"#,
        r#"<git timeout="0"/>"#,
        r#"<git timeout="601"/>"#,
        r#"<git><state name="clean" shape="dot"/></git>"#,
        r#"<git><state shape="dot"/></git>"#,
        r#"<git><state name="staged" shape="star"/></git>"#,
        r#"<git><state name="staged" show="x"/></git>"#,
        r#"<git><state name="staged" colour="red"/></git>"#,
        r#"<git><state name="staged" color=""/></git>"#,
    ] {
        let (git, warnings) = load(&format!("<y-plore>{wrong}</y-plore>"));
        assert_eq!(warnings.len(), 1, "{wrong}: {warnings:?}");
        assert_eq!(git, plain, "{wrong}");
    }
    let (git, warnings) =
        load(r#"<y-plore><git><state name="staged" shape="dot" icon="star"/></git></y-plore>"#);
    assert_eq!(warnings.len(), 1);
    assert_eq!(
        git.style.symbol(crate::vcs::status::State::Staged),
        Symbol::Icon("star".into())
    );
}

/// What the documents tell users to write is read without a warning.
/// What the documents tell users to write is read without a warning: an
/// example of `y-plore-folders.xml` (it has `<git-trust>`,
/// `<favourites>` or `<looks>`) as that file, any other as `y-plore.xml`.
#[test]
fn the_documents_examples_are_right() {
    for (name, text) in [
        (
            "user-manual.md",
            include_str!("../../../docs/user-manual.md"),
        ),
        (
            "configuration.md",
            include_str!("../../../docs/configuration.md"),
        ),
    ] {
        let text = text.replace("\r\n", "\n");
        let mut examples = 0;
        for block in text.split("```xml\n").skip(1) {
            let example = block.split("\n```").next().expect("its end");
            if ["<git-trust", "<favourites", "<looks"]
                .iter()
                .any(|tag| example.contains(tag))
            {
                // A whole file as it is; a part, inside its root.
                let loaded = if example.contains("<y-plore-folders") {
                    crate::folders::parse(example)
                } else {
                    crate::folders::parse(&format!(
                        "<y-plore-folders>\n{example}\n</y-plore-folders>"
                    ))
                };
                assert!(
                    loaded.warnings.is_empty(),
                    "{name}: {:?}\n{example}",
                    loaded.warnings
                );
            } else {
                let (git, warnings) = load(&format!("<y-plore>\n{example}\n</y-plore>"));
                assert!(warnings.is_empty(), "{name}: {warnings:?}\n{example}");
                if example.contains("<git") {
                    assert!(git.enabled, "{name}: an example of <git>\n{example}");
                }
            }
            examples += 1;
        }
        assert!(examples > 0, "{name} has examples");
    }
}

#[test]
fn the_engine_is_read_and_changes_how_git_runs() {
    let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
    assert_eq!(of("").0.engine, EngineChoice::Auto);
    let (library, warnings) = of(r#"engine="libgit2""#);
    assert!(warnings.is_empty() && library.engine == EngineChoice::Libgit2);
    assert!(!library.runs_as(&GitSettings::default()), "read again");
    assert_eq!(of(r#"engine="git""#).0.engine, EngineChoice::Git);
    let (wrong, warnings) = of(r#"engine="gix""#);
    assert!(warnings.len() == 1 && wrong == GitSettings::default());
}

#[test]
fn deleted_rows_are_shown_unless_said_otherwise() {
    let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
    assert_eq!(of("").0.deleted_rows(), Some(DeletedFade::Windows));
    let (own, warnings) = of(r#"deleted-fade="own""#);
    assert!(warnings.is_empty() && own.deleted_rows() == Some(DeletedFade::Own));
    assert_eq!(of(r#"show-deleted="no""#).0.deleted_rows(), None);
    assert_eq!(of(r#"view="panel""#).0.deleted_rows(), None);
    for wrong in [r#"show-deleted="x""#, r#"deleted-fade="grey""#] {
        let (git, warnings) = of(wrong);
        assert!(
            warnings.len() == 1 && git == GitSettings::default(),
            "{wrong}"
        );
    }
}

#[test]
fn the_view_says_where_git_shows() {
    let of = |attributes: &str| load(&format!("<y-plore><git {attributes}/></y-plore>"));
    let (both, _) = of(r#"enabled="yes""#);
    assert_eq!(both.view, GitView::Both);
    assert!(both.has_panel() && both.marks_the_list() && both.badges().is_some());
    let (list, _) = of(r#"enabled="yes" view="list""#);
    assert!(!list.has_panel() && list.marks_the_list());
    let (panel, _) = of(r#"enabled="yes" view="panel""#);
    assert!(panel.has_panel() && !panel.marks_the_list() && panel.badges().is_none());
    // Where git shows says nothing about where it runs.
    assert!(panel.runs_as(&both));
    let (off, _) = of(r#"view="panel""#);
    assert!(!off.has_panel(), "git is off");
    let (wrong, warnings) = of(r#"view="tree""#);
    assert!(warnings.len() == 1 && wrong.view == GitView::Both);
}

#[test]
fn what_is_wrong_never_grants_trust() {
    for wrong in [
        r#"<folder path="C:\Dev\a" trust="yes" subfolder="yes"/>"#,
        r#"<folder path="C:\Dev\a" trust="maybe"/>"#,
        r#"<folder path="C:\Dev\a" trust="yes" show="x"/>"#,
        r#"<folder path="C:\Dev\a" trust="yes"><allow key="k" value="v"/></folder>"#,
        r#"<folder path="C:\Dev\a" trust="yes"><permit/></folder>"#,
        r#"<folder path="C:\Dev\a" trust="yes"/><folder path="c:\dev\A\" trust="yes"/>"#,
    ] {
        // Under a trusted folder: the faulty entry still says no.
        let (folders, warnings) = trust(&format!(
            r#"<folder path="C:\Dev" trust="yes" subfolders="yes"/>{wrong}"#
        ));
        assert!(!warnings.is_empty(), "{wrong}");
        assert!(!folders.is_trusted(r"C:\Dev\a"), "{wrong}");
    }
    for nowhere in ["", "Dev", r"C:Dev", r"C:\Dev\..\x"] {
        let (folders, warnings) = trust(&format!(r#"<folder path="{nowhere}" trust="yes"/>"#));
        assert_eq!(warnings.len(), 1, "{nowhere}");
        assert!(folders.0.is_empty(), "{nowhere}");
    }
    let loaded = crate::folders::parse("<y-plore-folders><git-trust><folder");
    assert!(loaded.malformed && loaded.folders.trust.0.is_empty());
}

fn accepted() -> Entry {
    Entry {
        path: r"C:\Dev\tool".into(),
        trust: Some(true),
        subfolders: false,
        show: Some(false),
        allow: vec![Allowed {
            file: ".git/config".into(),
            key: "core.fsmonitor".into(),
            value: "sh -c \"<x> & 'y'\"\n\ttwo\r".into(),
        }],
    }
}

#[test]
fn an_entry_is_added_replaced_in_its_place_and_removed() {
    let mut list = TrustList::default();
    apply(&mut list, &Change::Set(accepted())).expect("added");
    let mut other = accepted();
    other.path = r"C:\Other".into();
    other.allow.clear();
    apply(&mut list, &Change::Set(other.clone())).expect("a second");
    let mut hidden = accepted();
    hidden.path = r"c:\dev\TOOL\".into();
    hidden.allow.clear();
    hidden.trust = Some(false);
    apply(&mut list, &Change::Set(hidden.clone())).expect("replaced");
    assert_eq!(list.0, [hidden, other.clone()], "in its place");
    apply(&mut list, &Change::Remove(r"C:\Dev\tool".into())).expect("removed");
    assert_eq!(list.0, [other]);
    assert!(apply(&mut list, &Change::Remove(r"C:\Nowhere".into())).is_err());
}
