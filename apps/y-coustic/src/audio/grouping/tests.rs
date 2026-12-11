//! Tests of `grouping`.

use super::*;

fn session(pid: u32, exe: Option<&str>, level: f32, muted: bool) -> SessionInfo {
    SessionInfo {
        pid,
        exe: exe.map(str::to_owned),
        is_system: false,
        display_name: String::new(),
        level,
        muted,
        expired: false,
    }
}

fn system(level: f32) -> SessionInfo {
    SessionInfo {
        is_system: true,
        ..session(0, None, level, false)
    }
}

const CHROME: &str = r"C:\Program Files\Google\Chrome\chrome.exe";

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-5
}

fn window(pid: u32, exe: Option<&str>) -> WindowProcess {
    WindowProcess {
        pid,
        exe: exe.map(str::to_owned),
    }
}

#[test]
fn sessions_of_one_executable_are_one_application() {
    // Chrome's audio helper and its main process.
    let sessions = [
        session(100, Some(CHROME), 0.4, false),
        session(250, Some(&CHROME.to_uppercase()), 0.9, true),
        session(300, Some(r"C:\Tools\player.exe"), 0.5, false),
    ];
    let applications = group(&sessions);
    assert_eq!(applications.len(), 2);
    assert_eq!(applications[0].members, [0, 1]);
    assert!(near(applications[0].level, 0.9), "the loudest member");
    assert!(!applications[0].muted, "muted only if all are");
    assert_eq!(applications[1].members, [2]);
}

#[test]
fn muted_means_every_session_muted() {
    let sessions = [
        session(1, Some(CHROME), 0.4, true),
        session(2, Some(CHROME), 0.4, true),
    ];
    assert!(group(&sessions)[0].muted);
}

#[test]
fn system_sounds_are_one_row_across_devices() {
    let sessions = [
        system(0.3),
        session(5, Some(CHROME), 0.5, false),
        system(0.6),
    ];
    let applications = group(&sessions);
    assert_eq!(applications.len(), 2);
    assert!(applications[0].is_system());
    assert_eq!(applications[0].members, [0, 2]);
}

#[test]
fn a_session_of_no_single_process_is_its_own_row() {
    let sessions = [session(0, None, 0.5, false), session(0, None, 0.5, false)];
    assert_eq!(group(&sessions).len(), 2);
}

#[test]
fn an_unreadable_executable_groups_by_process() {
    let sessions = [
        session(7, None, 0.5, false),
        session(7, None, 0.2, false),
        session(8, None, 0.2, false),
    ];
    let applications = group(&sessions);
    assert_eq!(applications.len(), 2);
    assert_eq!(applications[0].members, [0, 1]);
}

#[test]
fn expired_sessions_are_left_out() {
    let mut gone = session(1, Some(CHROME), 0.5, false);
    gone.expired = true;
    let sessions = [gone, session(2, Some(r"C:\a.exe"), 0.5, false)];
    let applications = group(&sessions);
    assert_eq!(applications.len(), 1);
    assert_eq!(applications[0].members, [1]);
}

#[test]
fn a_window_finds_the_application_with_its_executable() {
    // The window belongs to pid 100; the audio runs in helper 250.
    let sessions = [
        session(300, Some(r"C:\Tools\player.exe"), 0.5, false),
        session(250, Some(CHROME), 0.9, false),
    ];
    let applications = group(&sessions);
    let found = for_window(
        &applications,
        &sessions,
        &window(100, Some(CHROME)),
        &HashMap::new(),
    );
    assert_eq!(found, Some(1));
}

#[test]
fn a_window_finds_a_helper_with_another_executable_by_descent() {
    // Audio in `audio-host.exe`, started by the window's own process.
    let sessions = [session(900, Some(r"C:\App\audio-host.exe"), 0.5, false)];
    let applications = group(&sessions);
    let parents = HashMap::from([(900, 800), (800, 700), (700, 4)]);
    let app = window(700, Some(r"C:\App\app.exe"));
    assert_eq!(
        for_window(&applications, &sessions, &app, &parents),
        Some(0)
    );
    // A window elsewhere in the tree does not.
    let other = window(701, Some(r"C:\Other\other.exe"));
    assert_eq!(for_window(&applications, &sessions, &other, &parents), None);
}

#[test]
fn a_window_with_no_audio_finds_nothing() {
    let sessions = [session(1, Some(CHROME), 0.5, false)];
    let applications = group(&sessions);
    let notepad = window(50, Some(r"C:\Windows\notepad.exe"));
    assert_eq!(
        for_window(&applications, &sessions, &notepad, &HashMap::new()),
        None
    );
}

#[test]
fn the_system_sounds_are_nobodys_window() {
    let sessions = [system(0.5)];
    let applications = group(&sessions);
    // pid 0 is also what a failed lookup gives; neither matches.
    let nobody = window(0, None);
    assert_eq!(
        for_window(&applications, &sessions, &nobody, &HashMap::new()),
        None
    );
    let child = window(4, None);
    let parents = HashMap::from([(0, 0)]);
    assert_eq!(for_window(&applications, &sessions, &child, &parents), None);
}

#[test]
fn a_loop_in_the_parent_table_ends() {
    let sessions = [session(10, Some(r"C:\a.exe"), 0.5, false)];
    let applications = group(&sessions);
    let parents = HashMap::from([(10, 20), (20, 10)]);
    assert_eq!(
        for_window(&applications, &sessions, &window(99, None), &parents),
        None
    );
}

#[test]
fn a_step_moves_each_session_and_keeps_their_relation() {
    let sessions = [
        session(1, Some(CHROME), 0.4, false),
        session(2, Some(CHROME), 0.8, false),
    ];
    let applications = group(&sessions);
    let down = Change::Action(Action::VolumeDown);
    let written = apply(&applications[0], &sessions, down, 5.0);
    assert_eq!(written.len(), 2);
    assert!(near(written[0].1.level, 0.35));
    assert!(near(written[1].1.level, 0.75));
}

#[test]
fn a_step_up_unmutes_the_application() {
    let sessions = [session(1, Some(CHROME), 0.4, true)];
    let applications = group(&sessions);
    let written = apply(&applications[0], &sessions, Change::Scroll(1.0), 5.0);
    assert!(!written[0].1.muted);
    assert!(near(written[0].1.level, 0.45));
}

#[test]
fn mute_is_one_decision_for_all_the_sessions() {
    let mute = Change::Action(Action::Mute);
    let sessions = [
        session(1, Some(CHROME), 0.4, true),
        session(2, Some(CHROME), 0.8, false),
    ];
    let applications = group(&sessions);
    // One is audible: mute them all, so they cannot diverge.
    let muted = apply(&applications[0], &sessions, mute, 5.0);
    assert!(muted.iter().all(|(_, state)| state.muted));
    assert!(near(muted[1].1.level, 0.8), "levels are untouched");

    let all_muted = [
        session(1, Some(CHROME), 0.4, true),
        session(2, Some(CHROME), 0.8, true),
    ];
    let applications = group(&all_muted);
    let unmuted = apply(&applications[0], &all_muted, mute, 5.0);
    assert!(unmuted.iter().all(|(_, state)| !state.muted));
}

#[test]
fn set_volume_sets_every_session() {
    let sessions = [
        session(1, Some(CHROME), 0.4, false),
        session(2, Some(CHROME), 0.8, false),
    ];
    let applications = group(&sessions);
    let set = Change::Action(Action::SetVolume(30));
    let written = apply(&applications[0], &sessions, set, 5.0);
    assert!(written.iter().all(|(_, state)| near(state.level, 0.30)));
}

#[test]
fn one_program_on_two_output_devices_is_one_row() {
    // The design's two-endpoint Terminal.
    let terminal = r"C:\Program Files\WindowsApps\Terminal\wt.exe";
    let sessions = [
        session(40, Some(terminal), 0.5, false),
        session(40, Some(terminal), 0.2, false),
    ];
    let applications = group(&sessions);
    assert_eq!(applications.len(), 1);
    assert!(near(applications[0].level, 0.5));
}
