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
