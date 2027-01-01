// SPDX-FileCopyrightText: 2026 YesD3v
// SPDX-License-Identifier: LicenseRef-Yield-1.0

//! Giving memory back to Linux when the window is out of sight.

use std::sync::atomic::{AtomicBool, Ordering};

/// Before anything else: a dozen threads don't each get a heap of their own (glibc would, and hardly ever gives any of
/// them back).
pub fn start() {
    #[cfg(target_env = "gnu")]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 2);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 256 << 10);
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 << 10);
    }
}

fn trim() {
    #[cfg(target_env = "gnu")]
    unsafe { libc::malloc_trim(0) };
}

/// What isn't in use goes back. (It's the same whether music plays or not: nothing that is in use is touched.)
pub fn give_back(_quiet: bool) {
    trim();
}

/// (Linux shares its time out well enough by itself, and what's done here rests now and then.)
pub fn step_back() {}

/// What was needed for a moment (a page coming in, a song before this one) goes back, once things have calmed down; not
/// on the window's thread.
pub fn tidy() {
    static SOON: AtomicBool = AtomicBool::new(false);
    if SOON.swap(true, Ordering::SeqCst) {
        return;
    }
    crate::care::later(std::time::Duration::from_secs(2), || {
        SOON.store(false, Ordering::SeqCst);
        trim();
    });
}

/// All that isn't in use goes.
pub fn broom() {
    trim();
}

/// (What's in use is never taken out here, so there's nothing to be careful about.)
pub fn short() -> bool {
    false
}

/// The memory that's only Yield's, in bytes: what a system monitor shows.
pub fn private() -> usize {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let line = |name: &str| status.lines().find_map(|l| l.strip_prefix(name)?.trim().trim_end_matches(" kB").parse::<usize>().ok());
    line("RssAnon:").unwrap_or(0) * 1024
}
