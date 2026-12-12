use crate::{Installation, Options, VERSION, payload::Payload, shell, wide};
use anyhow::Result;
use std::{
    cell::{Cell, RefCell},
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr,
    sync::mpsc::{self, Receiver, TryRecvError},
    thread,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        Graphics::{Dwm::*, Gdi::*},
        System::LibraryLoader::GetModuleHandleW,
        UI::{Controls::*, HiDpi::GetDpiForWindow, WindowsAndMessaging::*},
    },
    core::w,
};
use winreg::HKCU;

// Control IDs from wizard.rc.
const TITLE: i32 = 101;
const VERSION_LINE: i32 = 102;
const FOLDER_LABEL: i32 = 103;
const FOLDER: i32 = 104;
const BROWSE: i32 = 105;
const DESKTOP: i32 = 106;
const MENU: i32 = 107;
const MESSAGE: i32 = 108;
const PROGRESS: i32 = 109;
const LAUNCH: i32 = 110;
const FOOTNOTE: i32 = 111;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Options,
    Working,
    Finished,
}

enum Update {
    Progress(u32, &'static str),
    Done(Result<(), String>),
}

struct Wizard {
    options: Options,
    upgrade: bool,
    uninstall: bool,
    page: Cell<Page>,
    updates: RefCell<Option<Receiver<Update>>>,
    heading: Cell<HFONT>,
    dark: bool,
}

pub fn report_error(message: &str) {
    error(ptr::null_mut(), message);
}

fn error(owner: HWND, message: &str) {
    unsafe {
        MessageBoxW(
            owner,
            wide(message).as_ptr(),
            w!("Caret Setup"),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn init_controls() {
    let init = INITCOMMONCONTROLSEX {
        dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32,
        dwICC: ICC_PROGRESS_CLASS | ICC_STANDARD_CLASSES,
    };
    unsafe {
        InitCommonControlsEx(&init);
    }
}

pub fn show(options: Options, upgrade: bool, uninstall: bool) -> Result<()> {
    init_controls();
    let dark = HKCU
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
        .and_then(|key| key.get_value::<u32, _>("AppsUseLightTheme"))
        .unwrap_or(1)
        == 0;
    let wizard = Wizard {
        options,
        upgrade,
        uninstall,
        dark,
        page: Cell::new(Page::Options),
        updates: RefCell::new(None),
        heading: Cell::new(ptr::null_mut()),
    };
    // DialogBoxParamW runs synchronously on this thread. The callback borrows
    // the wizard for the duration of the modal loop, including nested messages.
    unsafe {
        let result = DialogBoxParamW(
            GetModuleHandleW(ptr::null()),
            100 as _,
            ptr::null_mut(),
            Some(dialog_proc),
            &wizard as *const Wizard as isize,
        );
        if result == -1 {
            return Err(io::Error::last_os_error().into());
        }
        DeleteObject(wizard.heading.get());
    }
    Ok(())
}

unsafe extern "system" fn dialog_proc(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> isize {
    unsafe {
        if msg == WM_INITDIALOG {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, l);
        }
        let Some(state) = (GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const Wizard).as_ref() else {
            return 0;
        };
        match msg {
            WM_INITDIALOG => state.initialize(hwnd),
            WM_COMMAND => match (w & 0xffff) as i32 {
                IDCANCEL => state.cancel(hwnd),
                IDOK => state.next(hwnd),
                BROWSE => {
                    match shell::browse(windows::Win32::Foundation::HWND(hwnd), &folder(hwnd)) {
                        Ok(Some(dir)) => {
                            SetDlgItemTextW(hwnd, FOLDER, wide(dir).as_ptr());
                        }
                        Ok(None) => {}
                        Err(e) => error(hwnd, &format!("{e:#}")),
                    }
                }
                _ => return 0,
            },
            WM_CLOSE => state.cancel(hwnd),
            WM_TIMER if w == 1 => state.poll(hwnd),
            WM_CTLCOLORDLG | WM_CTLCOLORSTATIC | WM_CTLCOLOREDIT | WM_CTLCOLORBTN => {
                let dc = w as HDC;
                let id = GetDlgCtrlID(l as HWND);
                let muted = id == VERSION_LINE || id == FOOTNOTE;
                let bg = if id == FOLDER {
                    state.color(0x101219, 0xffffff)
                } else {
                    state.background()
                };
                let fg = if muted {
                    state.color(0xaab4c7, 0x545f75)
                } else {
                    state.text()
                };
                SetTextColor(dc, fg);
                SetBkColor(dc, bg);
                SetDCBrushColor(dc, bg);
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_DRAWITEM if l != 0 => state.draw_button(&*(l as *const DRAWITEMSTRUCT)),
            WM_NCDESTROY => {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                return 0;
            }
            _ => return 0,
        }
    }
    1
}

fn text(hwnd: HWND, id: i32, label: &str) {
    unsafe {
        SetDlgItemTextW(hwnd, id, wide(label).as_ptr());
    }
}

fn visible(hwnd: HWND, id: i32, show: bool) {
    unsafe {
        ShowWindow(GetDlgItem(hwnd, id), if show { SW_SHOW } else { SW_HIDE });
    }
}

fn checked(hwnd: HWND, id: i32) -> bool {
    unsafe { IsDlgButtonChecked(hwnd, id) == BST_CHECKED }
}

fn folder(hwnd: HWND) -> PathBuf {
    unsafe {
        let len = GetWindowTextLengthW(GetDlgItem(hwnd, FOLDER)) + 1;
        let mut buffer = vec![0u16; len as usize];
        let count = GetDlgItemTextW(hwnd, FOLDER, buffer.as_mut_ptr(), len);
        OsString::from_wide(&buffer[..count as usize]).into()
    }
}

impl Wizard {
    // Convert RGB hex to Win32 COLORREF.
    fn color(&self, dark: u32, light: u32) -> u32 {
        (if self.dark { dark } else { light }).swap_bytes() >> 8
    }

    fn background(&self) -> u32 {
        self.color(0x191c23, 0xf8f9fc)
    }
    fn text(&self) -> u32 {
        self.color(0xe0e4ed, 0x242b3c)
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let primary = item.CtlID as i32 == IDOK;
        let mut rect = item.rcItem;
        let dc = item.hDC;
        let mut label = [0u16; 64];
        let color = match (primary, item.itemState & ODS_SELECTED != 0) {
            (true, false) => self.color(0xa5b4ff, 0x4859ce),
            (true, true) => self.color(0x8596ea, 0x3446ad),
            (false, false) => self.color(0x303543, 0xe5e9f2),
            (false, true) => self.color(0x43495b, 0xd4daeb),
        };
        unsafe {
            let saved = SaveDC(dc);
            SelectObject(dc, GetStockObject(DC_BRUSH));
            SelectObject(dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(dc, self.background());
            FillRect(dc, &rect, GetStockObject(DC_BRUSH));
            SetDCBrushColor(dc, color);
            RoundRect(dc, rect.left, rect.top, rect.right, rect.bottom, 12, 12);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(
                dc,
                if primary {
                    self.color(0x17191f, 0xffffff)
                } else {
                    self.text()
                },
            );
            GetWindowTextW(item.hwndItem, label.as_mut_ptr(), label.len() as i32);
            DrawTextW(
                dc,
                label.as_mut_ptr(),
                -1,
                &mut rect,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            if item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0 {
                InflateRect(&mut rect, -4, -4);
                DrawFocusRect(dc, &rect);
            }
            RestoreDC(dc, saved);
        }
    }

    fn initialize(&self, hwnd: HWND) {
        unsafe {
            let dark = i32::from(self.dark);
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&dark as *const i32).cast(),
                size_of::<i32>() as u32,
            );
            let icon = LoadIconW(GetModuleHandleW(ptr::null()), 32512 as _);
            SendMessageW(hwnd, WM_SETICON, ICON_SMALL as usize, icon as isize);
            let height = -(GetDpiForWindow(hwnd) as i32 * 17 / 72);
            self.heading.set(CreateFontW(
                height,
                0,
                0,
                0,
                FW_SEMIBOLD as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                w!("Segoe UI"),
            ));
            SendDlgItemMessageW(hwnd, TITLE, WM_SETFONT, self.heading.get() as usize, 1);
            SetDlgItemTextW(hwnd, FOLDER, wide(&self.options.dir).as_ptr());
            if self.upgrade {
                SendDlgItemMessageW(hwnd, FOLDER, EM_SETREADONLY, 1, 0);
            }
            for (id, on) in [
                (DESKTOP, self.options.desktop),
                (MENU, self.options.menu),
                (LAUNCH, true),
            ] {
                CheckDlgButton(hwnd, id, u32::from(on));
                if self.dark {
                    SetWindowTheme(GetDlgItem(hwnd, id), w!(""), w!(""));
                }
            }
            let progress = GetDlgItem(hwnd, PROGRESS);
            SetWindowTheme(progress, w!(""), w!(""));
            SendMessageW(
                progress,
                PBM_SETBARCOLOR,
                0,
                self.color(0xa5b4ff, 0x4859ce) as isize,
            );
            SendMessageW(
                progress,
                PBM_SETBKCOLOR,
                0,
                self.color(0x303543, 0xe5e9f2) as isize,
            );
            if self.uninstall {
                SetWindowTextW(hwnd, w!("Uninstall Caret"));
            }
        }
        text(
            hwnd,
            VERSION_LINE,
            &format!("Version {VERSION}    ·    Windows x64    ·    All users"),
        );
        self.display(hwnd, Page::Options);
    }

    fn display(&self, hwnd: HWND, page: Page) {
        self.page.set(page);
        let options = page == Page::Options;
        for id in [FOLDER_LABEL, FOLDER, BROWSE, DESKTOP, MENU] {
            visible(
                hwnd,
                id,
                options && !self.uninstall && !(id == BROWSE && self.upgrade),
            );
        }
        visible(hwnd, MESSAGE, !options || self.uninstall);
        visible(hwnd, PROGRESS, page == Page::Working);
        visible(hwnd, LAUNCH, page == Page::Finished && !self.uninstall);
        visible(hwnd, IDCANCEL, options);
        visible(hwnd, IDOK, page != Page::Working);
        let (title, button, message, note) = match (page, self.uninstall) {
            (Page::Options, true) => (
                "Uninstall Caret",
                "&Uninstall",
                "Remove Caret, its shortcuts and its File Explorer actions?",
                "Your files, settings and saved sessions will stay on this computer.",
            ),
            (Page::Options, false) if self.upgrade => (
                "Update Caret",
                "&Update",
                "",
                "Close Caret before updating. Your settings and drafts will be kept.",
            ),
            (Page::Options, false) => (
                "Install Caret",
                "&Install",
                "",
                "A Start menu shortcut is included. Caret uses Microsoft Edge WebView2.",
            ),
            (Page::Working, true) => ("Removing Caret", "", "Preparing to uninstall…", ""),
            (Page::Working, false) => (
                "Installing Caret",
                "",
                "Checking the installation files…",
                "",
            ),
            (Page::Finished, true) => (
                "Caret removed",
                "&Close",
                "Your settings and sessions have been kept.",
                "",
            ),
            (Page::Finished, false) => (
                "Caret is ready",
                "&Finish",
                "You can open Caret from the Start menu.",
                "",
            ),
        };
        text(hwnd, TITLE, title);
        text(hwnd, IDOK, button);
        text(hwnd, MESSAGE, message);
        text(hwnd, FOOTNOTE, note);
        if page != Page::Working {
            unsafe {
                SendMessageW(hwnd, WM_NEXTDLGCTL, GetDlgItem(hwnd, IDOK) as usize, 1);
            }
        }
    }

    fn cancel(&self, hwnd: HWND) {
        if self.page.get() != Page::Working {
            unsafe {
                EndDialog(hwnd, 0);
            }
        }
    }

    fn next(&self, hwnd: HWND) {
        match self.page.get() {
            Page::Working => return,
            Page::Finished => {
                if !self.uninstall
                    && checked(hwnd, LAUNCH)
                    && let Err(e) = shell::launch(&folder(hwnd))
                {
                    error(hwnd, &format!("Could not launch Caret. {e:#}"));
                }
                self.cancel(hwnd);
                return;
            }
            Page::Options => {}
        }
        let options = Options {
            dir: folder(hwnd),
            desktop: checked(hwnd, DESKTOP),
            menu: checked(hwnd, MENU),
        };
        let uninstall = self.uninstall;
        let (sender, receiver) = mpsc::channel();
        if unsafe { SetTimer(hwnd, 1, 40, None) } == 0 {
            error(hwnd, "Could not start the progress timer.");
            return;
        }
        *self.updates.borrow_mut() = Some(receiver);
        self.display(hwnd, Page::Working);
        unsafe {
            SendDlgItemMessageW(hwnd, PROGRESS, PBM_SETPOS, 0, 0);
        }
        let task = thread::Builder::new().spawn(move || {
            let report = |percent, status| {
                let _ = sender.send(Update::Progress(percent, status));
            };
            let result = shell::with_com(|| {
                let app = Installation::machine()?;
                if uninstall {
                    app.uninstall(&options.dir, report)?;
                } else {
                    app.install(&options, &Payload::current()?, report)?;
                }
                shell::refresh();
                Ok(())
            });
            let _ = sender.send(Update::Done(result.map_err(|e| format!("{e:#}"))));
        });
        if let Err(e) = task {
            self.complete(hwnd, Err(e.to_string()));
        }
    }

    fn poll(&self, hwnd: HWND) {
        loop {
            let update = self.updates.borrow().as_ref().map(Receiver::try_recv);
            match update {
                Some(Ok(Update::Progress(percent, status))) => {
                    text(hwnd, MESSAGE, &format!("{status}…   {percent}%"));
                    unsafe {
                        SendDlgItemMessageW(hwnd, PROGRESS, PBM_SETPOS, percent as usize, 0);
                    }
                }
                Some(Ok(Update::Done(result))) => return self.complete(hwnd, result),
                Some(Err(TryRecvError::Disconnected)) => {
                    return self
                        .complete(hwnd, Err("The setup worker stopped unexpectedly.".into()));
                }
                _ => return,
            }
        }
    }

    fn complete(&self, hwnd: HWND, result: Result<(), String>) {
        unsafe {
            KillTimer(hwnd, 1);
        }
        self.updates.take();
        if let Err(e) = result {
            self.display(hwnd, Page::Options);
            error(hwnd, &e);
        } else {
            self.display(hwnd, Page::Finished);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::{
        Foundation::FreeLibrary,
        System::LibraryLoader::{FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LoadLibraryExW},
    };

    #[test]
    #[ignore = "build the versioned installer first"]
    fn packaged_dialog() -> Result<()> {
        init_controls();
        let file = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join(format!("../Output/Caret_Setup_{VERSION}.exe"));
        let payload = Payload::from_file(&file)?;
        assert!(payload.uninstaller.len() < payload.editor.len());
        // Exercise the final PE's resources in a hidden dialog, without
        // elevating, starting the app or running the installation worker.
        unsafe {
            let module = LoadLibraryExW(
                wide(file).as_ptr(),
                ptr::null_mut(),
                LOAD_LIBRARY_AS_DATAFILE,
            );
            assert!(!module.is_null());
            assert!(!FindResourceW(module, 1 as _, RT_MANIFEST).is_null());
            assert!(!LoadIconW(module, 32512 as _).is_null());
            for (dark, uninstall, upgrade) in [
                (true, false, false),
                (false, false, true),
                (true, true, true),
            ] {
                let wizard = Wizard {
                    options: Options {
                        dir: PathBuf::from(r"C:\Program Files\Caret"),
                        desktop: true,
                        menu: false,
                    },
                    upgrade,
                    uninstall,
                    dark,
                    page: Cell::new(Page::Options),
                    updates: RefCell::new(None),
                    heading: Cell::new(ptr::null_mut()),
                };
                let hwnd = CreateDialogParamW(
                    module,
                    100 as _,
                    ptr::null_mut(),
                    Some(dialog_proc),
                    &wizard as *const Wizard as isize,
                );
                assert!(!hwnd.is_null(), "{}", io::Error::last_os_error());
                let shown =
                    |id| GetWindowLongW(GetDlgItem(hwnd, id), GWL_STYLE) as u32 & WS_VISIBLE != 0;
                assert_eq!(folder(hwnd), wizard.options.dir);
                assert!(checked(hwnd, DESKTOP));
                assert!(!checked(hwnd, MENU));
                assert_eq!(shown(BROWSE), !upgrade);
                assert_eq!(shown(FOLDER), !uninstall);
                assert!(shown(IDOK) && shown(IDCANCEL));
                wizard.display(hwnd, Page::Working);
                assert!(!shown(IDOK) && !shown(IDCANCEL) && shown(PROGRESS));
                wizard.display(hwnd, Page::Finished);
                assert!(shown(IDOK) && !shown(PROGRESS));
                assert_eq!(shown(LAUNCH), !uninstall);
                DestroyWindow(hwnd);
                DeleteObject(wizard.heading.get());
            }
            FreeLibrary(module);
        }
        Ok(())
    }
}
