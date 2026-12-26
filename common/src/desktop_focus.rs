//! Focus the desktop (Explorer's or rust-explorer's) after "Show desktop" / Win+M, so the screen reader reads its icons.
use windows_sys::Win32::{
    Foundation::HWND,
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            BringWindowToTop, FindWindowExW, FindWindowW, GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, IsWindow,
            IsWindowVisible, SetForegroundWindow, SwitchToThisWindow,
        },
    },
};

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

unsafe fn desktop_list(root: HWND) -> HWND {
    let list_cls = w("SysListView32");
    let def_cls = w("SHELLDLL_DefView");
    let direct = unsafe { FindWindowExW(root, std::ptr::null_mut(), list_cls.as_ptr(), std::ptr::null()) };
    if !direct.is_null() {
        return direct;
    }
    let def = unsafe { FindWindowExW(root, std::ptr::null_mut(), def_cls.as_ptr(), std::ptr::null()) };
    if !def.is_null() {
        return unsafe { FindWindowExW(def, std::ptr::null_mut(), list_cls.as_ptr(), std::ptr::null()) };
    }
    std::ptr::null_mut()
}

/// Bring the desktop window to the front and give its icon list the keyboard focus.
pub fn focus_desktop() {
    unsafe {
        let progman = w("Progman");
        let rs = w("rs-desktop");
        let mut root = FindWindowW(progman.as_ptr(), rs.as_ptr());
        if root.is_null() || IsWindowVisible(root) == 0 {
            root = FindWindowW(progman.as_ptr(), std::ptr::null());
        }
        if root.is_null() || IsWindowVisible(root) == 0 {
            let shell = GetShellWindow();
            if !shell.is_null() && IsWindowVisible(shell) != 0 {
                root = shell;
            }
        }
        if root.is_null() || IsWindow(root) == 0 {
            return;
        }
        let list = desktop_list(root);
        let me = GetCurrentThreadId();
        let fg = GetForegroundWindow();
        let ft = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
        let attach_fg = ft != 0 && ft != me && AttachThreadInput(me, ft, 1) != 0;
        BringWindowToTop(root);
        SetForegroundWindow(root);
        if GetForegroundWindow() != root {
            SwitchToThisWindow(root, 1);
        }
        let mut pid = 0u32;
        let dt = GetWindowThreadProcessId(root, &mut pid);
        let attach_desk = dt != 0 && dt != me && dt != ft && AttachThreadInput(me, dt, 1) != 0;
        let target = if !list.is_null() { list } else { root };
        SetFocus(target);
        if attach_desk {
            AttachThreadInput(me, dt, 0);
        }
        if attach_fg {
            AttachThreadInput(me, ft, 0);
        }
    }
}
