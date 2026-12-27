//! MOCHI Desktop: a notch with moving lyrics, desktop widgets, colours behind the
//! Windows 11 taskbar and, for those who want it, a small dock.
//!
//! ```text
//! mochi-desktop                start
//! mochi-desktop --gallery      open the gallery of the running one
//! mochi-desktop --quit         close the running one
//! mochi-desktop --reset        put the taskbar and the settings of Windows back
//! mochi-desktop --preview DIR  draw sample pictures without touching the desktop
//! ```
//!
//! It works beside Explorer, loads nothing into it and never touches the window of
//! the taskbar. Settings of Windows change only when somebody clicks on them, and
//! MOCHI remembers what they were.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod art;
mod ask;
mod backdrop;
mod colors;
mod dock;
mod effects;
mod facts;
mod layout;
mod media;
mod menu;
mod mixer;
mod native;
mod notch;
mod pc;
mod photos;
mod player;
mod pocket;
mod preview;
mod scenes;
mod settings;
mod setups;
mod shell;
mod skins;
mod sound;
mod studio;
mod taskbar;
mod touch;
mod tray;
mod verse;
mod wallpaper;
mod weather;
mod web;
mod widgets;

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
        ["--gallery"] => {
            shell::show_gallery();
            Ok(())
        }
        ["--reset"] => {
            shell::reset();
            Ok(())
        }
        ["--preview", folder] => preview::write(Path::new(folder)),
        _ => {
            eprintln!("usage: mochi-desktop [--gallery | --quit | --reset | --preview DIR]");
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
