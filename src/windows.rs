use crate::Result;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{Shell::*, WindowsAndMessaging::*},
};
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn alert(s: &str) {
    unsafe {
        MessageBoxW(
            null_mut(),
            wide(s).as_ptr(),
            wide("邦邦图库").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}
struct Instance(HANDLE);
impl Drop for Instance {
    fn drop(&mut self) {
        unsafe {
            CloseHandle(self.0);
        }
    }
}
pub fn run() -> Result<()> {
    let _instance = unsafe {
        // Release after the UI loop returns, before starting the new version.
        let handle = CreateMutexW(null(), 1, wide(r"Local\GarupaCollection_482796").as_ptr());
        if handle.is_null() {
            return Err(std::io::Error::last_os_error().into());
        }
        let instance = Instance(handle);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            alert("邦邦图库正在运行，请查看系统托盘。使用 Rust 版前请先退出旧版。");
            return Ok(());
        }
        instance
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../Brand.png"))?;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_icon(icon)
            .with_decorations(false)
            .with_inner_size([1240., 802.])
            .with_min_inner_size([940., 635.]),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "邦邦图库  ·  Band Gallery",
        options,
        Box::new(|cc| {
            let hwnd = match cc.window_handle()?.as_raw() {
                RawWindowHandle::Win32(w) => w.hwnd.get(),
                _ => 0,
            };
            // Windows 11 rounds the frameless window. Older Windows ignores this hint.
            #[link(name = "dwmapi")]
            extern "system" {
                fn DwmSetWindowAttribute(
                    h: HWND,
                    attribute: u32,
                    value: *const u32,
                    size: u32,
                ) -> i32;
            }
            unsafe {
                DwmSetWindowAttribute(hwnd as HWND, 33, &2, 4);
            }
            let tray = install(hwnd);
            Ok(Box::new(crate::ui::Gallery::new(&cc.egui_ctx, hwnd, tray)))
        }),
    )
    .map_err(|e| e.to_string())?;
    Ok(())
}
pub fn browse(hwnd: isize) -> Option<PathBuf> {
    unsafe {
        let hr = CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32);
        let mut info: BROWSEINFOW = zeroed();
        let mut display = [0u16; 260];
        let title = wide("选择图库文件夹");
        info.hwndOwner = hwnd as HWND;
        info.pszDisplayName = display.as_mut_ptr();
        info.lpszTitle = title.as_ptr();
        info.ulFlags =
            BIF_RETURNONLYFSDIRS | BIF_EDITBOX | if hr >= 0 { BIF_NEWDIALOGSTYLE } else { 0 };
        let pidl = SHBrowseForFolderW(&info);
        let mut path = vec![0u16; 32768];
        let choice = if !pidl.is_null() {
            let ok = SHGetPathFromIDListEx(pidl, path.as_mut_ptr(), path.len() as u32, 0);
            CoTaskMemFree(pidl.cast());
            if ok != 0 {
                path.iter()
                    .position(|v| *v == 0)
                    .map(|len| PathBuf::from(OsString::from_wide(&path[..len])))
            } else {
                None
            }
        } else {
            None
        };
        if hr >= 0 {
            CoUninitialize()
        }
        choice
    }
}
pub fn open(path: &Path) -> Result<()> {
    let file: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    let status = unsafe {
        ShellExecuteW(
            null_mut(),
            wide("open").as_ptr(),
            file.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if status as isize <= 32 {
        return Err("无法打开，请检查路径或默认应用".into());
    }
    Ok(())
}
const TRAY: u32 = WM_APP + 291;
static RESTART: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
unsafe fn icon(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut n: NOTIFYICONDATAW = zeroed();
    n.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    n.uID = 27;
    n.hWnd = hwnd;
    n.uFlags = NIF_MESSAGE | NIF_TIP | NIF_ICON;
    n.uCallbackMessage = TRAY;
    n.hIcon = LoadIconW(
        GetModuleHandleW(null()),
        std::ptr::without_provenance::<u16>(1),
    );
    let tip = wide("邦邦图库 · 双击打开");
    n.szTip[..tip.len()].copy_from_slice(&tip);
    n
}
fn install(hwnd: isize) -> bool {
    unsafe {
        let h = hwnd as HWND;
        RESTART.get_or_init(|| RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
        !h.is_null()
            && SetWindowSubclass(h, Some(callback), 27, 0) != 0
            && Shell_NotifyIconW(NIM_ADD, &icon(h)) != 0
    }
}
static TRAY_EXIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub fn take_exit() -> bool {
    TRAY_EXIT.swap(false, std::sync::atomic::Ordering::SeqCst)
}
pub fn hide(hwnd: isize) -> bool {
    unsafe {
        let h = hwnd as HWND;
        let n = icon(h);
        if Shell_NotifyIconW(NIM_MODIFY, &n) != 0 || Shell_NotifyIconW(NIM_ADD, &n) != 0 {
            ShowWindow(h, SW_HIDE);
            true
        } else {
            false
        }
    }
}
unsafe extern "system" fn callback(
    h: HWND,
    msg: u32,
    w: WPARAM,
    l: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if msg != 0 && RESTART.get() == Some(&msg) {
        Shell_NotifyIconW(NIM_ADD, &icon(h));
    }
    if msg == TRAY {
        let mut cmd = if l as u32 == WM_LBUTTONDBLCLK { 1 } else { 0 };
        if l as u32 == WM_RBUTTONUP {
            let m = CreatePopupMenu();
            AppendMenuW(m, MF_STRING, 1, wide("打开邦邦图库").as_ptr());
            AppendMenuW(m, MF_STRING, 2, wide("退出").as_ptr());
            let mut p = zeroed();
            GetCursorPos(&mut p);
            SetForegroundWindow(h);
            cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, h, null());
            DestroyMenu(m);
        }
        if cmd == 1 {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
        if cmd == 2 {
            ShowWindow(h, SW_RESTORE);
            TRAY_EXIT.store(true, std::sync::atomic::Ordering::SeqCst);
            if PostMessageW(h, WM_CLOSE, 0, 0) == 0 {
                TRAY_EXIT.store(false, std::sync::atomic::Ordering::SeqCst);
            }
        }
        return 0;
    }
    if msg == WM_NCDESTROY {
        Shell_NotifyIconW(NIM_DELETE, &icon(h));
        RemoveWindowSubclass(h, Some(callback), 27);
    }
    DefSubclassProc(h, msg, w, l)
}
