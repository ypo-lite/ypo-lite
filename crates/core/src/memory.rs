//! Working set trimming.
//!
//! Read this before reaching for it: trimming does **not** free memory. It
//! unmaps pages from the process working set and hands them to the standby
//! list, so Task Manager's "Memory" column drops — but the commit charge is
//! unchanged, and every page that is touched again comes back through a page
//! fault, possibly a hard one from the pagefile.
//!
//! That makes periodic trimming a net loss: it buys a cosmetic number and pays
//! for it in faults, forever. The one defensible use is a *single* call once
//! start-up is over, on a process that then sits idle for a long time: CRT
//! initialisation, DLL relocation and resource loading touch pages that are
//! never read again, and there is no reason to keep them resident for hours.
//! [`crate::app::run`] does exactly that, once.
//!
//! Windows already does this on its own under memory pressure, so treat it as
//! an optimisation for how the app *looks* while idle, not for how much memory
//! it actually costs the system.

use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::core::Result;

/// Bytes of this process currently resident — the "Memory" column of Task
/// Manager. For showing to a user, not for deciding anything: see the module
/// doc for how little it says about what the process actually costs.
pub fn working_set_bytes() -> Option<usize> {
    let mut counters = PROCESS_MEMORY_COUNTERS::default();
    let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe { GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, size) }
        .ok()
        .map(|()| counters.WorkingSetSize)
}

/// Has the process's heaps give the system back what they keep of the memory
/// freed. Unlike [`trim_working_set`] this lowers what the process really
/// costs: for when something that took much is over, not on a timer that
/// repeats.
pub fn release_free_memory() -> Result<()> {
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: its version (1), then no flags.
    let what = [1u32, 0];
    // SAFETY: the structure this class takes; no heap named means all.
    unsafe {
        HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some(what.as_ptr().cast()),
            size_of_val(&what),
        )
    }
}

/// Releases the pages touched during start-up from the working set.
///
/// Prefer this over `SetProcessWorkingSetSize` with explicit limits: passing
/// a minimum like 100 KB sets a *quota* rather than performing a one-off trim,
/// and a process kept under an artificially low quota faults continuously.
/// `EmptyWorkingSet` is the documented way to say "trim now, once".
pub fn trim_working_set() -> Result<()> {
    unsafe { EmptyWorkingSet(GetCurrentProcess()) }
}
