//! MOCHI Desktop: a notch with moving lyrics, desktop widgets, and other
//! shapes for the Windows 11 taskbar.
//!
//! ```text
//! mochi-desktop                start
//! mochi-desktop --gallery      open the gallery of the running one
//! mochi-desktop --quit         close the running one
//! mochi-desktop --reset        give the taskbar its normal shape back
//! mochi-desktop --preview DIR  draw sample pictures without touching the desktop
//! ```
//!
//! It works beside Explorer and loads nothing into it. The only thing it changes
//! outside its own windows is the visible shape of the taskbar, and that is
//! undone when it closes.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod apps;
mod art;
mod ask;
mod backdrop;
mod colors;
mod effects;
mod facts;
mod media;
mod menu;
mod mixer;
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
            taskbar::restore();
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
            taskbar::restore();
            let text = HSTRING::from(format!("MOCHI had to stop.\n\n{error}"));
            // SAFETY: the strings outlive the call.
            unsafe { MessageBoxW(None, &text, w!("MOCHI"), MB_OK | MB_ICONERROR) };
        }
        std::process::exit(1);
    }
}
