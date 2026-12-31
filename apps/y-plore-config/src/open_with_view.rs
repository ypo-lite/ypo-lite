//! The Open with screen: `<open-with>`, the programs that open files in place
//! of the ones Windows has registered (`apps/y-plore/docs/design/open-with.md`).
//!
//! A table of `<program>` lines (extensions, program, arguments), then the two
//! kinds of file that have no extension to name: those **without** one and
//! those with one **Windows has no program for**, each a switch that gives it
//! a program (Y-Dit to start with) and the question asked before opening.
//!
//! Extensions and paths are typed in boxes whose model is not the text (the
//! extensions read from it, a path trimmed): what is typed is kept as typed
//! while the box is in use ([`Typing`]), as on the File list screen.

use std::path::Path;

use windows_reactor::*;
use y_plore::ipc::Screen;
use y_plore::settings::edit::OPEN_ASK_ABOVE;
use y_plore::settings::{LaunchMode, OpenRule, Settings, Target};

use crate::edit::{self, Edit, Fallback, TextField, Typing, shown};
use crate::simple::{choice, number_setting};
use crate::ui::prelude::*;
use crate::{ConfigApp, Msg};

/// What the screen reads besides the settings.
pub struct OpenWithContext<'a> {
    pub problems: &'a crate::problems::Problems,
    pub typing: &'a Typing,
}

const LAUNCH: &[(LaunchMode, &str)] = &[
    (LaunchMode::Helper, "Helper process"),
    (LaunchMode::Direct, "Direct"),
    (LaunchMode::Inside, "In Y-Plore"),
];

/// Extensions, program, arguments, then ↑ ↓ ✕.
const COLUMNS: [Column; 4] = [
    Column::flex("Extensions", 150.0),
    Column::flex("Program", 150.0),
    Column::flex("Arguments", 100.0),
    Column::actions(THREE_ICON_BUTTONS),
];

pub fn open_with_view(
    settings: &Settings,
    with: OpenWithContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let body = Stack::vertical(space::XL)
        .child(
            "launch",
            section(
                "Starting programs",
                setting(
                    "How a file is opened",
                    "Helper process: a second Y-Plore asks Windows, then leaves. Direct: Y-Plore starts \
                     the program itself, and uses the helper for what it cannot. In Y-Plore: Windows is \
                     asked from Y-Plore, which keeps the libraries this loads.",
                    choice(context, LAUNCH, settings.open_launch, Edit::OpenLaunch),
                    viewport,
                ),
            ),
        )
        .child(
            "several",
            section(
                "Several files selected",
                number_setting(
                    "Ask above this many windows",
                    "Enter on a selection opens one window per file, or one for all with %* in the \
                     arguments. Above this number, Y-Plore asks first.",
                    settings.open_ask_above,
                    &OPEN_ASK_ABOVE,
                    1.0,
                    context,
                    Edit::OpenAskAbove,
                ),
            ),
        )
        .child(
            "programs",
            section("Programs by extension", programs(settings, &with, viewport, context)),
        )
        .child(
            "others",
            section(
                "Files with no program of their own",
                Stack::vertical(space::S)
                    .child(
                        "about",
                        text::caption(
                            "Without a line above, a file opens with the program Windows has for it. \
                             These two kinds of file can have one of yours instead, Y-Dit for instance. \
                             A file's menu then offers Open with system choice, under Open.",
                        ),
                    )
                    .child(
                        "no-extension",
                        fallback(
                            Fallback::NoExtension,
                            "Files without an extension",
                            "A name that has no extension, such as Makefile or LICENSE.",
                            settings,
                            &with,
                            viewport,
                            context,
                        ),
                    )
                    .child(
                        "unknown",
                        fallback(
                            Fallback::Unknown,
                            "Extensions Windows has no program for",
                            "Never an extension Windows has a program for: .pdf, .txt and the like stay with theirs.",
                            settings,
                            &with,
                            viewport,
                            context,
                        ),
                    ),
            ),
        );
    page(
        crate::screens::title(Screen::OpenWith),
        crate::screens::lede(Screen::OpenWith),
        body,
    )
}

/// The programs' table.
fn programs(
    settings: &Settings,
    with: &OpenWithContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let programs: Vec<usize> = settings
        .open_with
        .iter()
        .enumerate()
        .filter(|(_, rule)| matches!(rule.target, Target::Extensions(_)))
        .map(|(index, _)| index)
        .collect();
    let table_viewport = viewport.inset(CARD_INSET);
    let rows: Vec<Row> = programs
        .iter()
        .enumerate()
        .map(|(place, &index)| {
            let rule = &settings.open_with[index];
            let list = match &rule.target {
                Target::Extensions(list) => list.join(" "),
                _ => String::new(),
            };
            let typed = shown(with.typing, TextField::ProgramExtensions(index), list);
            let extensions: View = text_box(
                typed.clone(),
                "rs toml",
                context
                    .callback(move |text: String| Msg::Edit(Edit::ProgramExtensions(index, text))),
            )
            .into();
            let path = shown(
                with.typing,
                TextField::ProgramPath(index),
                rule.program.path.clone(),
            );
            let program: View = with_browse(
                text_box(
                    path.clone(),
                    edit::NEW_PROGRAM,
                    context.callback(move |text: String| Msg::Edit(Edit::ProgramPath(index, text))),
                )
                .into(),
                ProgramBox::Program(index),
                context,
            );
            let args: View = text_box(
                rule.program.args.clone(),
                "%1",
                context.callback(move |text: String| Msg::Edit(Edit::ProgramArgs(index, text))),
            )
            .into();
            let actions: View = Stack::horizontal(space::XS)
                .child(
                    "up",
                    arrow_button(
                        true,
                        "Move up: of two lines with one extension, the first counts",
                        place > 0,
                        context.callback(move |()| Msg::Edit(Edit::MoveProgram(index, false))),
                    ),
                )
                .child(
                    "down",
                    arrow_button(
                        false,
                        "Move down",
                        place + 1 < programs.len(),
                        context.callback(move |()| Msg::Edit(Edit::MoveProgram(index, true))),
                    ),
                )
                .child(
                    "remove",
                    icon_button(
                        Symbol::Delete,
                        "Remove this program",
                        context.callback(move |()| Msg::Edit(Edit::RemoveProgram(index))),
                    ),
                )
                .into();
            let problems = problems(settings, index, &typed, &path);
            let detail = (!problems.is_empty()).then(|| {
                Stack::vertical(space::XS)
                    .children(
                        problems
                            .into_iter()
                            .enumerate()
                            .map(|(at, problem)| (at.to_string(), text::caption(problem))),
                    )
                    .into()
            });
            Row::new(
                format!("program-{index}"),
                vec![extensions, program, args, actions],
            )
            .detail(detail)
        })
        .collect();
    let table = Table::new(&COLUMNS)
        .empty_message("No program: every file opens with the one Windows has.")
        .rows(rows)
        .build(table_viewport);
    let mut warnings: Vec<(String, View)> = Vec::new();
    for (at, warning) in with
        .problems
        .on_screen(Screen::OpenWith)
        .into_iter()
        .enumerate()
    {
        warnings.push((format!("warning-{at}"), text::caption(warning).into()));
    }
    card()
        .content(
            Stack::vertical(space::M)
                .child(
                    "about",
                    text::caption(
                        "These files always open with the program on their line, without asking. \
                         Extensions are written without the dot, separated by spaces. A bare name such \
                         as y-dit is looked for next to Y-Plore first. Arguments: %1 is the file, %* all the \
                         files opened together, %d its \
                         folder, %n its name, %% a percent sign; empty, just the file. Of two lines with one extension, the first counts.",
                    ),
                )
                .child("table", table)
                .children(warnings)
                .child(
                    "add",
                    button(
                        "Add a program",
                        false,
                        true,
                        context.callback(|()| Msg::Edit(Edit::AddProgram)),
                    ),
                ),
        )
        .into()
}

/// The setting of one kind of file: a switch, and when it is on the program,
/// its arguments and whether to ask first.
fn fallback(
    which: Fallback,
    title: &str,
    description: &str,
    settings: &Settings,
    with: &OpenWithContext<'_>,
    viewport: Viewport,
    context: &ViewContext<ConfigApp>,
) -> View {
    let rule = settings
        .open_with
        .iter()
        .find(|rule| rule.target == which.target());
    let switch = switch(
        rule.is_some(),
        context.callback(move |on: bool| Msg::Edit(Edit::UseFallback(which, on))),
    );
    let mut stack =
        Stack::vertical(space::XS).child("switch", setting(title, description, switch, viewport));
    if let Some(rule) = rule {
        let path = shown(
            with.typing,
            TextField::FallbackPath(which),
            rule.program.path.clone(),
        );
        let fields = AutoGrid::new(170.0).max_columns(3).items([
            (
                "program",
                field(
                    "Program",
                    with_browse(
                        text_box(
                            path.clone(),
                            edit::NEW_PROGRAM,
                            context.callback(move |text: String| {
                                Msg::Edit(Edit::FallbackPath(which, text))
                            }),
                        )
                        .into(),
                        ProgramBox::Fallback(which),
                        context,
                    ),
                ),
            ),
            (
                "args",
                field(
                    "Arguments",
                    text_box(
                        rule.program.args.clone(),
                        "%1",
                        context.callback(move |text: String| {
                            Msg::Edit(Edit::FallbackArgs(which, text))
                        }),
                    ),
                ),
            ),
            (
                "confirm",
                field(
                    "Ask before opening",
                    switch_ask(rule.confirm, which, context),
                ),
            ),
        ]);
        stack = stack.child("fields", fields.build(viewport));
        let problems = path_problems(&path);
        if !problems.is_empty() {
            stack = stack.child(
                "problems",
                Stack::vertical(space::XS).children(
                    problems
                        .into_iter()
                        .enumerate()
                        .map(|(at, problem)| (at.to_string(), text::caption(problem))),
                ),
            );
        }
    }
    stack.into()
}

/// A program box that has a *Browse…* button beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProgramBox {
    /// The program of the `<program>` line at this place of `<open-with>`.
    Program(usize),
    /// The program of one of the two other kinds of file.
    Fallback(Fallback),
}

/// `program_box` with *Browse…* (a file dialog, as in the Y-Pop settings) at
/// its right.
fn with_browse(program_box: View, which: ProgramBox, context: &ViewContext<ConfigApp>) -> View {
    let browse = icon_button(
        Symbol::OpenFile,
        "Browse…",
        context.callback(move |()| Msg::BrowseProgram(which)),
    );
    Grid::new()
        .columns([GridLength::STAR, GridLength::Auto])
        .column_spacing(space::XS)
        .keyed_children(ypo_ui::layout::keyed_views([
            ("box", cell(program_box, 0, 0)),
            ("browse", cell(browse, 0, 1)),
        ]))
        .into()
}

/// The question's switch of a kind of file.
fn switch_ask(on: bool, which: Fallback, context: &ViewContext<ConfigApp>) -> View {
    switch(
        on,
        context.callback(move |on: bool| Msg::Edit(Edit::FallbackConfirm(which, on))),
    )
}

/// What is wrong with a program path as typed, one line each.
fn path_problems(path: &str) -> Vec<String> {
    let path = path.trim();
    if path.is_empty() {
        return vec!["⚠ No program: Y-Plore skips this line.".to_owned()];
    }
    // A bare name is looked for by Windows (and next to Y-Plore): only a
    // path can be checked here.
    if path.contains(['\\', '/']) && !Path::new(path).is_file() {
        return vec!["⚠ This program is not there: the file opens as Windows says.".to_owned()];
    }
    Vec::new()
}

/// What is wrong with the program at `index` of `settings.open_with`, in
/// y-plore's terms, one line each; `typed`: its extensions box's text,
/// `path`: its program box's.
pub fn problems(settings: &Settings, index: usize, typed: &str, path: &str) -> Vec<String> {
    let Some(OpenRule {
        target: Target::Extensions(list),
        ..
    }) = settings.open_with.get(index)
    else {
        return Vec::new();
    };
    let mut problems = Vec::new();
    let (_, bad) = edit::program_extensions(typed);
    if !bad.is_empty() {
        problems.push(format!(
            "⚠ Not an extension, left out: {}. Write rs, not *.rs or a.rs.",
            bad.join(" ")
        ));
    }
    if list.is_empty() {
        problems.push("⚠ No extension yet: Y-Plore skips this line.".to_owned());
    }
    let earlier: Vec<String> = list
        .iter()
        .filter(|extension| {
            settings.open_with[..index]
                .iter()
                .any(|rule| matches!(&rule.target, Target::Extensions(l) if l.contains(extension)))
        })
        .cloned()
        .collect();
    if !earlier.is_empty() {
        problems.push(format!(
            "⚠ Already in an earlier line, which counts: {}.",
            earlier.join(", ")
        ));
    }
    problems.extend(path_problems(path));
    problems
}

#[cfg(test)]
mod tests {
    use super::*;
    use y_plore::settings::edit::Draft;

    #[test]
    fn a_line_says_what_y_plore_would_skip_or_ignore() {
        let mut draft = Draft::from(Settings::parse(
            r#"<y-plore><open-with><program extensions="rs" path="y-dit"/></open-with></y-plore>"#,
        ));
        assert!(problems(&draft.settings, 0, "rs", "y-dit").is_empty());
        assert!(edit::apply(&mut draft, Edit::AddProgram));
        assert!(
            problems(&draft.settings, 1, "", "y-dit")[0].contains("No extension"),
            "a new line has no extension yet"
        );
        assert!(edit::apply(
            &mut draft,
            Edit::ProgramExtensions(1, "RS *.md *".into())
        ));
        let said = problems(&draft.settings, 1, "RS *.md *", "y-dit");
        assert!(said[0].contains("*"), "{said:?}");
        assert!(said[1].contains("rs"), "{said:?}");
        assert!(!path_problems("").is_empty());
    }

    #[test]
    fn the_edits_keep_comments_and_never_report_what_did_not_change() {
        let mut draft = Draft::from(Settings::parse(
            r#"<y-plore><open-with>
                <program extensions="a" path="x"/>
                <!-- mine -->
                <unknown path="y-dit"/>
                <program extensions="b" path="x"/>
            </open-with></y-plore>"#,
        ));
        // Programs move past the other kinds of rule, comments with them.
        assert!(edit::apply(&mut draft, Edit::MoveProgram(0, true)));
        let order: Vec<_> = draft
            .settings
            .open_with
            .iter()
            .map(|r| r.target.element())
            .collect();
        assert_eq!(order, ["unknown", "program", "program"]);
        assert!(draft.to_xml().contains("<!-- mine -->"));
        assert!(!edit::apply(&mut draft, Edit::MoveProgram(2, true)), "last");
        // A switch that is already so changes nothing; off takes the rule away.
        assert!(!edit::apply(
            &mut draft,
            Edit::UseFallback(Fallback::Unknown, true)
        ));
        assert!(!edit::apply(
            &mut draft,
            Edit::UseFallback(Fallback::NoExtension, false)
        ));
        assert!(edit::apply(
            &mut draft,
            Edit::UseFallback(Fallback::NoExtension, true)
        ));
        assert!(!edit::apply(
            &mut draft,
            Edit::FallbackConfirm(Fallback::NoExtension, true)
        ));
        assert!(edit::apply(
            &mut draft,
            Edit::FallbackConfirm(Fallback::NoExtension, false)
        ));
        assert!(edit::apply(
            &mut draft,
            Edit::UseFallback(Fallback::Unknown, false)
        ));
        let again = Settings::parse(&draft.to_xml());
        assert_eq!(again.settings.open_with, draft.settings.open_with);
        assert!(
            Edit::UseFallback(Fallback::Unknown, false)
                .undo_label(&draft.settings)
                .is_none()
        );
        // A path's trailing space is kept in the box, not in the file.
        assert!(edit::apply(
            &mut draft,
            Edit::ProgramPath(1, "C:\\a b ".into())
        ));
        assert_eq!(draft.settings.open_with[1].program.path, "C:\\a b");
        assert!(!path_problems(r"C:\no\such\program.exe").is_empty());
    }
}
