// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Giving memory back to Windows when the window is out of sight.

use windows::Win32::System::Memory::{GetProcessHeap, HEAP_FLAGS, HeapCompact, HeapOptimizeResources, HeapSetInformation};
use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
use windows::Win32::System::Threading::GetCurrentProcess;

/// `quiet`: no music plays. (Only then is everything let go of: while a song plays, what it needs would have to
/// be read back in, which can be heard on a PC that's short of memory.)
pub fn give_back(quiet: bool) {
    unsafe {
        if let Ok(h) = GetProcessHeap() {
            HeapCompact(h, HEAP_FLAGS(0));
        }
        if quiet {
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
    }
}

/// What was needed for a moment (a page coming in, a song before this one) goes back to Windows. Nothing that's in use
/// is touched, so music can play on; still, not on the window's thread.
/// (Said often, it's done once, when things have calmed down.)
pub fn tidy() {
    static SOON: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SOON.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    #[repr(C)]
    struct Optimize {
        version: u32,
        flags: u32,
    }
    std::thread::spawn(|| unsafe {
        std::thread::sleep(std::time::Duration::from_secs(2));
        SOON.store(false, std::sync::atomic::Ordering::SeqCst);
        let how = Optimize { version: 1, flags: 0 };
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of::<Optimize>());
        if let Ok(h) = GetProcessHeap() {
            HeapCompact(h, HEAP_FLAGS(0));
        }
    });
}

/// The memory that's only Yield's, in bytes: what Task Manager shows.
pub fn private() -> usize {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    m.cb = n;
    unsafe {
        let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS, n);
    }
    m.PrivateWorkingSetSize
}
