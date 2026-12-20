//! MOCHI Gallery: a native window that shows the whole design system, live.
//!
//! ```text
//! mochi-gallery                       open the window
//! mochi-gallery --export-pages DIR    write every page and theme as PNG
//! mochi-gallery --export-mascot DIR   write Mochi as SVG
//! ```
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod export;
mod pages;
mod painter;
mod ui;

use std::cell::RefCell;
use std::path::Path;
use std::time::Instant;

use mochi_design::Preferences;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Direct2D::Common::D2D_SIZE_U;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface, Result, w};

use pages::App;
use painter::{Canvas, Resources};
use ui::Key;

const START_SIZE: (i32, i32) = (1180, 800);
const MIN_SIZE: (i32, i32) = (980, 620);

struct Window {
    app: App,
    res: Resources,
    target: Option<ID2D1HwndRenderTarget>,
    last_frame: Instant,
    moving: bool,
    tracking_leave: bool,
    dark_frame: Option<bool>,
}

thread_local! {
    /// The window procedure gets no user state, and everything is on one thread.
    static WINDOW: RefCell<Option<Window>> = const { RefCell::new(None) };
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        [] => run(),
        ["--export-pages", folder] => export::pages(Path::new(folder)),
        ["--export-mascot", folder] => export::mascots(Path::new(folder)).map_err(Into::into),
        _ => {
            eprintln!("usage: mochi-gallery [--export-pages DIR | --export-mascot DIR]");
            std::process::exit(2);
        }
    };
    if let Err(error) = result {
        eprintln!("mochi-gallery: {error}");
        if args.is_empty() {
            let text = windows::core::HSTRING::from(format!("MOCHI Gallery could not start.\n\n{error}"));
            // SAFETY: the strings outlive the call.
            unsafe { MessageBoxW(None, &text, w!("MOCHI Gallery"), MB_OK | MB_ICONERROR) };
        }
        std::process::exit(1);
    }
}

fn run() -> Result<()> {
    // SAFETY: standard window set-up on the main thread; all pointers are to
    // locals or statics that outlive the calls.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        let window = Window {
            app: App::new(Preferences::default(), system_animations()),
            res: Resources::new()?,
            target: None,
            last_frame: Instant::now(),
            moving: false,
            tracking_leave: false,
            dark_frame: None,
        };
        WINDOW.set(Some(window));

        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("MochiGallery"),
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let scale = |v: i32| v * GetDpiForSystem() as i32 / 96;
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            w!("MochiGallery"),
            w!("MOCHI Gallery"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            scale(START_SIZE.0),
            scale(START_SIZE.1),
            None,
            None,
            Some(instance),
            None,
        )?;
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);

        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

/// The Windows "Animation effects" setting.
fn system_animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL.
    let read = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    read.is_err() || on.as_bool()
}

impl Window {
    /// Draws a frame. Returns true if something is still moving.
    fn paint(&mut self, hwnd: HWND) -> Result<bool> {
        let dark = self.app.design().theme.is_dark();
        if self.dark_frame != Some(dark) {
            self.dark_frame = Some(dark);
            let value = BOOL::from(dark);
            // SAFETY: the attribute takes one BOOL. Failure only affects the title bar colour.
            let _ = unsafe {
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE,
                    (&raw const value).cast(),
                    size_of::<BOOL>() as u32,
                )
            };
        }

        // SAFETY: `hwnd` is our live window.
        let dpi = unsafe { GetDpiForWindow(hwnd) } as f32;
        let pixels = client_size(hwnd)?;
        let target = match &self.target {
            Some(target) => target.clone(),
            None => {
                // SAFETY: `hwnd` is our live window and the structs outlive the call.
                let created = unsafe {
                    self.res.d2d.CreateHwndRenderTarget(
                        &D2D1_RENDER_TARGET_PROPERTIES::default(),
                        &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd, pixelSize: pixels, ..Default::default() },
                    )?
                };
                self.target.insert(created).clone()
            }
        };
        // SAFETY: the target is live.
        unsafe { target.SetDpi(dpi, dpi) };

        // After a pause the clock would jump, so a new animation starts at one frame.
        let now = Instant::now();
        let elapsed = if self.moving { (now - self.last_frame).as_secs_f32() * 1000.0 } else { 8.0 };
        self.last_frame = now;

        let target: ID2D1RenderTarget = target.cast()?;
        let canvas = Canvas::begin(&target, &self.res, self.app.design())?;
        let scale = 96.0 / dpi;
        self.moving =
            self.app.draw(&canvas, pixels.width as f32 * scale, pixels.height as f32 * scale, elapsed);
        match canvas.finish() {
            // The graphics device went away (driver update, sleep). Start again.
            Err(error) if error.code() == D2DERR_RECREATE_TARGET => {
                self.target = None;
                Ok(true)
            }
            other => other.map(|()| self.moving),
        }
    }
}

fn client_size(hwnd: HWND) -> Result<D2D_SIZE_U> {
    let mut rect = RECT::default();
    // SAFETY: `rect` is a valid out pointer.
    unsafe { GetClientRect(hwnd, &mut rect)? };
    Ok(D2D_SIZE_U { width: rect.right.max(1) as u32, height: rect.bottom.max(1) as u32 })
}

/// Runs `change` on the window state and redraws if it returns true.
fn update(hwnd: HWND, change: impl FnOnce(&mut Window) -> bool) {
    let redraw = WINDOW.with_borrow_mut(|w| w.as_mut().is_some_and(change));
    if redraw {
        // SAFETY: `hwnd` is our window.
        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
    }
}

extern "system" fn window_proc(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let point = |dpi: u32| {
        let (x, y) = (lparam.0 as i16, (lparam.0 >> 16) as i16);
        (f32::from(x) * 96.0 / dpi as f32, f32::from(y) * 96.0 / dpi as f32)
    };
    // SAFETY: called by Windows for our own window on the thread that owns it.
    // No state is borrowed while calling APIs that can send messages back here.
    unsafe {
        match message {
            WM_PAINT => {
                let mut paint = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut paint);
                let painted = WINDOW.with_borrow_mut(|w| w.as_mut().map_or(Ok(false), |w| w.paint(hwnd)));
                let _ = EndPaint(hwnd, &paint);
                match painted {
                    Ok(true) => {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                    Ok(false) => {}
                    Err(error) => {
                        eprintln!("mochi-gallery: drawing failed: {error}");
                        PostQuitMessage(1);
                    }
                }
            }
            WM_SIZE => update(hwnd, |w| {
                if let (Some(target), Ok(size)) = (&w.target, client_size(hwnd))
                    && target.Resize(&size).is_err()
                {
                    w.target = None;
                }
                true
            }),
            WM_DPICHANGED => {
                let suggested = *(lparam.0 as *const RECT);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    suggested.left,
                    suggested.top,
                    suggested.right - suggested.left,
                    suggested.bottom - suggested.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            WM_GETMINMAXINFO => {
                let dpi = GetDpiForWindow(hwnd).max(96) as i32;
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT { x: MIN_SIZE.0 * dpi / 96, y: MIN_SIZE.1 * dpi / 96 };
            }
            WM_MOUSEMOVE => {
                let at = point(GetDpiForWindow(hwnd));
                update(hwnd, |w| {
                    if !w.tracking_leave {
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        w.tracking_leave = TrackMouseEvent(&mut track).is_ok();
                    }
                    w.app.memory.pointer_moved(Some(at))
                });
            }
            WM_MOUSELEAVE => update(hwnd, |w| {
                w.tracking_leave = false;
                w.app.memory.pointer_moved(None)
            }),
            WM_LBUTTONDOWN => {
                SetCapture(hwnd);
                let at = point(GetDpiForWindow(hwnd));
                update(hwnd, |w| {
                    w.app.memory.pointer_moved(Some(at));
                    w.app.memory.pointer_down();
                    true
                });
            }
            WM_LBUTTONUP => {
                let at = point(GetDpiForWindow(hwnd));
                update(hwnd, |w| {
                    w.app.memory.pointer_moved(Some(at));
                    w.app.memory.pointer_up();
                    true
                });
                let _ = ReleaseCapture();
            }
            WM_CAPTURECHANGED => update(hwnd, |w| {
                w.app.memory.cancel_press();
                true
            }),
            WM_MOUSEWHEEL => {
                let notches = f32::from((wparam.0 >> 16) as i16) / 120.0;
                update(hwnd, |w| {
                    w.app.scroll_by(-notches * 72.0);
                    true
                });
            }
            WM_KEYDOWN => {
                let back = GetKeyState(i32::from(VK_SHIFT.0)) < 0;
                let key = match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_TAB if back => Key::Previous,
                    VK_TAB => Key::Next,
                    VK_RETURN | VK_SPACE => Key::Activate,
                    VK_LEFT | VK_UP => Key::Less,
                    VK_RIGHT | VK_DOWN => Key::More,
                    _ => return DefWindowProcW(hwnd, message, wparam, lparam),
                };
                update(hwnd, |w| {
                    w.app.memory.key(key);
                    true
                });
            }
            WM_SETTINGCHANGE => {
                let on = system_animations();
                update(hwnd, |w| {
                    w.app.set_system_animations(on);
                    true
                });
            }
            WM_ERASEBKGND => return LRESULT(1),
            WM_DESTROY => {
                // Release Direct2D now. Left to thread-local clean-up, it would run
                // while DLLs are unloading and corrupt the exit code.
                drop(WINDOW.take());
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    LRESULT(0)
}
