//! Text for Win32 calls: Rust strings are UTF-8, Windows functions take
//! UTF-16.
//!
//! A counted string (a function that also takes the length) needs no helper:
//! `text.encode_utf16().collect::<Vec<u16>>()` says what it does. For a
//! `PCWSTR` argument, `windows::core::HSTRING::from(text)` is usually the
//! simplest; [`wide`] is for when a plain `Vec<u16>` is wanted, to put in a
//! structure or to hand to an API that keeps a pointer for a while.

/// A NUL-terminated UTF-16 copy of `text`, for a `PCWSTR`. The vector must
/// outlive the call it is handed to.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// `folder` and the name of an entry in it: the path of that entry, one `\`
/// between them (`C:\` has its own already).
pub fn join_path(folder: &str, name: &str) -> String {
    let mut path = folder.to_string();
    if !path.ends_with('\\') {
        path.push('\\');
    }
    path.push_str(name);
    path
}

/// Replaces `%NAME%` with the environment variable, leaving an unset one as
/// written: a path with a stray `%` in it is better shown back intact than
/// silently emptied.
pub fn expand_env(text: &str) -> String {
    let mut expanded = String::with_capacity(text.len());
    let mut rest = text;

    while let Some(start) = rest.find('%') {
        expanded.push_str(&rest[..start]);
        let after = &rest[start + 1..];

        match after.find('%') {
            Some(end) => {
                match std::env::var(&after[..end]) {
                    Ok(value) => expanded.push_str(&value),
                    Err(_) => expanded.push_str(&rest[start..=start + end + 1]),
                }
                rest = &after[end + 1..];
            }
            None => {
                expanded.push_str(&rest[start..]);
                return expanded;
            }
        }
    }

    expanded.push_str(rest);
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_environment_variables_in_a_path() {
        // SAFETY: no other test of this crate reads or writes this variable.
        unsafe { std::env::set_var("Y_CORE_TEST_DIR", "C:/somewhere") };

        assert_eq!(
            expand_env("%Y_CORE_TEST_DIR%/app.xml"),
            "C:/somewhere/app.xml"
        );
        assert_eq!(
            expand_env("%Y_CORE_SURELY_UNSET%/x"),
            "%Y_CORE_SURELY_UNSET%/x"
        );
        assert_eq!(expand_env("50% done"), "50% done");
        assert_eq!(expand_env("100%"), "100%");
        assert_eq!(expand_env("plain"), "plain");
    }
}
