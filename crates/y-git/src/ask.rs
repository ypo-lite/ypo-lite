//! Asking to trust a repository, and the settings changes the answers make
//! (`docs/design/git.md`, "The trust dialog", G15 and G19). The words of
//! the dialog are made here; the dialog itself is the app's. No window.
//!
//! **Nobody accepts what they were not shown whole.** When a value is too long
//! to show, or there are too many, the dialog does not offer to trust.

use std::path::Path;

use super::analysis::{self, Finding, Report, Risk};
use super::trust::{Allowed, Entry, TrustList, real_path, same_folder};
use crate::trust::Change;

/// The most findings in the way that the dialog shows.
const SHOWN: usize = 12;
/// The longest file, key and value of one, together.
const LONGEST: usize = 300;
/// How many of the others it names.
const OTHERS: usize = 6;

/// A repository looked at, to be asked about.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub root: String,
    /// Where `root` really is, when links or junctions make it another folder:
    /// that one must be trusted too.
    pub real: Option<String>,
    pub report: Report,
}

/// Looks at the repository's configuration, which runs nothing. Disk work: on
/// a worker.
pub fn propose(root: &str) -> Proposal {
    Proposal {
        root: root.to_string(),
        real: real_path(root).filter(|real| !same_folder(real, root)),
        report: analysis::analyse(Path::new(root)),
    }
}

/// What the dialog says and offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub heading: String,
    pub text: String,
    /// Whether "Trust" is offered at all.
    pub can_trust: bool,
    /// A folder whose trust (with all under it) is offered as well as the
    /// repository's own.
    pub parent: Option<String>,
}

/// What a finding does, for people.
fn meaning(finding: &Finding) -> &'static str {
    match finding.risk {
        Risk::OnStatus => "Git can run this program when the status is read.",
        Risk::ReadsOutside => "Git reads this, outside the repository.",
        Risk::OtherCommands => "A program for other Git commands.",
        Risk::Unchecked => "This cannot be checked, so it cannot be accepted.",
    }
}

/// Text from a repository on one line, nothing in it able to rearrange the
/// dialog: control and direction characters are written as codes.
fn plain(text: &str) -> String {
    let hidden = |c: char| {
        c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}')
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if hidden(c) {
            out.push_str(&format!("\\u{{{:x}}}", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

fn one_line(finding: &Finding) -> String {
    format!(
        "{} = {}\n    in {}",
        plain(&finding.key),
        plain(&finding.value),
        plain(&finding.file)
    )
}

/// The folder above `root`, if trusting it with all under it may be offered:
/// not a drive.
fn parent_of(root: &str) -> Option<String> {
    let parent = Path::new(root).parent()?;
    parent.parent()?;
    parent.to_str().map(str::to_string)
}

pub fn question(list: &TrustList, proposal: &Proposal) -> Question {
    let (blocking, others): (Vec<&Finding>, Vec<&Finding>) = proposal
        .report
        .findings
        .iter()
        .partition(|finding| finding.blocks());
    let mut text = plain(&proposal.root);
    if let Some(real) = &proposal.real {
        text += &format!("\nIt leads to {}, which is trusted with it.", plain(real));
    }
    text += "\n\nReading a Git status can run programs that the repository names.\n";

    if blocking.is_empty() {
        text += "\nNothing that needs your confirmation was found. This does not prove \
                 the repository is safe.";
    } else {
        text += "\nIts configuration asks for the following:\n";
        for finding in blocking.iter().take(SHOWN) {
            text += &format!("\n{}\n    {}\n", one_line(finding), meaning(finding));
        }
    }
    if !others.is_empty() {
        let names: Vec<String> = others
            .iter()
            .take(OTHERS)
            .map(|finding| plain(&finding.key))
            .collect();
        let more = others.len().saturating_sub(OTHERS);
        text += &format!(
            "\n\nAlso set, for other Git commands (not run to read a status): {}{}.",
            names.join(", "),
            if more > 0 {
                format!(" and {more} more")
            } else {
                String::new()
            }
        );
    }

    let too_long = blocking.iter().any(|f| {
        [&f.file, &f.key, &f.value]
            .iter()
            .map(|text| plain(text).chars().count())
            .sum::<usize>()
            > LONGEST
    });
    let refused = if blocking.iter().any(|f| !f.can_be_accepted()) {
        Some("It cannot be trusted as it is.")
    } else if blocking.len() > SHOWN {
        Some("There are too many to show here, so it cannot be trusted from this window.")
    } else if too_long {
        Some("A value is too long to show whole, so it cannot be trusted from this window.")
    } else {
        None
    };
    if let Some(why) = refused {
        text += &format!("\n\n{why}");
    } else if !blocking.is_empty() {
        text += "\n\nTrusting accepts these, and whatever a program they name later does.";
    }

    // The parent's trust accepts no finding, and says nothing for a folder
    // excluded by itself or reached through a link.
    let excluded = list
        .entry(&proposal.root)
        .is_some_and(|entry| entry.trust == Some(false));
    let parent = (blocking.is_empty() && !excluded && proposal.real.is_none())
        .then(|| parent_of(&proposal.root))
        .flatten();
    Question {
        heading: if refused.is_some() {
            "This repository cannot be trusted here".to_string()
        } else {
            "Trust this repository?".to_string()
        },
        text,
        can_trust: refused.is_none(),
        parent,
    }
}

/// What is asked before the first write to a repository whose configuration
/// or hooks name programs.
pub fn write_question(root: &str, waiting: &[Finding]) -> Question {
    let mut text = plain(root);
    text += "\n\nWriting to a repository can run programs that it names. These are not \
             accepted yet:\n";
    for finding in waiting.iter().take(SHOWN) {
        text += &format!("\n{}\n", one_line(finding));
    }
    let fits = waiting.len() <= SHOWN
        && waiting.iter().all(|f| {
            f.can_be_accepted()
                && [&f.file, &f.key, &f.value]
                    .iter()
                    .map(|text| plain(text).chars().count())
                    .sum::<usize>()
                    <= LONGEST
        });
    text += if fits {
        "\nTrusting accepts these, and whatever a program they name later does."
    } else {
        "\nThey cannot all be shown whole, or checked: it cannot be accepted here."
    };
    Question {
        heading: "Allow writing to this repository?".to_string(),
        text,
        can_trust: fits,
        parent: None,
    }
}

/// The change that accepts `waiting` for the repository at `root`.
pub fn write_changes(list: &TrustList, root: &str, waiting: &[Finding]) -> Vec<Change> {
    let mut entry = list.entry(root).cloned().unwrap_or_else(|| Entry {
        path: root.to_string(),
        ..Entry::default()
    });
    entry.trust = Some(true);
    entry.allow.extend(waiting.iter().map(Allowed::of));
    vec![Change::Set(entry)]
}

/// The changes that trust what `proposal` showed. `parent`: the folder offered
/// and chosen, trusted with all under it. `show`: show git there by default.
pub fn trust_changes(
    list: &TrustList,
    proposal: &Proposal,
    parent: Option<&str>,
    show: bool,
) -> Vec<Change> {
    if let Some(parent) = parent {
        let old = list.entry(parent).cloned().unwrap_or_default();
        let mut changes = vec![Change::Set(Entry {
            path: parent.to_string(),
            trust: Some(true),
            subfolders: true,
            show: Some(show),
            allow: old.allow,
        })];
        // The repository's own entry would speak over it.
        if let Some(own) = list.entry(&proposal.root) {
            changes.push(Change::Set(Entry {
                trust: Some(true),
                show: Some(show),
                ..own.clone()
            }));
        }
        return changes;
    }
    let old = list.entry(&proposal.root);
    let mut changes = vec![Change::Set(Entry {
        path: proposal.root.clone(),
        trust: Some(true),
        // "This repository only" never widens what an entry covered.
        subfolders: old.is_some_and(|e| e.subfolders && e.trust == Some(true)),
        show: Some(show),
        // What was shown, and no more.
        allow: proposal
            .report
            .findings
            .iter()
            .filter(|finding| finding.blocks() && finding.can_be_accepted())
            .map(Allowed::of)
            .collect(),
    })];
    if let Some(real) = &proposal.real
        && !list.is_trusted(real)
    {
        let old = list.entry(real).cloned().unwrap_or_default();
        changes.push(Change::Set(Entry {
            path: real.clone(),
            trust: Some(true),
            subfolders: false,
            ..old
        }));
    }
    changes
}

/// The change that takes the trust of the repository at `root` away: its own
/// entry goes, or one saying no takes its place when a folder above still
/// trusts it.
pub fn untrust_change(list: &TrustList, root: &str) -> Option<Change> {
    let others = TrustList(
        list.0
            .iter()
            .filter(|entry| !same_folder(&entry.path, root))
            .cloned()
            .collect(),
    );
    if others.is_trusted(root) {
        Some(Change::Set(Entry {
            path: root.to_string(),
            trust: Some(false),
            ..Entry::default()
        }))
    } else {
        list.entry(root)
            .map(|entry| Change::Remove(entry.path.clone()))
    }
}

/// The change that sets whether git shows at `root` by default; what its
/// entry says besides is kept.
pub fn show_change(list: &TrustList, root: &str, show: bool) -> Change {
    let mut entry = list.entry(root).cloned().unwrap_or_else(|| Entry {
        path: root.to_string(),
        ..Entry::default()
    });
    entry.show = Some(show);
    Change::Set(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{git, repository};
    use crate::trust::{Verdict, check};

    /// `list` after the changes, as an application makes them.
    fn after(list: &TrustList, changes: &[Change]) -> TrustList {
        let mut list = list.clone();
        for change in changes {
            match change {
                Change::Set(entry) => {
                    let at = list
                        .0
                        .iter()
                        .position(|other| same_folder(&other.path, &entry.path));
                    match at {
                        Some(at) => list.0[at] = entry.clone(),
                        None => list.0.push(entry.clone()),
                    }
                }
                Change::Remove(path) => list.0.retain(|other| !same_folder(&other.path, path)),
            }
        }
        list
    }

    fn finding(risk: Risk, value: &str) -> Finding {
        Finding {
            risk,
            file: ".git/config".into(),
            key: "core.fsmonitor".into(),
            value: value.into(),
        }
    }

    fn proposal(findings: Vec<Finding>) -> Proposal {
        let mut report = Report::default();
        report.findings = findings;
        Proposal {
            root: r"C:\Dev\app".into(),
            real: None,
            report,
        }
    }

    #[test]
    fn with_nothing_found_the_parent_is_offered_and_safety_is_not_promised() {
        let asked = question(&TrustList::default(), &proposal(Vec::new()));
        assert!(asked.can_trust);
        assert_eq!(asked.parent.as_deref(), Some(r"C:\Dev"));
        assert!(asked.text.contains("does not prove"));
        // Not a whole drive.
        let mut at_top = proposal(Vec::new());
        at_top.root = r"C:\app".into();
        assert_eq!(question(&TrustList::default(), &at_top).parent, None);
    }

    #[test]
    fn what_is_in_the_way_is_shown_whole_or_trust_is_not_offered() {
        let shown = proposal(vec![
            finding(Risk::OnStatus, "watch.sh"),
            finding(Risk::OtherCommands, "x"),
        ]);
        let asked = question(&TrustList::default(), &shown);
        assert!(asked.can_trust && asked.parent.is_none());
        assert!(asked.text.contains("core.fsmonitor = watch.sh"));
        assert!(asked.text.contains("for other Git commands"));

        let long = "a".repeat(LONGEST);
        for findings in [
            vec![finding(Risk::Unchecked, "unreadable")],
            vec![finding(Risk::OnStatus, &long)],
            (0..=SHOWN)
                .map(|n| finding(Risk::OnStatus, &n.to_string()))
                .collect(),
        ] {
            let asked = question(&TrustList::default(), &proposal(findings));
            assert!(!asked.can_trust, "{}", asked.text);
        }
    }

    #[test]
    fn a_value_cannot_rearrange_the_dialog() {
        let sly = proposal(vec![finding(Risk::OnStatus, "a\n\nSafe.\u{202e}b")]);
        let asked = question(&TrustList::default(), &sly);
        assert!(asked.text.contains(r"a\u{a}\u{a}Safe.\u{202e}b"));
    }

    #[test]
    fn trusting_accepts_what_was_shown_and_nothing_else() {
        let Some(git) = git() else { return };
        let folder = repository(&git);
        folder.append(
            ".git/config",
            "[core]\n\tfsmonitor = w.sh\n\thooksPath = h\n",
        );
        let root = folder.0.to_str().expect("UTF-8").to_string();
        let proposal = propose(&root);
        let list = after(
            &TrustList::default(),
            &trust_changes(&TrustList::default(), &proposal, None, true),
        );
        let entry = list.entry(&root).expect("written");
        assert_eq!(entry.allow.len(), 1, "not what never blocks");
        assert!(!entry.subfolders);
        assert!(list.is_shown(&root));
        assert!(matches!(check(&list, &root), Verdict::Approved(_)));
        folder.append(".git/config", "[filter \"f\"]\n\tclean = x\n");
        assert!(matches!(check(&list, &root), Verdict::Blocked { .. }));
    }

    #[test]
    fn trusting_the_parent_also_lifts_the_repositorys_own_silence() {
        let list = TrustList(vec![Entry {
            path: r"C:\Dev\app".into(),
            show: Some(false),
            ..Entry::default()
        }]);
        let list = after(
            &list,
            &trust_changes(&list, &proposal(Vec::new()), Some(r"C:\Dev"), true),
        );
        assert!(list.is_trusted(r"C:\Dev\app") && list.is_shown(r"C:\Dev\app"));
        assert!(list.is_trusted(r"C:\Dev\other"));
    }

    #[test]
    fn removing_trust_removes_the_entry_or_says_no_under_a_trusted_parent() {
        let own = Entry {
            path: r"C:\Dev\app".into(),
            trust: Some(true),
            ..Entry::default()
        };
        let alone = TrustList(vec![own.clone()]);
        let change = untrust_change(&alone, r"C:\Dev\app").expect("a change");
        assert_eq!(change, Change::Remove(r"C:\Dev\app".into()));
        assert!(!after(&alone, &[change]).is_trusted(r"C:\Dev\app"));

        let under = TrustList(vec![
            Entry {
                path: r"C:\Dev".into(),
                trust: Some(true),
                subfolders: true,
                ..Entry::default()
            },
            own,
        ]);
        let change = untrust_change(&under, r"C:\Dev\app").expect("a change");
        let list = after(&under, &[change]);
        assert!(!list.is_trusted(r"C:\Dev\app") && list.is_trusted(r"C:\Dev\b"));
        assert_eq!(untrust_change(&TrustList::default(), r"C:\x"), None);
    }

    #[test]
    fn showing_by_default_keeps_the_rest_of_the_entry() {
        let list = TrustList(vec![Entry {
            path: r"C:\Dev\app".into(),
            trust: Some(true),
            allow: vec![Allowed::of(&finding(Risk::OnStatus, "w.sh"))],
            ..Entry::default()
        }]);
        let shown = after(&list, &[show_change(&list, r"c:\dev\APP", true)]);
        let entry = shown.entry(r"C:\Dev\app").expect("still there");
        assert_eq!((entry.trust, entry.show), (Some(true), Some(true)));
        assert_eq!(entry.allow.len(), 1);
    }
}
