//! MOCHI Desktop: a menu bar, a dock and a music player for Windows 11.
//!
//! ```text
//! mochi-desktop                start
//! mochi-desktop --quit         close the running one
//! mochi-desktop --preview DIR  draw sample pictures without touching the desktop
//! ```
//!
//! It sits beside Explorer and replaces nothing. When it closes, the only thing
//! it changed, the space kept free for the menu bar, is given back.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod art;
mod bar;
mod dock;
mod media;
mod menu;
mod player;
mod preview;
mod settings;
mod shell;
mod touch;

use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => shell::run(),
        ["--quit"] => {
            if let Some(hwnd) = shell::running() {
                // SAFETY: posting a message to another window is always allowed to fail.
                let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            }
            Ok(())
        }
        ["--preview", folder] => preview::write(Path::new(folder)),
        _ => {
            eprintln!("usage: mochi-desktop [--quit | --preview DIR]");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("mochi-desktop: {error}");
        if args.is_empty() {
            let text = HSTRING::from(format!("MOCHI had to stop.\n\n{error}"));
            // SAFETY: the strings outlive the call.
            unsafe { MessageBoxW(None, &text, w!("MOCHI"), MB_OK | MB_ICONERROR) };
        }
        std::process::exit(1);
    }
}
