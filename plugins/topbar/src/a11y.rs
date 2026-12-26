//! Topbar accessibility: UIA tree of the bar items, keyboard focus ring and Win+B/Win+Shift+B/desktop Tab navigation.
use super::*;
use crate::a11y_tree::{build_tree, item_id, items_for, scan};
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;
use std::io::Write as _;

pub(crate) const WM_A11Y_ACT: u32 = WM_APP + 201;
pub(crate) const WM_A11Y_FOCUS: u32 = WM_APP + 202;
pub(crate) const WM_NAV: u32 = WM_APP + 203;

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static NAV: Cell<Option<(u8, i32, isize)>> = const { Cell::new(None) }; // (mode: 0 tray, 1 buttons, 2 desktop ring; focused id; previous foreground)
}

pub(crate) fn focused_id() -> Option<i32> {
    NAV.with(|n| n.get().map(|(_, id, _)| id))
}

pub(crate) fn log(msg: &str) {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("WinRust");
    let _ = std::fs::create_dir_all(&base);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(base.join("a11y.log")) {
        let _ = writeln!(f, "topbar pid={} {msg}", std::process::id());
    }
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let Some(id) = item_id(request.target_node) else { return };
        let msg = match request.action {
            Action::Click => WM_A11Y_ACT,
            Action::Focus => WM_A11Y_FOCUS,
            _ => return,
        };
        unsafe { PostMessageW(self.hwnd as HWND, msg, id as usize, 0); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(unsafe { build_tree(WINDOW.get() as HWND) }) }
}

pub(crate) unsafe fn init(hwnd: HWND) {
    WINDOW.set(hwnd as isize);
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd), false, Actions { hwnd: hwnd as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
}

pub(crate) unsafe fn handle_get_object(wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let mut act = Activation;
    let res = ADAPTER.with(|a| {
        let mut b = a.try_borrow_mut().ok()?;
        let ad = b.as_mut()?;
        ad.handle_wm_getobject(accesskit_windows::WPARAM(wp), accesskit_windows::LPARAM(lp), &mut act)
    });
    res.map(|r| { let l: accesskit_windows::LRESULT = r.into(); l.0 })
}

pub(crate) unsafe fn sync() {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        let hwnd = WINDOW.get() as HWND;
        b.as_mut()?.update_if_active(|| build_tree(hwnd))
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn bar_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if msg == WM_GETOBJECT { return Some(get_object(hwnd, msg, wp, lp)); }
    if msg == WM_A11Y_ACT || msg == WM_A11Y_FOCUS || msg == WM_NAV { on_message(hwnd, msg, wp); return Some(0); }
    if msg == WM_KEYDOWN { return on_keydown(hwnd, wp).then_some(0); }
    if msg == WM_SETFOCUS || msg == WM_KILLFOCUS { on_focus(hwnd, msg == WM_SETFOCUS); }
    None
}
pub(crate) unsafe fn get_object(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    log(&format!("WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", hwnd as usize));
    let r = handle_get_object(wp, lp);
    log(&format!("  UIA handled={}", r.is_some()));
    match r {
        Some(r) => r,
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn set_noactivate(hwnd: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_NOACTIVATE as i32;
        let ex = if on { ex | flag } else { ex & !flag };
        SetWindowLongW(hwnd, GWL_EXSTYLE, ex);
    }
}

unsafe fn enter(hwnd: HWND, mode: u8, want: Option<i32>) {
    let segs = scan(hwnd);
    let items = items_for(mode, &segs);
    let Some(&first) = items.first() else { return };
    let id = want.filter(|w| items.contains(w)).unwrap_or(first);
    let prev = NAV.with(|n| n.get().map(|(_, _, p)| p)).unwrap_or_else(|| GetForegroundWindow() as isize);
    set_noactivate(hwnd, false);
    NAV.set(Some((mode, id, prev)));
    log(&format!("NAV enter mode={mode} id={id} name={:?}", crate::a11y_tree::label(id)));
    winrust_common::fg::force(hwnd);
    sync();
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn leave(hwnd: HWND, restore_fg: bool) {
    let Some((_, _, prev)) = NAV.replace(None) else { return };
    set_noactivate(hwnd, true);
    if restore_fg && prev != 0 && IsWindow(prev as HWND) != 0 {
        SetForegroundWindow(prev as HWND);
    }
    sync();
    InvalidateRect(hwnd, null(), 0);
}

pub(crate) unsafe fn on_message(hwnd: HWND, msg: u32, wp: WPARAM) -> bool {
    if msg == WM_A11Y_ACT {
        let id = wp as i32;
        log(&format!("WM_A11Y_ACT id={id}"));
        click(id, true, false);
        sync();
        InvalidateRect(hwnd, null(), 0);
        true
    } else if msg == WM_A11Y_FOCUS {
        let id = wp as i32;
        let mode = if in_tray_id(id) { 0 } else { 1 };
        enter(hwnd, mode, Some(id));
        true
    } else if msg == WM_NAV {
        let mode = if wp <= 1 { wp as u8 } else { 2 };
        let want = if mode == 2 && wp == 3 {
            let segs = scan(hwnd);
            items_for(2, &segs).last().copied()
        } else {
            None
        };
        enter(hwnd, mode, want);
        true
    } else {
        false
    }
}

fn in_tray_id(id: i32) -> bool {
    id == TAPP || (id > TAPP && id < TAPP + 100) || matches!(id, LANG | WIFI_I | VOL_I | BAT_I | DEV_I | CLOCK | SHOWDESK | BELL)
}

pub(crate) unsafe fn on_keydown(hwnd: HWND, wp: WPARAM) -> bool {
    let Some((mode, cur, prev)) = NAV.get() else { return false };
    let vk = wp as u16;
    let segs = scan(hwnd);
    let items = items_for(mode, &segs);
    if items.is_empty() {
        leave(hwnd, true);
        return true;
    }
    let at = items.iter().position(|&x| x == cur).unwrap_or(0);
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    if vk == VK_APPS || (vk == VK_F10 && shift) {
        let id = cur;
        leave(hwnd, false);
        if id >= 1 { app_menu(hwnd, id); } else { click(id, false, false); }
        if crate::fly::open_kind() == Some(crate::fly::Kind::Menu) { crate::fly::menu_focus_first(); }
        return true;
    }
    match vk {
        VK_ESCAPE => {
            leave(hwnd, true);
            return true;
        }
        VK_RETURN | VK_SPACE => {
            log(&format!("NAV activate id={cur} name={:?}", crate::a11y_tree::label(cur)));
            click(cur, true, false);
            sync();
            InvalidateRect(hwnd, null(), 0);
            return true;
        }
        // tray navigation uses arrows only; Tab does not walk the tray icons
        VK_TAB if mode == 0 => return true,
        _ => {}
    }
    let next = match vk {
        VK_TAB if mode == 2 => {
            if shift {
                if at == 0 { leave(hwnd, true); return true; }
                at - 1
            } else {
                if at + 1 >= items.len() { leave(hwnd, true); return true; }
                at + 1
            }
        }
        VK_TAB => if shift { (at + items.len() - 1) % items.len() } else { (at + 1) % items.len() },
        VK_LEFT | VK_UP => (at + items.len() - 1) % items.len(),
        VK_RIGHT | VK_DOWN => (at + 1) % items.len(),
        VK_HOME => 0,
        VK_END => items.len() - 1,
        _ => return false,
    };
    let id = items[next];
    NAV.set(Some((mode, id, prev)));
    log(&format!("NAV focus id={id} name={:?}", crate::a11y_tree::label(id)));
    sync();
    InvalidateRect(hwnd, null(), 0);
    true
}

pub(crate) unsafe fn on_focus(hwnd: HWND, focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
    if !focused && NAV.with(|n| n.get().is_some()) {
        leave(hwnd, false);
    }
}

pub(crate) unsafe fn draw_focus(dc: HDC, hwnd: HWND) {
    let Some((mode, id, _)) = NAV.get() else { return };
    let segs = scan(hwnd);
    let Some((_, r)) = segs.iter().find(|(i, _)| *i == id) else { return };
    if !items_for(mode, &segs).contains(&id) { return; }
    let mut cr: RECT = zeroed();
    GetClientRect(hwnd, &mut cr);
    let (p, t) = (3, 3);
    let l = (r.left - p).max(0);
    let t0 = (r.top - p).max(0);
    let rr = (r.right + p).min(cr.right);
    let bb = (r.bottom + p).min(cr.bottom);
    let b = CreateSolidBrush(rgb(255, 214, 64));
    for rc in [
        RECT { left: l, top: t0, right: rr, bottom: t0 + t },
        RECT { left: l, top: bb - t, right: rr, bottom: bb },
        RECT { left: l, top: t0, right: l + t, bottom: bb },
        RECT { left: rr - t, top: t0, right: rr, bottom: bb },
    ] {
        FillRect(dc, &rc, b);
    }
    DeleteObject(b);
}
