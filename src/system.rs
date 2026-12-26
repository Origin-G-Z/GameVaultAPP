use super::*;
use std::{ffi::OsString, mem::size_of, os::windows::ffi::OsStringExt, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    System::{Diagnostics::ToolHelp::*, Threading::*},
    UI::{
        Input::{KeyboardAndMouse::*, XboxController::*},
        WindowsAndMessaging::*,
    },
};

fn helper(path: &Path) -> bool {
    let file = path
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    [
        "launcher",
        "unins",
        "updater",
        "crash",
        "helper",
        "webview",
        "easyanticheat",
        "battleye",
        "anti_cheat",
        "anticheat",
        "redist",
        "setup.exe",
        "overlay",
        "ue4prereq",
        "eac_launcher",
        "reporter",
        "cefsubprocess",
        "service.exe",
    ]
    .iter()
    .any(|s| file.contains(s))
}
pub fn matches(g: &Game, path: &Path) -> bool {
    let norm = |p: &Path| {
        PathBuf::from(
            p.to_string_lossy()
                .trim_start_matches(r"\\?\")
                .to_lowercase()
                .replace('/', "\\"),
        )
    };
    if !g.watch.as_os_str().is_empty() {
        return norm(path) == norm(&g.watch);
    }
    if g.platform == "本地" {
        return norm(path) == norm(&g.exe);
    }
    !helper(path) && !g.dir.as_os_str().is_empty() && norm(path).starts_with(norm(&g.dir))
}
pub fn processes() -> Vec<PathBuf> {
    unsafe {
        let mut out = vec![];
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snapshot == INVALID_HANDLE_VALUE {
            return out;
        }
        let mut ent: PROCESSENTRY32W = std::mem::zeroed();
        ent.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(snapshot, &mut ent);
        let mut buf = vec![0u16; 32768];
        while more != 0 {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, ent.th32ProcessID);
            if !h.is_null() {
                let mut n = buf.len() as u32;
                if QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n) != 0 {
                    out.push(OsString::from_wide(&buf[..n as usize]).into());
                }
                CloseHandle(h);
            }
            more = Process32NextW(snapshot, &mut ent);
        }
        CloseHandle(snapshot);
        out
    }
}
pub fn hotkey(proxy: Proxy) {
    unsafe {
        if RegisterHotKey(
            null_mut(),
            1,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            b'G' as u32,
        ) == 0
        {
            let _ = proxy.send_event(EventMsg::HotkeyFailed);
            return;
        }
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), WM_HOTKEY, WM_HOTKEY) > 0 {
            if proxy.send_event(EventMsg::Toggle).is_err() {
                break;
            }
        }
        UnregisterHotKey(null_mut(), 1);
    }
}
pub fn pad() -> u16 {
    unsafe {
        let mut s: XINPUT_STATE = std::mem::zeroed();
        for i in 0..4 {
            if XInputGetState(i, &mut s) == 0 {
                let g = s.Gamepad;
                let mut b = g.wButtons;
                if g.sThumbLX > 18000 {
                    b |= 8
                }
                if g.sThumbLX < -18000 {
                    b |= 4
                }
                if g.sThumbLY > 18000 {
                    b |= 1
                }
                if g.sThumbLY < -18000 {
                    b |= 2
                }
                return b;
            }
        }
        0
    }
}
#[test]
fn exact_process() {
    let mut g = Game::new(
        "s".into(),
        "Example",
        "Steam",
        r"D:\Steam\Games\Sample".into(),
    );
    assert!(matches(
        &g,
        Path::new(r"d:\steam\games\sample\bin\real.exe")
    ));
    assert!(!matches(&g, Path::new(r"d:\steam\games\sample 2\real.exe")));
    assert!(!matches(
        &g,
        Path::new(r"d:\steam\games\sample\Launcher.exe")
    ));
    g.watch = r"D:\Other\abc.exe".into();
    assert!(matches(&g, Path::new(r"D:\Other\ABC.exe")));
    assert!(!matches(&g, Path::new(r"D:\Other2\ABC.exe")));
}
