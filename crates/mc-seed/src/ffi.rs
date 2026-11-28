//! The only `unsafe` in the crate: raw declarations and an owning handle.
//! Every argument is range-checked by the caller in `lib.rs`.

use std::ffi::{c_char, c_int, CStr};
use std::ptr::NonNull;

#[repr(C)]
struct McsWorld {
    _opaque: [u8; 0],
}

extern "C" {
    fn mcs_new(version: c_int, dim: c_int, seed: u64) -> *mut McsWorld;
    fn mcs_free(w: *mut McsWorld);
    fn mcs_biome_at_quart(w: *const McsWorld, qx: c_int, qy: c_int, qz: c_int) -> c_int;
    fn mcs_biome_name(version: c_int, id: c_int) -> *const c_char;
    fn mcs_region_chunks(version: c_int, code: c_int) -> c_int;
    fn mcs_structure_in_region(w: *mut McsWorld, code: c_int, rx: c_int, rz: c_int, x: *mut c_int, z: *mut c_int) -> c_int;
    fn mcs_strongholds(w: *mut McsWorld, xz: *mut c_int, n: c_int) -> c_int;
}

/// Owns one C generator. Not `Send`/`Sync` (raw pointer), which is intended.
pub(crate) struct Handle(NonNull<McsWorld>);

impl Handle {
    pub fn new(version: i32, dim: i32, seed: u64) -> Option<Handle> {
        // SAFETY: plain integers; C returns NULL for unknown version/dimension or OOM.
        NonNull::new(unsafe { mcs_new(version, dim, seed) }).map(Handle)
    }

    pub fn biome_at_quart(&self, qx: i32, qy: i32, qz: i32) -> i32 {
        // SAFETY: the pointer is valid until drop.
        unsafe { mcs_biome_at_quart(self.0.as_ptr(), qx, qy, qz) }
    }

    pub fn structure_in_region(&mut self, code: i32, rx: i32, rz: i32) -> Option<(i32, i32)> {
        let (mut x, mut z) = (0, 0);
        // SAFETY: valid handle (exclusive borrow) and valid out-pointers.
        let ok = unsafe { mcs_structure_in_region(self.0.as_ptr(), code, rx, rz, &mut x, &mut z) };
        (ok == 1).then_some((x, z))
    }

    pub fn strongholds(&mut self) -> Vec<(i32, i32)> {
        let mut xz = [0 as c_int; 256];
        // SAFETY: the buffer holds 128 pairs, the count passed.
        let n = unsafe { mcs_strongholds(self.0.as_ptr(), xz.as_mut_ptr(), 128) };
        xz.as_chunks::<2>().0.iter().take(n.clamp(0, 128) as usize).map(|p| (p[0], p[1])).collect()
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: allocated by mcs_new, freed exactly once.
        unsafe { mcs_free(self.0.as_ptr()) }
    }
}

pub(crate) fn biome_name(version: i32, id: i32) -> Option<&'static str> {
    // SAFETY: returns NULL or a pointer to a static C string literal.
    let p = unsafe { mcs_biome_name(version, id) };
    // SAFETY: non-null pointers from biome2str are static and NUL-terminated.
    (!p.is_null()).then(|| unsafe { CStr::from_ptr(p) }.to_str().ok()).flatten()
}

pub(crate) fn region_chunks(version: i32, code: i32) -> i32 {
    // SAFETY: plain integers.
    unsafe { mcs_region_chunks(version, code) }
}
