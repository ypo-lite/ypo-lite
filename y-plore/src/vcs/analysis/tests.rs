//! The analysis on real repositories (see `vcs::testing`), and what it rests
//! on, checked against the installed git: our reading of a configuration
//! file, our reading of the index, and what a status really runs.

use super::*;
use crate::vcs::testing::{Folder, git, git_in, repository, status_of};

/// `(risk, file, key)` of each finding.
fn found(report: &Report) -> Vec<(Risk, String, String)> {
    report
        .findings
        .iter()
        .map(|f| (f.risk, f.file.clone(), f.key.clone()))
        .collect()
}

fn one(risk: Risk, file: &str, key: &str) -> (Risk, String, String) {
    (risk, file.to_string(), key.to_string())
}

#[test]
fn an_ordinary_repository_has_nothing_to_accept() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    git_in(
        &git,
        &folder.0,
        &["remote", "add", "origin", "https://example.invalid/x.git"],
    );
    folder.append(
        ".git/config",
        "[branch \"main\"]\n\tremote = origin\n[core]\n\tfsmonitor = true\n\
         \tautocrlf = true\n[alias]\n\tco = checkout\n[include]\n",
    );
    let report = analyse(&folder.0);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    assert!(report.is_current());
}

#[test]
fn settings_that_run_programs_are_found_and_sorted_by_when_they_run() {
    use Risk::{OnStatus, OtherCommands};
    let Some(git) = git() else { return };
    let folder = repository(&git);
    folder.append(
        ".git/config",
        "[core]\n\thooksPath = h\n\tfsmonitor = watch.sh\n\tsshCommand = x\n\
         [filter \"Up\"]\n\tclean = a\n\tsmudge = b\n\tprocess = c\n\
         [hook \"mine\"]\n\tcommand = d\n\tevent = post-index-change\n\
         [alias]\n\tsafe = log\n\tx = !e\n\
         [credential \"https://h\"]\n\thelper = f\n\
         [diff \"j\"]\n\ttextconv = g\n\
         [remote \"r\"]\n\turl = ext::sh i\n\
         [submodule \"s\"]\n\tupdate = !k\n\
         [pager]\n\tlog = false\n\tshow = less\n\
         [difftool \"t\"]\n\tcmd = l\n",
    );
    let report = analyse(&folder.0);
    let risks_of = |risk| {
        report
            .findings
            .iter()
            .filter(|f| f.risk == risk)
            .map(|f| f.key.as_str())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        risks_of(OnStatus),
        [
            "core.fsmonitor",
            "filter.Up.clean",
            "filter.Up.process",
            "hook.mine.command"
        ]
    );
    assert_eq!(
        risks_of(OtherCommands),
        [
            "core.hookspath",
            "core.sshcommand",
            "filter.Up.smudge",
            "alias.x",
            "credential.https://h.helper",
            "diff.j.textconv",
            "remote.r.url",
            "submodule.s.update",
            "pager.show",
            "difftool.t.cmd"
        ]
    );
    assert_eq!(report.findings.len(), 14, "{:#?}", report.findings);
    assert!(report.findings[0].blocks() && report.findings[0].can_be_accepted());
    assert!(!report.findings[13].blocks());
}

#[test]
fn includes_are_followed_and_one_that_leaves_the_repository_is_said() {
    use Risk::{OnStatus, ReadsOutside};
    let Some(git) = git() else { return };
    let outside = Folder::new();
    outside.write("elsewhere", "[filter \"o\"]\n\tclean = x\n");
    let folder = repository(&git);
    folder.write("inside.cfg", "[core]\n\tfsmonitor = y\n");
    folder.append(
        ".git/config",
        &format!(
            "[include]\n\tpath = ../inside.cfg\n\
             [includeIf \"onbranch:never\"]\n\tpath = {}\n",
            outside
                .0
                .join("elsewhere")
                .to_string_lossy()
                .replace('\\', "/")
        ),
    );
    let report = analyse(&folder.0);
    let outside_file = outside.0.join("elsewhere").to_string_lossy().into_owned();
    assert_eq!(
        found(&report),
        [
            one(OnStatus, "inside.cfg", "core.fsmonitor"),
            one(OnStatus, &outside_file, "filter.o.clean"),
            one(ReadsOutside, ".git/config", "includeif.onbranch:never.path"),
        ]
    );
    // A change in an included file is a change.
    assert!(report.is_current());
    outside.append("elsewhere", "\tsmudge = z\n");
    assert!(!report.is_current());
}

/// A junction (it needs no special right, unlike a symbolic link).
fn junction(at: &Path, to: &Path) {
    let made = std::process::Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(at)
        .arg(to)
        .output()
        .expect("cmd runs");
    assert!(made.status.success(), "{made:?}");
}

/// What a link leads to is not what its path says.
#[test]
fn an_include_through_a_junction_cannot_be_checked() {
    let Some(git) = git() else { return };
    let outside = Folder::new();
    outside.write("x.cfg", "[user]\n\tname = x\n");
    for place in ["linked", ".git/linked"] {
        let folder = repository(&git);
        let at = folder.0.join(place.replace('/', "\\"));
        junction(&at, &outside.0);
        let from_git = place.strip_prefix(".git/").map(str::to_string);
        let path = from_git.unwrap_or_else(|| format!("../{place}"));
        folder.append(
            ".git/config",
            &format!("[include]\n\tpath = {path}/x.cfg\n"),
        );
        let report = analyse(&folder.0);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.risk == Risk::Unchecked && f.value == "it goes through a link"),
            "{place}: {:#?}",
            report.findings
        );
        // The junction goes before the folder is cleared.
        std::fs::remove_dir(&at).expect("the junction alone");
    }
    assert!(outside.0.join("x.cfg").exists());
}

#[test]
fn an_ordinary_submodule_has_nothing_to_accept() {
    let Some(git) = git() else { return };
    let library = repository(&git);
    let folder = repository(&git);
    let from = library.0.to_str().expect("a UTF-8 path");
    git_in(
        &git,
        &folder.0,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "--quiet",
            "add",
            from,
            "lib",
        ],
    );
    let report = analyse(&folder.0);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
    // And what its own configuration asks for is found, where git keeps it.
    folder.append(".git/modules/lib/config", "[filter \"s\"]\n\tclean = x\n");
    assert_eq!(
        found(&analyse(&folder.0)),
        [one(
            Risk::OnStatus,
            ".git/modules/lib/config",
            "filter.s.clean"
        )]
    );
}

#[test]
fn what_cannot_be_looked_at_blocks_and_cannot_be_accepted() {
    let Some(git) = git() else { return };
    for (text, why) in [
        ("[include]\n\tpath = //server/share/x\n", "on the network"),
        ("[include]\n\tpath = config\n", "too many includes"),
        ("[include]\n\tpath = \"%(prefix)/x\"\n", "%(prefix)"),
        ("[core]\n\tx = \"open\n", "is not understood"),
    ] {
        let folder = repository(&git);
        folder.append(".git/config", text);
        let report = analyse(&folder.0);
        assert!(
            report.findings.iter().any(|f| f.risk == Risk::Unchecked
                && f.value.contains(why)
                && f.blocks()
                && !f.can_be_accepted()),
            "{text:?}: {:#?}",
            report.findings
        );
    }
    let nothing = Folder::new();
    assert_eq!(analyse(&nothing.0).findings[0].risk, Risk::Unchecked);
}

#[test]
fn other_ways_of_reading_elsewhere_are_said() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    folder.append(
        ".git/config",
        "[core]\n\texcludesFile = ../outside-ignore\n\tattributesFile = in.attributes\n\
         \tworktree = ..\n",
    );
    folder.write(".git/objects/info/alternates", "../../../other/objects\n");
    let report = analyse(&folder.0);
    let mut keys: Vec<_> = report.findings.iter().map(|f| f.key.as_str()).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["alternates", "core.excludesfile"]);
    assert!(report.findings.iter().all(|f| f.risk == Risk::ReadsOutside));
}

#[test]
fn a_new_setting_or_a_new_file_makes_the_report_old() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    let report = analyse(&folder.0);
    assert!(report.is_current());
    folder.write(".git/config.worktree", "[core]\n\tfsmonitor = x\n");
    assert!(!report.is_current(), "a file that was not there");
    let report = analyse(&folder.0);
    assert_eq!(
        found(&report),
        [one(
            Risk::OnStatus,
            ".git/config.worktree",
            "core.fsmonitor"
        )]
    );
}

#[test]
fn a_linked_worktree_says_where_its_git_folder_is_and_reads_its_configuration() {
    let Some(git) = git() else { return };
    let folder = repository(&git);
    folder.append(".git/config", "[filter \"f\"]\n\tclean = x\n");
    let parent = Folder::new();
    let tree = parent.0.join("tree");
    let to = tree.to_str().expect("a UTF-8 path");
    git_in(
        &git,
        &folder.0,
        &["worktree", "add", "--quiet", "-b", "side", to],
    );
    let report = analyse(&tree);
    let risks: Vec<_> = report
        .findings
        .iter()
        .map(|f| (f.risk, f.key.as_str()))
        .collect();
    assert_eq!(
        risks,
        [
            (Risk::OnStatus, "filter.f.clean"),
            (Risk::ReadsOutside, "gitdir")
        ],
        "{:#?}",
        report.findings
    );
}

/// A repository with another inside, listed in its index and in no
/// `.gitmodules`: what a hostile archive could hold.
fn with_a_hidden_submodule(git: &Path) -> Folder {
    let folder = repository(git);
    let inner = folder.0.join("deep").join("inner");
    std::fs::create_dir_all(&inner).expect("its folder");
    git_in(git, &inner, &["init", "--quiet"]);
    std::fs::write(inner.join("a.txt"), "a\n").expect("a file");
    git_in(git, &inner, &["add", "-A"]);
    git_in(git, &inner, &["commit", "--quiet", "-m", "inner"]);
    git_in(
        git,
        &folder.0,
        &["-c", "advice.addEmbeddedRepo=false", "add", "deep/inner"],
    );
    git_in(git, &folder.0, &["commit", "--quiet", "-m", "with it"]);
    assert!(!folder.0.join(".gitmodules").exists());
    folder
}

/// A monitor command that leaves a file when it runs. It does nothing else.
fn marking_monitor(marker: &Path) -> String {
    format!(
        "[core]\n\tfsmonitor = \"echo ran >> '{}' #\"\n",
        marker.to_string_lossy().replace('\\', "/")
    )
}

/// Why all this exists: a status runs what a configuration names, the
/// submodule's too, listed in `.gitmodules` or not. The analysis finds both.
#[test]
fn what_a_status_really_runs_is_found() {
    let Some(git) = git() else { return };
    for config in [".git/config", "deep/inner/.git/config"] {
        let folder = with_a_hidden_submodule(&git);
        assert!(analyse(&folder.0).findings.is_empty());
        let marker = Folder::new();
        let ran = marker.0.join("ran.txt");
        folder.append(config, &marking_monitor(&ran));
        // A change in the submodule's folder makes git look inside.
        folder.write("deep/inner/a.txt", "changed\n");

        let report = analyse(&folder.0);
        assert_eq!(
            found(&report),
            [one(Risk::OnStatus, config, "core.fsmonitor")]
        );
        assert!(!ran.exists(), "the analysis runs nothing");
        status_of(&git, &folder.0).expect("a status");
        assert!(ran.exists(), "{config}: git ran it");
    }
}

#[test]
fn the_submodules_are_those_git_lists_in_both_index_formats() {
    let Some(git) = git() else { return };
    let folder = with_a_hidden_submodule(&git);
    // A long name, and neighbours that version 4 writes as differences.
    let long = format!("deep/{}.txt", "n".repeat(180));
    folder.write(&long, "x\n");
    folder.write("deep/inner-too.txt", "x\n");
    git_in(&git, &folder.0, &["add", "-A"]);
    for version in ["2", "4"] {
        git_in(
            &git,
            &folder.0,
            &["update-index", "--index-version", version],
        );
        let data = std::fs::read(folder.0.join(".git/index")).expect("the index");
        assert_eq!(data[7].to_string(), version);
        assert_eq!(
            index::submodules(&data, 20),
            Ok(vec!["deep/inner".to_string()]),
            "version {version}"
        );
    }
    git_in(&git, &folder.0, &["update-index", "--split-index"]);
    let report = analyse(&folder.0);
    assert!(
        report
            .findings
            .iter()
            .any(|f| f.risk == Risk::Unchecked && f.value == "it is a split index"),
        "{:#?}",
        report.findings
    );
}

#[test]
fn a_sha256_repository_is_read() {
    let Some(git) = git() else { return };
    let folder = Folder::new();
    git_in(
        &git,
        &folder.0,
        &["init", "--quiet", "--object-format=sha256"],
    );
    folder.write("a.txt", "a\n");
    git_in(&git, &folder.0, &["add", "-A"]);
    let report = analyse(&folder.0);
    assert!(report.findings.is_empty(), "{:#?}", report.findings);
}

/// Our reading of a configuration file against git's own.
#[test]
fn a_configuration_file_is_read_as_git_reads_it() {
    let Some(git) = git() else { return };
    let texts = [
        "[core]\n\ta = 1\n\tB=two  words \t here   \n\tc =\n\td\n",
        "[Core] a = same line\n[x]b=\"  kept  \"  # not kept\n",
        "[a \"Sub.Section \\\" \\\\ \\t\"]\n\tk = v\n[A.Old.Style]\n\tk = v\n",
        "[a]\n\tk = one \\\n   two\n\tq = \"in # quotes ; stay\" out ; gone\n",
        "[a]\n\tk = a\\tb\\nc\\\\d\\\"e\n\tj = \"x\"y\"z\"\n\ti = ; only a comment\n",
        "\u{feff}[a]\r\n\tk = crlf\r\n\tl = cut \\\r\n here\r\n",
        "# c\n; c\n\n  [a]  # c\n\tk = é 中\n\tk = again\n[b \"\"]\n\tk = v\n",
        "[a]\n\tk =\tv\u{b}w\n\tbare   \n\tx = \" \" \n",
    ];
    let folder = Folder::new();
    for text in texts {
        folder.write("config", text);
        let theirs = git_in(
            &git,
            &folder.0,
            &["config", "--file", "config", "--list", "--null"],
        );
        let theirs: Vec<(String, Option<String>)> = theirs
            .split(|&byte| byte == 0)
            .filter(|record| !record.is_empty())
            .map(|record| {
                let record = String::from_utf8_lossy(record);
                match record.split_once('\n') {
                    Some((key, value)) => (key.to_string(), Some(value.to_string())),
                    None => (record.to_string(), None),
                }
            })
            .collect();
        let ours: Vec<_> = gitconfig::parse(text)
            .unwrap_or_else(|bad| panic!("{text:?}: {bad:?}"))
            .into_iter()
            .map(|variable| (variable.key(), variable.value))
            .collect();
        assert_eq!(ours, theirs, "{text:?}");
    }
}
