//! What Y-View and its settings app know of each other. One thing is said:
//! "read `y-view.xml` again", after a save, to every Y-View window (each is a
//! process of its own), by a registered message, as `y_coustic::ipc` does.

use std::sync::OnceLock;

use y_core::single_instance;

/// The class of Y-View's windows.
pub const CLASS: &str = "YpoLite.YView";

/// The settings app's executable, looked for next to `y-view.exe`.
pub const CONFIG_EXE: &str = "y-view-config.exe";

/// The settings app's single-instance mutex name.
pub const CONFIG_INSTANCE: &str = "YpoLite.YViewConfig";

/// The settings app's window title: what a second launch finds the open one by.
pub const CONFIG_TITLE: &str = "Y-View - Configuration";

/// The registered message that asks a window to read its settings again.
pub fn reload_message() -> u32 {
    static MESSAGE: OnceLock<u32> = OnceLock::new();
    *MESSAGE.get_or_init(|| single_instance::broadcast_message(&format!("{CLASS}.Reload")))
}

/// Asks every open Y-View to read `y-view.xml` again. Returns whether there was
/// one to ask; each keeps its settings and says why if the file is broken.
pub fn request_reload() -> bool {
    if !single_instance::window_exists(CLASS) {
        return false;
    }
    single_instance::notify_running_instance(reload_message());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reload_message_is_registered_and_stable() {
        assert_ne!(reload_message(), 0);
        assert_eq!(reload_message(), reload_message());
    }
}
