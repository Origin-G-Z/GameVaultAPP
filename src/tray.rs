//! The icon is owned by the primary window. All shell calls and callbacks
//! use Tao's UI thread. The library worker stays independent of visibility.
use super::*;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    UI::{Shell::*, WindowsAndMessaging::*},
};
pub const CLASS: &str = "GameVault.Desktop.MainWindow";
const CALLBACK: u32 = WM_APP + 0x265;
const SHOW: u32 = WM_APP + 0x266;
const ICON_ID: u32 = 1;

#[derive(Debug, Clone, Copy)]
pub enum Action {
    Restore,
    Menu,
    Assistant,
    Quit,
    ExplorerRestart,
}
thread_local! {
    static DISPATCH:RefCell<Option<(Proxy,u32)>>=const {RefCell::new(None)};
}

unsafe extern "system" fn callback(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    _sub: usize,
    _data: usize,
) -> LRESULT {
    let handled = DISPATCH
        .try_with(|cell| {
            let Ok(state) = cell.try_borrow() else {
                return false;
            };
            let Some((proxy, restarted)) = state.as_ref() else {
                return false;
            };
            let action = match msg {
                SHOW => Action::Restore,
                m if *restarted != 0 && m == *restarted => Action::ExplorerRestart,
                CALLBACK if wp == ICON_ID as usize => match lp as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK | NIN_SELECT => Action::Restore,
                    WM_RBUTTONUP | WM_CONTEXTMENU => Action::Menu,
                    _ => return true,
                },
                _ => return false,
            };
            let _ = proxy.send_event(EventMsg::Tray(action));
            true
        })
        .unwrap_or(false);
    if handled {
        return 0;
    }
    unsafe { DefSubclassProc(hwnd, msg, wp, lp) }
}

pub fn activate_existing() -> bool {
    let class = wide(CLASS);
    for _ in 0..20 {
        unsafe {
            let hwnd = FindWindowW(class.as_ptr(), null());
            if !hwnd.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                if pid != 0 {
                    AllowSetForegroundWindow(pid);
                }
                return PostMessageW(hwnd, SHOW, 0, 0) != 0;
            }
        }
        thread::sleep(Duration::from_millis(75));
    }
    false
}

pub struct Tray {
    data: NOTIFYICONDATAW,
    hook: bool,
    added: bool,
    tip: String,
}
impl Tray {
    pub fn new(hwnd: HWND, proxy: Proxy) -> Self {
        unsafe {
            let restarted = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
            DISPATCH.with(|cell| *cell.borrow_mut() = Some((proxy, restarted)));
            let hook = SetWindowSubclass(hwnd, Some(callback), 1, 0) != 0;
            let mut data = NOTIFYICONDATAW::default();
            data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
            data.hWnd = hwnd;
            data.uID = ICON_ID;
            data.uCallbackMessage = CALLBACK;
            data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
            data.hIcon = SendMessageW(hwnd, WM_GETICON, ICON_SMALL as usize, 0) as HICON;
            if data.hIcon.is_null() {
                data.hIcon = SendMessageW(hwnd, WM_GETICON, ICON_BIG as usize, 0) as HICON
            }
            if data.hIcon.is_null() {
                data.hIcon = LoadIconW(null_mut(), IDI_APPLICATION)
            }
            Self {
                data,
                hook,
                added: false,
                tip: String::new(),
            }
        }
    }
    pub fn remove(&mut self) {
        if self.added {
            unsafe {
                Shell_NotifyIconW(NIM_DELETE, &self.data);
            }
            self.added = false;
        }
    }
    pub fn refresh(&mut self, db: &Library, force: bool) -> bool {
        if !db.background_enabled() {
            self.remove();
            return false;
        }
        if !self.hook {
            return false;
        }
        let tip = if let Some(g) = db.games.iter().find(|g| !g.running.is_empty()) {
            format!("GameVault · 正在计时 · {}", g.name)
        } else {
            "GameVault · 本地游戏监测已开启".into()
        };
        if self.added && self.tip == tip && !force {
            return true;
        }
        self.tip = tip;
        self.data.szTip.fill(0);
        for (c, v) in self
            .data
            .szTip
            .iter_mut()
            .take(127)
            .zip(self.tip.encode_utf16())
        {
            *c = v
        }
        unsafe {
            self.added = Shell_NotifyIconW(NIM_MODIFY, &self.data) != 0
                || Shell_NotifyIconW(NIM_ADD, &self.data) != 0;
        }
        self.added
    }
    pub fn menu(&self) -> Option<Action> {
        unsafe {
            let hwnd = self.data.hWnd;
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return None;
            }
            AppendMenuW(menu, MF_STRING, 1, wide("打开 GameVault").as_ptr());
            AppendMenuW(menu, MF_STRING, 2, wide("随行助手").as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, 3, wide("退出 GameVault").as_ptr());
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            SetForegroundWindow(hwnd);
            let id = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            PostMessageW(hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            match id {
                1 => Some(Action::Restore),
                2 => Some(Action::Assistant),
                3 => Some(Action::Quit),
                _ => None,
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        self.remove();
        if self.hook {
            unsafe {
                RemoveWindowSubclass(self.data.hWnd, Some(callback), 1);
            }
        }
        let _ = DISPATCH.try_with(|cell| *cell.borrow_mut() = None);
    }
}
