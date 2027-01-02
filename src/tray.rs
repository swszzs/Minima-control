//! 托盘图标与单实例唤醒。
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CallWindowProcW, ChangeWindowMessageFilterEx, CreatePopupMenu, DefWindowProcW, DestroyMenu, GetCursorPos,
    GetWindowLongPtrW, IsIconic, IsWindowVisible, LoadIconW, PostMessageW, RegisterWindowMessageW, SetForegroundWindow,
    SetWindowLongPtrW, ShowWindow, TrackPopupMenu, GWLP_WNDPROC, MSGFLT_ALLOW, WNDPROC,
};

const WM_TRAY: u32 = 0x8000 + 0x51;
const WM_CLOSE_MSG: u32 = 0x0010;
const WM_COMMAND_MSG: u32 = 0x0111;
const WM_NULL_MSG: u32 = 0x0000;
const WM_LBUTTONUP_MSG: u32 = 0x0202;
const WM_LBUTTONDBLCLK_MSG: u32 = 0x0203;
const WM_RBUTTONUP_MSG: u32 = 0x0205;
const WM_CONTEXTMENU_MSG: u32 = 0x007B;
const SW_HIDE_CMD: i32 = 0;
const SW_SHOW_CMD: i32 = 5;
const SW_RESTORE_CMD: i32 = 9;
const MF_STRING_FLAG: u32 = 0x0000;
const MF_SEPARATOR_FLAG: u32 = 0x0800;
const TPM_RIGHTBUTTON_FLAG: u32 = 0x0002;
const MENU_SHOW: usize = 1001;
const MENU_EXIT: usize = 1002;
const TRAY_UID: u32 = 1;

static ORIG_PROC: AtomicIsize = AtomicIsize::new(0);
static MAIN_HWND: AtomicIsize = AtomicIsize::new(0);
static EXIT_REQUESTED: AtomicBool = AtomicBool::new(false);
static TASKBAR_CREATED_MSG: AtomicU32 = AtomicU32::new(0);
static ACTIVATE_MSG: AtomicU32 = AtomicU32::new(0);

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn copy_wide(s: &str, dst: &mut [u16]) {
    let mut n = 0usize;
    for u in s.encode_utf16() {
        if n + 1 >= dst.len() {
            break;
        }
        dst[n] = u;
        n += 1;
    }
    if !dst.is_empty() {
        dst[n] = 0;
    }
}

unsafe fn base_nid(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = std::mem::zeroed();
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = TRAY_UID;
    nid
}

unsafe fn add_icon(hwnd: HWND) {
    let hinst = GetModuleHandleW(std::ptr::null());
    let mut hicon = LoadIconW(hinst, 1usize as *const u16);
    if hicon.is_null() {
        hicon = LoadIconW(std::ptr::null_mut(), 32512usize as *const u16);
    }
    let mut nid = base_nid(hwnd);
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    nid.uCallbackMessage = WM_TRAY;
    nid.hIcon = hicon;
    copy_wide("Minima 控制台", &mut nid.szTip);
    Shell_NotifyIconW(NIM_ADD, &nid);
}

unsafe fn show_main(hwnd: HWND) {
    ShowWindow(hwnd, SW_SHOW_CMD);
    ShowWindow(hwnd, SW_RESTORE_CMD);
    SetForegroundWindow(hwnd);
}

unsafe fn show_menu(hwnd: HWND) {
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    let show_text = wide("显示主窗口");
    let exit_text = wide("退出 Minima");
    AppendMenuW(menu, MF_STRING_FLAG, MENU_SHOW, show_text.as_ptr());
    AppendMenuW(menu, MF_SEPARATOR_FLAG, 0, std::ptr::null());
    AppendMenuW(menu, MF_STRING_FLAG, MENU_EXIT, exit_text.as_ptr());

    let mut pt = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd);
    TrackPopupMenu(menu, TPM_RIGHTBUTTON_FLAG, pt.x, pt.y, 0, hwnd, std::ptr::null());
    PostMessageW(hwnd, WM_NULL_MSG, 0, 0);
    DestroyMenu(menu);
}

unsafe extern "system" fn tray_wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let taskbar_msg = TASKBAR_CREATED_MSG.load(Ordering::SeqCst);
    let activate_msg = ACTIVATE_MSG.load(Ordering::SeqCst);
    if taskbar_msg != 0 && msg == taskbar_msg {
        add_icon(hwnd);
    } else if activate_msg != 0 && msg == activate_msg {
        // 新实例启动时通过广播该注册消息唤醒已有窗口，不依赖窗口标题
        show_main(hwnd);
        return 0;
    } else if msg == WM_TRAY {
        let ev = (lparam as u32) & 0xFFFF;
        if ev == WM_LBUTTONUP_MSG || ev == WM_LBUTTONDBLCLK_MSG {
            show_main(hwnd);
            return 0;
        }
        if ev == WM_RBUTTONUP_MSG || ev == WM_CONTEXTMENU_MSG {
            show_menu(hwnd);
            return 0;
        }
    } else if msg == WM_COMMAND_MSG {
        let id = (wparam & 0xFFFF) as usize;
        if id == MENU_SHOW {
            show_main(hwnd);
            return 0;
        }
        if id == MENU_EXIT {
            EXIT_REQUESTED.store(true, Ordering::SeqCst);
            PostMessageW(hwnd, WM_CLOSE_MSG, 0, 0);
            return 0;
        }
    }

    let orig = ORIG_PROC.load(Ordering::SeqCst);
    if orig != 0 {
        let proc: WNDPROC = std::mem::transmute(orig);
        CallWindowProcW(proc, hwnd, msg, wparam, lparam)
    } else {
        DefWindowProcW(hwnd, msg, wparam, lparam)
    }
}

pub fn init(hwnd_raw: isize) {
    unsafe {
        let hwnd = hwnd_raw as HWND;
        MAIN_HWND.store(hwnd_raw, Ordering::SeqCst);
        let taskbar_msg = RegisterWindowMessageW(wide("TaskbarCreated").as_ptr());
        TASKBAR_CREATED_MSG.store(taskbar_msg, Ordering::SeqCst);
        let activate_msg = RegisterWindowMessageW(wide("MinimaActivateExistingInstance").as_ptr());
        ACTIVATE_MSG.store(activate_msg, Ordering::SeqCst);
        // 程序默认以管理员权限运行（高完整性级别），需放行来自资源管理器（中完整性）的托盘/唤起消息，
        // 但不再整体放行 WM_COMMAND，避免中完整性进程伪造菜单命令
        ChangeWindowMessageFilterEx(hwnd, taskbar_msg, MSGFLT_ALLOW, std::ptr::null_mut());
        ChangeWindowMessageFilterEx(hwnd, activate_msg, MSGFLT_ALLOW, std::ptr::null_mut());
        ChangeWindowMessageFilterEx(hwnd, WM_TRAY, MSGFLT_ALLOW, std::ptr::null_mut());
        let orig = GetWindowLongPtrW(hwnd, GWLP_WNDPROC);
        if orig != 0 {
            ORIG_PROC.store(orig, Ordering::SeqCst);
            SetWindowLongPtrW(hwnd, GWLP_WNDPROC, tray_wndproc as *const () as usize as isize);
        }
        add_icon(hwnd);
    }
}

/// 通知已在运行的实例显示主窗口（通过注册消息广播，不依赖窗口标题）
pub fn broadcast_activate() {
    let mut msg = ACTIVATE_MSG.load(Ordering::SeqCst);
    if msg == 0 {
        // 新实例尚未初始化托盘消息，按名称注册会得到系统范围内相同的消息 ID
        msg = unsafe { RegisterWindowMessageW(wide("MinimaActivateExistingInstance").as_ptr()) };
    }
    if msg == 0 {
        return;
    }
    unsafe {
        // HWND_BROADCAST = 0xFFFF
        PostMessageW(0xFFFF as HWND, msg, 0, 0);
    }
}

pub fn hide_main() {
    let raw = MAIN_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        let _ = ShowWindow(raw as HWND, SW_HIDE_CMD);
    }
}

pub fn exit_requested() -> bool {
    EXIT_REQUESTED.load(Ordering::SeqCst)
}

/// 主窗口当前是否可见且未最小化（隐藏到托盘/最小化时用于暂停界面推送与自回收工作集）
pub fn is_main_visible() -> bool {
    let raw = MAIN_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return false;
    }
    unsafe {
        IsWindowVisible(raw as HWND) != 0 && IsIconic(raw as HWND) == 0
    }
}

pub fn destroy() {
    let raw = MAIN_HWND.load(Ordering::SeqCst);
    if raw == 0 {
        return;
    }
    unsafe {
        let nid = base_nid(raw as HWND);
        Shell_NotifyIconW(NIM_DELETE, &nid);
    }
}
