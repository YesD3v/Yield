// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Keeping small. What isn't in use is given back when the window goes out of sight, and while it's open a broom goes
//! through now and then (care.rs says when): more than half of what a program with a window takes is only touched once,
//! while it starts or a page opens, and then never again.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::System::Memory::*;
use windows::Win32::System::ProcessStatus::{EmptyWorkingSet, PSAPI_WORKING_SET_EX_INFORMATION, QueryWorkingSetEx};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{GetCurrentProcess, GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};

/// `quiet`: no music plays. (Only then is everything let go of at once: while a song plays, what it needs would have to
/// be read back in, which can be heard on a PC that's short of memory.)
pub fn give_back(quiet: bool) {
    unsafe {
        crate::HEAP.tidy();
        if let Ok(h) = GetProcessHeap() {
            HeapCompact(h, HEAP_FLAGS(0));
        }
        if quiet {
            let _ = EmptyWorkingSet(GetCurrentProcess());
        }
    }
}

/// This thread does something nobody waits for: everything else goes first.
pub fn step_back() {
    unsafe { let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST); }
}

/// What was needed for a moment (a page coming in, a song before this one) goes back to Windows. Nothing that's in use
/// is touched, so music can play on; still, not on the window's thread.
/// (Said often, it's done once, when things have calmed down.)
pub fn tidy() {
    static SOON: AtomicBool = AtomicBool::new(false);
    if SOON.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::care::later(Duration::from_secs(2), || {
        SOON.store(false, Ordering::SeqCst);
        compact();
    });
}

/// The heaps give back what's free in them: Yield's own, and the one that Windows' libraries share.
fn compact() {
    #[repr(C)]
    struct Optimize {
        version: u32,
        flags: u32,
    }
    crate::HEAP.tidy();
    let how = Optimize { version: 1, flags: 0 };
    unsafe {
        let _ = HeapSetInformation(None, HeapOptimizeResources, Some(&how as *const _ as _), size_of::<Optimize>());
        if let Ok(h) = GetProcessHeap() {
            HeapCompact(h, HEAP_FLAGS(0));
        }
    }
}

/// The memory that's only Yield's, in bytes: what Task Manager shows.
pub fn private() -> usize {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX2};
    let mut m = PROCESS_MEMORY_COUNTERS_EX2::default();
    let n = size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32;
    m.cb = n;
    unsafe {
        let me = &mut m as *mut _ as *mut PROCESS_MEMORY_COUNTERS;
        if !K32GetProcessMemoryInfo(GetCurrentProcess(), me, n).as_bool() || m.PrivateWorkingSetSize == 0 {
            // (Before late 2023 Windows didn't tell how much of it is shared: then it's all of it.)
            let _ = K32GetProcessMemoryInfo(GetCurrentProcess(), me, size_of::<PROCESS_MEMORY_COUNTERS>() as u32);
            return m.WorkingSetSize;
        }
    }
    m.PrivateWorkingSetSize
}

// ---------------------------------------------------------------- the broom

/// The PC has hardly any memory left. What's taken out then may really be gone to the disk by the time it's needed, and
/// music could stumble over it.
pub fn short() -> bool {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    unsafe { GlobalMemoryStatusEx(&mut m) }.is_ok() && m.ullAvailPhys < (m.ullTotalPhys / 16).min(700 << 20)
}

/// All that isn't needed goes. Takes a few seconds, and has a thread of its own.
pub fn broom() {
    compact();
    sweep();
}

const PAGE: usize = 4096;
const SLICE: usize = 64;

/// Takes all that's Yield's alone out of its hands, a small slice at a time. What's needed is back the moment it's
/// touched (Windows only marked it), and so little at once that no frame and no sound comes late. What nobody touches
/// stays out, and its memory is free for others.
fn sweep() {
    let writable = PAGE_READWRITE.0 | PAGE_WRITECOPY.0 | PAGE_EXECUTE_READWRITE.0;
    let (mut at, mut m) = (0usize, MEMORY_BASIC_INFORMATION::default());
    while unsafe { VirtualQuery(Some(at as _), &mut m, size_of::<MEMORY_BASIC_INFORMATION>()) } != 0 {
        let (start, end) = (m.BaseAddress as usize, m.BaseAddress as usize + m.RegionSize);
        // (Programs and libraries themselves are shared with everyone who uses them, but each has pages that were filled in
        // for Yield alone while it was loaded, and only read since: where everything is that it calls elsewhere.)
        let ours = m.Protect.0 & writable != 0 && (m.Type == MEM_PRIVATE || m.Type == MEM_IMAGE) || m.Protect == PAGE_READONLY && m.Type == MEM_IMAGE;
        if m.State == MEM_COMMIT && ours && m.Protect.0 & PAGE_GUARD.0 == 0 {
            for slice in (start..end).step_by(SLICE * PAGE) {
                if lift(slice, ((end - slice) / PAGE).min(SLICE)) {
                    std::thread::sleep(Duration::from_millis(4));
                }
            }
        }
        at = end;
    }
}

/// False if none of it was there.
fn lift(at: usize, pages: usize) -> bool {
    let mut p = [PSAPI_WORKING_SET_EX_INFORMATION::default(); SLICE];
    for (i, p) in p[..pages].iter_mut().enumerate() {
        p.VirtualAddress = (at + i * PAGE) as _;
    }
    if unsafe { QueryWorkingSetEx(GetCurrentProcess(), p.as_mut_ptr() as _, (pages * size_of::<PSAPI_WORKING_SET_EX_INFORMATION>()) as u32) }.is_err() {
        return false;
    }
    // Here, ours alone, and not held in place by somebody who knows why.
    let ours = |p: &PSAPI_WORKING_SET_EX_INFORMATION| {
        let f = unsafe { p.VirtualAttributes.Flags };
        f & 1 != 0 && f & (1 << 15 | 1 << 22) == 0
    };
    let (mut any, mut i) = (false, 0);
    while i < pages {
        let n = p[i..pages].iter().take_while(|p| ours(p)).count();
        if n > 0 {
            // (Letting go of what was never held in place takes it out of the working set: that's how it's documented.)
            let _ = unsafe { VirtualUnlock((at + i * PAGE) as _, n * PAGE) };
            any = true;
        }
        i += n + 1;
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What's swept away is still there, to the last byte, and only comes back when it's touched.
    #[test]
    fn the_broom_loses_nothing() {
        let long = 24 << 20;
        let mut v: Vec<u8> = (0..long).map(|i| (i * 31 % 251) as u8).collect();
        let before = private();
        sweep();
        let after = private();
        assert!(after + (16 << 20) < before, "{before} -> {after}");
        assert!(v.iter().enumerate().all(|(i, b)| *b == (i * 31 % 251) as u8));
        v[7] = 1;
        assert!(private() > after + (16 << 20), "it's back once it's needed");
    }
}
