//! Debug tool: which uid/gid setting lets a root process create files in a user's 0700 home?
//! usage: euidtest UID GID DIR  (tries seteuid only, then +setegid, then setres[ug]id)
use std::ffi::CString;

extern "C" {
    fn seteuid(u: u32) -> i32;
    fn setegid(g: u32) -> i32;
    fn setuid(u: u32) -> i32;
    fn setgid(g: u32) -> i32;
    fn geteuid() -> u32;
    fn getuid() -> u32;
}

fn try_mk(tag: &str, dir: &str) {
    let p = format!("{dir}/euidtest-{tag}/v1");
    let r = std::fs::create_dir_all(&p);
    println!("{tag}: uid {} euid {} create_dir_all {p}: {:?}", unsafe { getuid() }, unsafe { geteuid() }, r);
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (u, g): (u32, u32) = (a[1].parse().unwrap(), a[2].parse().unwrap());
    let dir = &a[3];
    let _ = CString::new("x");
    try_mk("root", dir);
    unsafe { println!("seteuid {}", seteuid(u)) };
    try_mk("euid-only", dir);
    unsafe { println!("seteuid0 {}", seteuid(0)) };
    unsafe { println!("setegid {} seteuid {}", setegid(g), seteuid(u)) };
    try_mk("euid+egid", dir);
    unsafe { seteuid(0); setegid(0) };
    unsafe { println!("setgid {} setuid {}", setgid(g), setuid(u)) };
    try_mk("full", dir);
}
