//! The Windows screen saver (a `.scr` is this program under another name).
//! See `args.rs` for what Windows asks of it.

#![cfg_attr(not(windows), allow(dead_code))]
// Not a console program, or Windows opens a console window beside the saver.
// What it has to say goes to its log.
#![cfg_attr(windows, windows_subsystem = "windows")]

mod args;
#[cfg(windows)]
mod dialog;
mod dismiss;
#[cfg(windows)]
mod host;

#[cfg(windows)]
fn main() {
    host::main();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("mazie-scr is the Windows screen saver; it does nothing on this system");
}
