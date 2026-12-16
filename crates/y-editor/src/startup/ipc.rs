//! What the editor and its settings app say to each other, in the library so
//! that both say it the same way. Their names are in [`crate::identity::names`]. Same
//! design as `y_coustic::ipc`: one registered window message, broadcast.
//!
//! One thing so far: "reload the settings file and the themes", sent after a
//! save. Every window of the editor takes it, since each has its own copy of
//! the settings.

use std::sync::OnceLock;

use y_core::single_instance;

use crate::identity::names;

/// The registered message that asks a window of the editor to read its settings
/// again. Same id in every process that asks for it.
pub fn reload_message() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(|| {
        single_instance::broadcast_message(&format!("{}.Reload", names::get().main_class))
    })
}

/// Whether a window of the editor is open in this session.
pub fn is_running() -> bool {
    single_instance::window_exists(names::get().main_class)
}

/// Asks every window of the editor to reload. Returns whether there was one
/// to ask, not whether it succeeded: the editor keeps its settings and says
/// what is wrong with a broken file itself.
pub fn request_reload() -> bool {
    let running = is_running();
    if running {
        single_instance::notify_running_instance(reload_message());
    }
    running
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reload_message_is_registered_and_stable() {
        let message = reload_message();
        assert_ne!(message, 0);
        assert_eq!(message, reload_message());
    }
}
