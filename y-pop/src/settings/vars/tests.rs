use super::*;

fn load(text: &str) -> Settings {
    Settings::load_str(text, &mut Vec::<Variable>::new()).expect("valid")
}

fn builtins() -> Vec<Variable> {
    vec![Variable {
        name: "win".into(),
        value: r"C:\Windows".into(),
    }]
}

fn var(settings: &Settings, index: usize) -> &Var {
    match &settings.variables[index] {
        VarEntry::Var(var) => var,
        VarEntry::Comment(_) => panic!("a comment"),
    }
}

const FILE: &str = r#"<y-pop>
    <variables>
        <var name="docs" value="%mydocs%"/>
        <var name="notes" value="%docs%\notes"/>
        <var name="again" value="%docs%\again;%docs%"/>
    </variables>
    <group name="%docs% group">
        <app name="Notes" exe="%notes%\n.exe" param="%docs%"/>
        <app name="Unknown" exe="%nothing%\x.exe"/>
    </group>
</y-pop>"#;

fn with_vars(vars: &str) -> Settings {
    load(&format!(
        "<y-pop><variables>{vars}</variables><group name=\"g\"/></y-pop>"
    ))
}

#[test]
fn tokenize_uses_a_builtin_at_a_folder_boundary() {
    let settings = with_vars("");
    assert_eq!(
        settings.tokenize(r"c:\windows\system32\a.exe", &mut builtins()),
        Some(r"%win%\system32\a.exe".to_owned())
    );
    assert_eq!(
        settings.tokenize(r"C:\Windows", &mut builtins()),
        Some("%win%".to_owned())
    );
    assert_eq!(
        settings.tokenize(r"C:\WindowsApps\a.exe", &mut builtins()),
        None
    );
    assert_eq!(settings.tokenize(r"D:\x\a.exe", &mut builtins()), None);
}

#[test]
fn tokenize_prefers_the_longest_folder_then_the_files_own_variable() {
    let settings = with_vars(
        r#"<var name="tools" value="%win%\System32"/><var name="sys" value="C:\Windows\System32"/>"#,
    );
    // Same folder twice: the file's own variable (the later one here).
    assert_eq!(
        settings.tokenize(r"C:\Windows\System32\cmd.exe", &mut builtins()),
        Some(r"%sys%\cmd.exe".to_owned())
    );
    // Only the shorter folder applies.
    assert_eq!(
        settings.tokenize(r"C:\Windows\Fonts", &mut builtins()),
        Some(r"%win%\Fonts".to_owned())
    );
}

#[test]
fn tokenize_leaves_tokens_and_relative_values_alone() {
    let settings = with_vars(r#"<var name="short" value="x"/>"#);
    assert_eq!(settings.tokenize(r"%win%\a.exe", &mut builtins()), None);
    assert_eq!(settings.tokenize(r"x\a.exe", &mut builtins()), None);
    assert_eq!(settings.tokenize("", &mut builtins()), None);
}

#[test]
fn references_follow_the_readers_pairing() {
    assert_eq!(references(r"%win%\a\%docs%"), ["win", "docs"]);
    // Two stray percent signs still pair up — exactly as `expand` reads them.
    assert_eq!(references("100% sure, 50%"), [" sure, 50"]);
    assert_eq!(references("only 50%"), Vec::<&str>::new());
    assert_eq!(references("%%"), Vec::<&str>::new());
    assert_eq!(references("no tokens"), Vec::<&str>::new());
    assert_eq!(references("%a%%b%"), ["a", "b"]);
}

#[test]
fn renaming_a_reference_rewrites_only_that_name() {
    assert_eq!(
        rename_references(r"%docs%\x;%docsx%", "docs", "d").as_deref(),
        Some(r"%d%\x;%docsx%")
    );
    assert_eq!(rename_references("100% %docs", "docs", "d"), None);
    assert_eq!(rename_references("none", "docs", "d"), None);
}

#[test]
fn users_are_items_and_later_variables() {
    let settings = load(FILE);
    let users = settings.variable_users(0);
    // `notes`' and `again`' values, the group's name, the app's param.
    assert_eq!(users.len(), 4, "{users:?}");
    assert!(users.contains(&UsedIn::Variable { index: 1 }));
    assert!(users.contains(&UsedIn::Variable { index: 2 }));
    assert!(
        users
            .iter()
            .any(|u| matches!(u, UsedIn::Item { field: "name", .. }))
    );
    assert!(
        users
            .iter()
            .any(|u| matches!(u, UsedIn::Item { field: "param", .. }))
    );

    assert_eq!(settings.variable_users(1).len(), 1);
    assert!(settings.variable_users(2).is_empty());
}

#[test]
fn a_redefinition_takes_over_the_later_users() {
    let settings = load(
        r#"<y-pop><variables>
            <var name="x" value="1"/>
            <var name="y" value="%x%"/>
            <var name="x" value="2"/>
            <var name="z" value="%x%"/>
        </variables><app name="A" exe="%x%"/></y-pop>"#,
    );
    // Only `y` still sees the first `x`; `z` and the item see the second.
    assert_eq!(settings.variable_users(0), [UsedIn::Variable { index: 1 }]);
    let second = settings.variable_users(2);
    assert_eq!(second.len(), 2);
    assert!(second.contains(&UsedIn::Variable { index: 3 }));
}

#[test]
fn a_value_is_resolved_against_the_builtins_and_what_is_above() {
    let settings = load(FILE);
    let mut builtins = vec![Variable {
        name: "mydocs".into(),
        value: r"C:\Users\me\Documents".into(),
    }];
    assert_eq!(
        settings.resolved_value(0, &mut builtins),
        r"C:\Users\me\Documents"
    );
    assert_eq!(
        settings.resolved_value(1, &mut builtins),
        r"C:\Users\me\Documents\notes"
    );
    assert_eq!(
        settings.resolved_value(2, &mut builtins),
        r"C:\Users\me\Documents\again;C:\Users\me\Documents"
    );
}

#[test]
fn a_reference_to_something_below_is_left_as_written() {
    let settings = load(
        r#"<y-pop><variables><var name="a" value="%b%"/><var name="b" value="x"/></variables></y-pop>"#,
    );
    assert_eq!(settings.resolved_value(0, &mut builtins()), "%b%");
    assert!(settings.variable_users(1).is_empty());
}

#[test]
fn renaming_rewrites_every_user_and_nothing_else() {
    let mut settings = load(FILE);
    let rewritten = settings.rename_variable(0, "documents").expect("fine");
    assert_eq!(rewritten, 4);
    assert_eq!(var(&settings, 0).name, "documents");
    assert_eq!(var(&settings, 1).value, r"%documents%\notes");

    let written = settings.to_xml();
    assert!(written.contains(r#"name="%documents% group""#), "{written}");
    assert!(written.contains(r#"param="%documents%""#), "{written}");
    // `%notes%` and the unknown token are not `docs`.
    assert!(written.contains(r#"exe="%notes%\n.exe""#));
    assert!(written.contains(r#"exe="%nothing%\x.exe""#));
    assert!(!written.contains("%docs%"));

    // y-pop reads the renamed file to the same menus.
    let before = crate::config::load_str(
        FILE,
        &mut vec![Variable {
            name: "mydocs".into(),
            value: "D".into(),
        }],
    )
    .expect("ok");
    let after = crate::config::load_str(
        &written,
        &mut vec![Variable {
            name: "mydocs".into(),
            value: "D".into(),
        }],
    )
    .expect("ok");
    let dump = |tree: &crate::model::ConfigTree| -> Vec<String> {
        tree.all_nodes()
            .map(|id| format!("{:?}", tree.node(id)))
            .collect()
    };
    assert_eq!(dump(&before), dump(&after));
}

#[test]
fn a_bad_name_changes_nothing() {
    let mut settings = load(FILE);
    let before = settings.to_xml();
    assert_eq!(settings.rename_variable(0, ""), Err(NameError::Empty));
    assert_eq!(settings.rename_variable(0, "  "), Err(NameError::Empty));
    assert_eq!(settings.rename_variable(0, "a%b"), Err(NameError::Invalid));
    assert_eq!(settings.rename_variable(0, " a"), Err(NameError::Invalid));
    assert_eq!(settings.rename_variable(0, "notes"), Err(NameError::Taken));
    assert_eq!(
        settings.rename_variable(0, "docs"),
        Ok(0),
        "its own name is fine"
    );
    assert_eq!(settings.to_xml(), before);
}

#[test]
fn new_variables_get_fresh_names() {
    let mut settings = load(FILE);
    let first = settings.add_variable();
    let second = settings.add_variable();
    assert_eq!((first, second), (3, 4));
    assert_eq!(var(&settings, 3).name, "variable");
    assert_eq!(var(&settings, 4).name, "variable2");
}

#[test]
fn entries_move_one_step_and_refuse_the_ends() {
    let mut settings = load(FILE);
    assert!(settings.move_variable_entry(1, true));
    assert_eq!(var(&settings, 0).name, "notes");
    assert!(!settings.move_variable_entry(0, true));
    assert!(!settings.move_variable_entry(2, false));
    assert!(!settings.move_variable_entry(9, true));
}
