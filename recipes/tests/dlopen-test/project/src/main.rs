//! A RTLD_GLOBAL dlopen that fails because a dependency is missing used to
//! leave a dead entry in ld.so's global scope; the next symbol lookup then
//! panicked (linker.rs "called Option::unwrap() on a None value").
use std::ffi::{c_char, c_int, c_void, CString};
use std::fs;

extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
    fn dlerror() -> *const c_char;
}
const RTLD_NOW: c_int = 1 << 1;
const RTLD_GLOBAL: c_int = 1 << 8;

fn open(name: &str, flags: c_int) -> *mut c_void {
    let c = CString::new(name).unwrap();
    unsafe { dlopen(c.as_ptr(), flags) }
}

fn main() {
    // Make libffi unavailable so libwayland-client (DT_NEEDED libffi.so.8) fails to load.
    let ffi: Vec<_> = fs::read_dir("/usr/lib")
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("libffi.so"))
        .map(|e| e.path())
        .collect();
    if ffi.is_empty() {
        println!("dlopen-test: SKIP (no libffi to hide)");
        return;
    }
    for p in &ffi {
        fs::rename(p, format!("{}.hidden", p.display())).unwrap();
    }
    let h = open("libwayland-client.so.0", RTLD_NOW | RTLD_GLOBAL);
    let failed = h.is_null();
    for p in &ffi {
        fs::rename(format!("{}.hidden", p.display()), p).unwrap();
    }
    println!("dlopen-test: failing dlopen returned {:?} (expected null)", h);
    if !failed {
        println!("dlopen-test: FAIL (dlopen should have failed)");
        std::process::exit(1);
    }
    unsafe {
        let e = dlerror();
        if !e.is_null() {
            println!("dlopen-test: dlerror: {:?}", std::ffi::CStr::from_ptr(e));
        }
    }
    // Symbol lookups walk the global scope: must not panic.
    let sym = unsafe { dlsym(std::ptr::null_mut(), c"puts".as_ptr()) };
    println!("dlopen-test: dlsym(RTLD_DEFAULT, puts) = {:?}", sym);
    // A later successful dlopen with RTLD_GLOBAL must work too.
    let ok = open("libwayland-client.so.0", RTLD_NOW | RTLD_GLOBAL);
    println!("dlopen-test: retry after restoring libffi: {:?}", ok);
    if sym.is_null() || ok.is_null() {
        println!("dlopen-test: FAIL");
        std::process::exit(1);
    }
    println!("dlopen-test: PASS");
}
