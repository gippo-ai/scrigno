//! A global allocator that wipes every block of memory when it is freed.
//!
//! Secrets leave copies behind that no wrapper type can reach: a `String` that grew and moved, the text egui keeps
//! for undo, serialisation buffers, intermediate values inside a key derivation, a clone made for display. When any of
//! them is freed, its bytes stay in the heap until something overwrites them, and swap, hibernation or a memory read can
//! find them. Wiping at the allocator covers all of them at once, whatever code made them, at the price of writing
//! zeros over each freed block (cheap next to everything else a window does).
//!
//! It does not touch memory that is still in use: a secret that is alive is as readable as ever, and keeping it from
//! being copied around is still up to the code (`Zeroizing`, `SecretText`). Growing a buffer moves it, and the default
//! `realloc` used here frees the old block through `dealloc`, so the old copy is wiped too.
#![allow(unsafe_code, reason = "implementing GlobalAlloc is unsafe by definition")]

use std::alloc::{GlobalAlloc, Layout, System};
use zeroize::Zeroize;

/// Wipes each block with volatile writes just before handing it back to the allocator `A`.
pub struct Wiping<A>(pub A);

/// The allocator the program uses.
pub type ZeroizingAlloc = Wiping<System>;

// SAFETY: every method defers to `A`, which upholds the `GlobalAlloc` contract. The one addition is writing zeros into
// a block that the caller has declared dead (`dealloc` is only called with a live block of that layout, once), so
// nothing that is still in use is touched.
unsafe impl<A: GlobalAlloc> GlobalAlloc for Wiping<A> {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: same contract as ours, passed through.
        unsafe { self.0.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        // SAFETY: same contract as ours, passed through.
        unsafe { self.0.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: the caller guarantees `ptr` is a live allocation of `layout.size()` bytes made by this allocator, and
        // gives it up here, so writing to all of it is allowed; the volatile writes cannot be optimised away.
        unsafe {
            std::slice::from_raw_parts_mut(ptr, layout.size()).zeroize();
            self.0.dealloc(ptr, layout);
        }
    }
    // `realloc` is left to the default: allocate, copy, `dealloc` the old block (which wipes it).
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// An allocator that records whether any block it is given back still holds a non-zero byte.
    struct Probe {
        freed: AtomicUsize,
        dirty: AtomicUsize,
    }

    // SAFETY: defers to `System`; `dealloc` only reads the block it is about to free.
    unsafe impl GlobalAlloc for Probe {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            // SAFETY: passed through.
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: `ptr` is a live block of `layout.size()` bytes until freed below.
            let bytes = unsafe { std::slice::from_raw_parts(ptr, layout.size()) };
            self.freed.fetch_add(1, Ordering::SeqCst);
            if bytes.iter().any(|b| *b != 0) {
                self.dirty.fetch_add(1, Ordering::SeqCst);
            }
            // SAFETY: passed through.
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    fn probe() -> Wiping<Probe> {
        Wiping(Probe {
            freed: AtomicUsize::new(0),
            dirty: AtomicUsize::new(0),
        })
    }

    #[test]
    fn a_freed_block_is_zero_when_it_reaches_the_allocator_below() {
        let a = probe();
        let layout = Layout::from_size_align(256, 8).unwrap();
        // SAFETY: a fresh block of `layout`, written within its bounds, freed once with the same layout.
        unsafe {
            let p = a.alloc(layout);
            assert!(!p.is_null());
            std::ptr::write_bytes(p, 0xAA, 256);
            a.dealloc(p, layout);
        }
        assert_eq!(a.0.freed.load(Ordering::SeqCst), 1);
        assert_eq!(a.0.dirty.load(Ordering::SeqCst), 0, "a secret was handed back unwiped");
    }

    #[test]
    fn growing_a_buffer_wipes_the_old_copy_and_keeps_the_contents() {
        let a = probe();
        let small = Layout::from_size_align(32, 8).unwrap();
        // SAFETY: `p` is a live block of `small`; `realloc` consumes it and returns a live block of 4096 bytes, which is
        // then freed once with the matching layout.
        unsafe {
            let p = a.alloc(small);
            for i in 0..32 {
                p.add(i).write(i as u8 + 1);
            }
            let q = a.realloc(p, small, 4096);
            assert!(!q.is_null());
            for i in 0..32 {
                assert_eq!(q.add(i).read(), i as u8 + 1, "contents survive the move");
            }
            a.dealloc(q, Layout::from_size_align(4096, 8).unwrap());
        }
        assert_eq!(a.0.freed.load(Ordering::SeqCst), 2, "the old block and the new one");
        assert_eq!(
            a.0.dirty.load(Ordering::SeqCst),
            0,
            "the old copy was wiped on the move"
        );
    }

    #[test]
    fn ordinary_collections_work_through_it() {
        // the whole test binary runs on this allocator; this one exercises the paths a program uses most
        let mut v: Vec<String> = (0..2000).map(|i| format!("segreto-{i}")).collect();
        v.retain(|s| s.len() % 2 == 0);
        let joined = v.join(",");
        assert!(joined.starts_with("segreto-10"));
        let boxed: Box<[u8]> = vec![7u8; 100_000].into_boxed_slice();
        assert_eq!(boxed.iter().map(|b| *b as usize).sum::<usize>(), 700_000);
    }
}
