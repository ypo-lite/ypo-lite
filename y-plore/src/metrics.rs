//! What the spikes measure: this process's memory, as Task Manager shows it.
//!
//! * **Private working set**: Task Manager's "Memory" column. Pages only this
//!   process uses, currently resident. The number the design's targets use.
//! * **Working set**: the same plus resident shared pages (system DLLs, mapped
//!   once for every process that loads them).
//! * **Private bytes** (commit): everything this process allocated, resident
//!   or not. Trimming the working set does not change it.

use windows::Win32::System::ProcessStatus::{
    EmptyWorkingSet, GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows::Win32::System::Threading::GetCurrentProcess;

#[derive(Clone, Copy, Default, Debug)]
pub struct Memory {
    pub private_working_set: usize,
    pub working_set: usize,
    pub private_bytes: usize,
}

pub fn memory() -> Memory {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // SAFETY: the EX2 structure starts with the base one and `cb` says which.
    let ok = unsafe {
        GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters as *mut _ as *mut PROCESS_MEMORY_COUNTERS,
            counters.cb,
        )
    };
    if ok.is_err() {
        return Memory::default();
    }
    Memory {
        private_working_set: counters.PrivateWorkingSetSize,
        working_set: counters.WorkingSetSize,
        private_bytes: counters.PrivateUsage,
    }
}

/// `EmptyWorkingSet` on this process: shows what the process needs once
/// start-up pages are gone. Cosmetic (see `y_core::memory`), for measuring.
pub fn trim() {
    // SAFETY: the pseudo-handle of the current process.
    let _ = unsafe { EmptyWorkingSet(GetCurrentProcess()) };
}

/// How many DLLs (and the exe) this process has loaded: what a shell menu's
/// extensions add, and what `CoFreeUnusedLibraries` may take back.
pub fn module_count() -> usize {
    use windows::Win32::Foundation::HMODULE;
    use windows::Win32::System::ProcessStatus::EnumProcessModules;
    let mut modules = [HMODULE::default(); 1024];
    let mut needed = 0u32;
    // SAFETY: a buffer of the announced size.
    let ok = unsafe {
        EnumProcessModules(
            GetCurrentProcess(),
            modules.as_mut_ptr(),
            size_of_val(&modules) as u32,
            &mut needed,
        )
    };
    if ok.is_err() {
        return 0;
    }
    needed as usize / size_of::<HMODULE>()
}

pub fn mb(bytes: usize) -> String {
    format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
}

impl Memory {
    pub fn summary(&self) -> String {
        format!(
            "private WS {} · WS {} · private bytes {}",
            mb(self.private_working_set),
            mb(self.working_set),
            mb(self.private_bytes)
        )
    }
}
