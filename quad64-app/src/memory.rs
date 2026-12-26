#[cfg(all(target_os = "linux", target_env = "gnu"))]
mod allocator {
    const LEAST_MAPPED_BYTES: libc::c_int = 1024 * 1024;
    const TRIM_THRESHOLD: libc::c_int = 64 * 1024 * 1024;
    const MOST_UNUSED_BYTES: usize = 32 * 1024 * 1024;
    const MOST_ARENAS: libc::c_int = 4;

    pub fn keep_small() {
        unsafe {
            libc::mallopt(libc::M_MMAP_THRESHOLD, LEAST_MAPPED_BYTES);
            libc::mallopt(libc::M_TRIM_THRESHOLD, TRIM_THRESHOLD);
            libc::mallopt(libc::M_ARENA_MAX, MOST_ARENAS);
        }
    }

    pub fn release_unused() {
        unsafe {
            if libc::mallinfo2().fordblks > MOST_UNUSED_BYTES {
                libc::malloc_trim(0);
            }
        }
    }
}

#[cfg(not(all(target_os = "linux", target_env = "gnu")))]
mod allocator {
    pub fn keep_small() {}

    pub fn release_unused() {}
}

/// By default glibc keeps most of what the largest level needed. To be called before other threads start.
pub use allocator::keep_small;
pub use allocator::release_unused;
