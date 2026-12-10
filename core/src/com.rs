//! COM, which the shell's interfaces (shortcuts, file dialogs, item images,
//! the apps folder) need on the thread that calls them.

use std::cell::Cell;

use windows::Win32::Foundation::RPC_E_CHANGED_MODE;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};

thread_local! {
    /// This thread is known to be in an apartment.
    static IN_APARTMENT: Cell<bool> = const { Cell::new(false) };
}

/// Makes sure the calling thread is in a COM apartment: a single-threaded
/// one if it had none yet. Cheap after the first call on a thread.
///
/// Never undone (no `CoUninitialize`): the apartment lasts as long as the
/// thread, and Windows tears it down when the thread ends. Leaving it early
/// would break any shell object still alive on the thread.
pub fn ensure_apartment() {
    if IN_APARTMENT.get() {
        return;
    }
    // SAFETY: no reserved pointer; the call only affects this thread.
    let result = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    // S_FALSE ("already initialised") is a success; RPC_E_CHANGED_MODE
    // ("by someone else, differently") still means there is an apartment.
    if result.is_ok() || result == RPC_E_CHANGED_MODE {
        IN_APARTMENT.set(true);
    }
}
