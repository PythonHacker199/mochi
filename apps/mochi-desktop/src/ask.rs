//! Small windows for typing something, and the choosers of Windows for files.
//!
//! They use the normal controls, so the keyboard, screen readers, and typing in
//! any language work.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemServices::{SS_LEFT, SS_NOPREFIX};
use windows::Win32::UI::Controls::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

/// One thing to fill in.
#[derive(Clone, Debug, PartialEq)]
pub enum Field {
    Line(String),
    Lines(String),
    /// A whole page, as for lyrics.
    Page(String),
    /// Year, month, day.
    Date((u16, u16, u16)),
}

struct Form<'a, 'b> {
    title: &'a str,
    /// A name and what goes there.
    fields: &'a mut [(&'b str, Field)],
    note: &'a str,
    font: HFONT,
    inputs: Vec<HWND>,
}

/// Longer texts would not fit on a widget anyway.
const MOST: usize = 2000;
/// The longest page.
const LONGEST: usize = 40_000;

/// Shows the window and waits. Returns false if it was cancelled.
pub fn form(owner: HWND, title: &str, fields: &mut [(&str, Field)], note: &str) -> bool {
    // An empty dialog; the controls are added when it opens, in real pixels.
    #[repr(C, align(4))]
    struct Template([u16; 16]);
    let style = (WS_POPUP | WS_CAPTION | WS_SYSMENU).0 | DS_MODALFRAME as u32;
    let template =
        Template([style as u16, (style >> 16) as u16, 0, 0, 0, 0, 0, 200, 100, 0, 0, 0, 0, 0, 0, 0]);
    let mut form = Form { title, fields, note, font: HFONT::default(), inputs: Vec::new() };
    // SAFETY: the template and `form` live until the dialog has closed.
    unsafe {
        let parts = INITCOMMONCONTROLSEX {
            dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
            dwICC: ICC_DATE_CLASSES | ICC_STANDARD_CLASSES,
        };
        let _ = InitCommonControlsEx(&parts);
        let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
        let done = DialogBoxIndirectParamW(
            instance,
            (&raw const template).cast(),
            Some(owner),
            Some(dialog),
            LPARAM(&raw mut form as isize),
        );
        let _ = DeleteObject(form.font.into());
        done == IDOK.0 as isize
    }
}

impl Form<'_, '_> {
    /// Adds the controls and sizes the window around them.
    unsafe fn open(&mut self, hwnd: HWND) {
        // SAFETY: called while the dialog opens, on its own thread; strings outlive
        // the calls that use them.
        unsafe {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            let px = |v: i32| v * dpi as i32 / 96;
            let mut metrics =
                NONCLIENTMETRICSW { cbSize: size_of::<NONCLIENTMETRICSW>() as u32, ..Default::default() };
            let out = Some((&raw mut metrics).cast());
            let _ = SystemParametersInfoForDpi(SPI_GETNONCLIENTMETRICS.0, metrics.cbSize, out, 0, dpi);
            self.font = CreateFontIndirectW(&metrics.lfMessageFont);
            let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
            let font = self.font;
            let add = |class: PCWSTR,
                       text: &str,
                       style: WINDOW_STYLE,
                       edge,
                       y: i32,
                       x: i32,
                       w: i32,
                       h: i32,
                       id: i32| {
                let menu = Some(HMENU(std::ptr::without_provenance_mut(id as usize)));
                let text = HSTRING::from(text);
                let style = WS_CHILD | WS_VISIBLE | style;
                let made = CreateWindowExW(
                    edge,
                    class,
                    &text,
                    style,
                    px(x),
                    px(y),
                    px(w),
                    px(h),
                    Some(hwnd),
                    menu,
                    instance,
                    None,
                );
                let made = made.unwrap_or_default();
                SendMessageW(made, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
                made
            };
            let (left, width) = (20, 400);
            let mut y = 18;
            let none = WINDOW_EX_STYLE(0);
            let words = WINDOW_STYLE(SS_LEFT.0 | SS_NOPREFIX.0);
            for (index, (name, field)) in self.fields.iter().enumerate() {
                add(w!("STATIC"), name, words, none, y, left, width, 18, 0);
                y += 22;
                let id = 100 + index as i32;
                let input = match field {
                    Field::Line(text) => {
                        let style = WS_TABSTOP | WINDOW_STYLE(ES_AUTOHSCROLL as u32);
                        let made = add(w!("EDIT"), text, style, WS_EX_CLIENTEDGE, y, left, width, 26, id);
                        y += 38;
                        made
                    }
                    Field::Lines(text) | Field::Page(text) => {
                        let tall = if matches!(field, Field::Page(_)) { 340 } else { 150 };
                        let style = WINDOW_STYLE((ES_MULTILINE | ES_WANTRETURN | ES_AUTOVSCROLL) as u32);
                        let style = style | WS_TABSTOP | WS_VSCROLL;
                        let text = text.replace('\n', "\r\n");
                        let made = add(w!("EDIT"), &text, style, WS_EX_CLIENTEDGE, y, left, width, tall, id);
                        y += tall + 12;
                        made
                    }
                    Field::Date((year, month, day)) => {
                        let made = add(DATETIMEPICK_CLASSW, "", WS_TABSTOP, none, y, left, 200, 26, id);
                        let date =
                            SYSTEMTIME { wYear: *year, wMonth: *month, wDay: *day, ..Default::default() };
                        let place = LPARAM(&raw const date as isize);
                        SendMessageW(
                            made,
                            DTM_SETSYSTEMTIME,
                            Some(WPARAM(GDT_VALID.0 as usize)),
                            Some(place),
                        );
                        y += 38;
                        made
                    }
                };
                let most = if matches!(field, Field::Page(_)) { LONGEST } else { MOST };
                SendMessageW(input, EM_LIMITTEXT, Some(WPARAM(most)), None);
                self.inputs.push(input);
            }
            if !self.note.is_empty() {
                let lines = 1 + self.note.chars().count() as i32 / 62;
                add(w!("STATIC"), self.note, words, none, y, left, width, 17 * lines, 0);
                y += 17 * lines + 12;
            }
            let (save, plain) = (WINDOW_STYLE(BS_DEFPUSHBUTTON as u32), WINDOW_STYLE(BS_PUSHBUTTON as u32));
            add(w!("BUTTON"), "Save", WS_TABSTOP | save, none, y, left + width - 192, 90, 28, IDOK.0);
            add(w!("BUTTON"), "Cancel", WS_TABSTOP | plain, none, y, left + width - 92, 92, 28, IDCANCEL.0);
            y += 46;

            let _ = SetWindowTextW(hwnd, &HSTRING::from(self.title));
            let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
            let extra = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
            let mut size = RECT { left: 0, top: 0, right: px(width + left * 2), bottom: px(y) };
            let _ = AdjustWindowRectExForDpi(&mut size, style, false, extra, dpi);
            let (w, h) = (size.right - size.left, size.bottom - size.top);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let r = info.rcWork;
            let (x, y) = (r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2);
            let _ = SetWindowPos(hwnd, Some(HWND_TOP), x, y, w, h, SET_WINDOW_POS_FLAGS(0));
            let _ = SetForegroundWindow(hwnd);
            if let Some(first) = self.inputs.first() {
                let _ = SetFocus(Some(*first));
            }
        }
    }

    /// Takes over what was typed.
    unsafe fn read(&mut self) {
        for ((_, field), input) in self.fields.iter_mut().zip(&self.inputs) {
            // SAFETY: the controls are live; buffers are locals of the given size.
            unsafe {
                match field {
                    Field::Line(text) | Field::Lines(text) | Field::Page(text) => {
                        let mut buffer = vec![0u16; LONGEST + 1];
                        let length = GetWindowTextW(*input, &mut buffer).max(0) as usize;
                        *text = String::from_utf16_lossy(&buffer[..length]).replace("\r\n", "\n");
                    }
                    Field::Date(date) => {
                        let mut value = SYSTEMTIME::default();
                        let place = LPARAM(&raw mut value as isize);
                        SendMessageW(*input, DTM_GETSYSTEMTIME, None, Some(place));
                        if value.wYear > 0 {
                            *date = (value.wYear, value.wMonth, value.wDay);
                        }
                    }
                }
            }
        }
    }
}

extern "system" fn dialog(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> isize {
    // SAFETY: `l` of the first message is the `Form` that lives until the dialog
    // has closed, and only this thread uses it.
    unsafe {
        match message {
            WM_INITDIALOG => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, l.0);
                (*(l.0 as *mut Form)).open(hwnd);
                // The focus is already set.
                0
            }
            WM_COMMAND => {
                let id = (w.0 & 0xffff) as i32;
                if id == IDOK.0 || id == IDCANCEL.0 {
                    let form = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut Form;
                    if id == IDOK.0 && !form.is_null() {
                        (*form).read();
                    }
                    let _ = EndDialog(hwnd, id as isize);
                }
                1
            }
            _ => 0,
        }
    }
}

/// Lets the person choose a folder.
pub fn folder(owner: HWND, title: &str) -> Option<String> {
    choose(owner, title, FOS_PICKFOLDERS, None, false)
}

/// Lets the person choose a program, or any other file. Shortcuts stay shortcuts,
/// because they know with which options a program starts.
pub fn app(owner: HWND) -> Option<String> {
    choose(owner, "Add an app, a file or a shortcut", FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS, None, true)
}

/// Asks where to put a file. `name` is only a proposal.
pub fn place(owner: HWND, title: &str, name: &str, kind: (&str, &str)) -> Option<String> {
    // SAFETY: COM is ready on this thread; strings outlive the calls.
    unsafe {
        let chooser: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        chooser.SetOptions(chooser.GetOptions().ok()? | FOS_FORCEFILESYSTEM | FOS_OVERWRITEPROMPT).ok()?;
        chooser.SetTitle(&HSTRING::from(title)).ok()?;
        let (about, ending) = (HSTRING::from(kind.0), HSTRING::from(kind.1));
        let endings = HSTRING::from(format!("*.{}", kind.1));
        let kinds =
            [COMDLG_FILTERSPEC { pszName: PCWSTR(about.as_ptr()), pszSpec: PCWSTR(endings.as_ptr()) }];
        chooser.SetFileTypes(&kinds).ok()?;
        chooser.SetDefaultExtension(&ending).ok()?;
        chooser.SetFileName(&HSTRING::from(name)).ok()?;
        chooser.Show(Some(owner)).ok()?;
        let name = chooser.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        text
    }
}

/// Lets the person choose a file with one of these endings. `name` says what they are.
pub fn file(owner: HWND, title: &str, name: &str, kinds: &[&str]) -> Option<String> {
    let endings = kinds.iter().map(|kind| format!("*.{kind}")).collect::<Vec<_>>().join(";");
    choose(owner, title, FOS_FILEMUSTEXIST, Some((name, &endings)), false)
}

fn choose(
    owner: HWND,
    title: &str,
    option: FILEOPENDIALOGOPTIONS,
    endings: Option<(&str, &str)>,
    apps: bool,
) -> Option<String> {
    // SAFETY: COM is ready on this thread; strings outlive the calls.
    unsafe {
        let chooser: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        chooser.SetOptions(chooser.GetOptions().ok()? | option | FOS_FORCEFILESYSTEM).ok()?;
        chooser.SetTitle(&HSTRING::from(title)).ok()?;
        if let Some((name, endings)) = endings {
            let (name, endings) = (HSTRING::from(name), HSTRING::from(endings));
            let kinds =
                [COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(endings.as_ptr()) }];
            chooser.SetFileTypes(&kinds).ok()?;
        }
        // The folder with the shortcuts of the Start menu is a good place to look for apps.
        if apps
            && let Ok(start) =
                SHGetKnownFolderItem::<IShellItem>(&FOLDERID_CommonPrograms, KF_FLAG_DEFAULT, None)
        {
            let _ = chooser.SetFolder(&start);
        }
        chooser.Show(Some(owner)).ok()?;
        let name = chooser.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = name.to_string().ok();
        CoTaskMemFree(Some(name.0.cast()));
        text
    }
}
