//! Accessibility for rs-launcher: UIA/MSAA tree, focus events and UIA actions.
use crate::*;
use accesskit::{Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, NodeId, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::{Cell, RefCell};
use std::io::Write as _;

pub(crate) const WM_A11Y_FOCUS: u32 = WM_APP + 21;
pub(crate) const WM_A11Y_ACT: u32 = WM_APP + 22;
pub(crate) const WM_A11Y_SEL: u32 = WM_APP + 23;
pub(crate) const WM_A11Y_MENU: u32 = WM_APP + 24;
pub(crate) const WM_A11Y_PURGE: u32 = WM_APP + 25;
pub(crate) const WM_A11Y_SET_TEXT: u32 = WM_APP + 26;

pub(crate) const ROOT: NodeId = NodeId(1);
pub(crate) const INPUT: NodeId = NodeId(2);
pub(crate) const INPUT_RUN: NodeId = NodeId(3);
pub(crate) const LIVE: NodeId = NodeId(4);
pub(crate) const LIST: NodeId = NodeId(5);
pub(crate) const MENU: NodeId = NodeId(6);
pub(crate) const PURGE: NodeId = NodeId(7);

pub(crate) fn row_id(i: usize) -> NodeId { NodeId(1000 + i as u64) }
pub(crate) fn menu_id(i: usize) -> NodeId { NodeId(1_000_000 + i as u64) }
pub(crate) fn purge_id(i: usize) -> NodeId { NodeId(2_000_000 + i as u64) }
fn row_of(n: NodeId) -> Option<usize> { (n.0 >= 1000 && n.0 < 1_000_000).then(|| (n.0 - 1000) as usize) }
fn menu_of(n: NodeId) -> Option<usize> { (n.0 >= 1_000_000 && n.0 < 2_000_000).then(|| (n.0 - 1_000_000) as usize) }
fn purge_of(n: NodeId) -> Option<usize> { (n.0 >= 2_000_000).then(|| (n.0 - 2_000_000) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

pub(crate) fn log(msg: &str) {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("WinRust");
    let _ = std::fs::create_dir_all(&base);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(base.join("a11y.log")) {
        let _ = writeln!(f, "rs-launcher pid={} {msg}", std::process::id());
    }
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let (hwnd, target, action) = (self.hwnd as HWND, request.target_node, request.action);
        if action == Action::SetValue {
            if target == INPUT && let Some(ActionData::Value(value)) = request.data {
                let raw = Box::into_raw(Box::new(String::from(value)));
                if unsafe { PostMessageW(hwnd, WM_A11Y_SET_TEXT, 0, raw as isize) } == 0 {
                    unsafe { drop(Box::from_raw(raw)); }
                }
            }
            return;
        }
        if !matches!(action, Action::Click | Action::Focus) {
            return;
        }
        let (msg, wp) = if matches!(target, ROOT | INPUT | INPUT_RUN | LIVE | LIST) {
            (WM_A11Y_FOCUS, 0usize)
        } else if let Some(i) = row_of(target) {
            (if action == Action::Click { WM_A11Y_ACT } else { WM_A11Y_SEL }, i)
        } else if let Some(i) = menu_of(target) {
            (WM_A11Y_MENU, i)
        } else if let Some(i) = purge_of(target) {
            (WM_A11Y_PURGE, i)
        } else {
            return;
        };
        unsafe { PostMessageW(hwnd, msg, wp, 0); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(unsafe { crate::a11y_tree::build_tree(WINDOW.get() as HWND) }) }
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
        b.as_mut()?.update_if_active(|| crate::a11y_tree::build_tree(hwnd))
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn on_focus(focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn message(hwnd: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if m == WM_GETOBJECT {
        log(&format!("WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", hwnd as usize));
        let r = handle_get_object(wp, lp);
        log(&format!("  UIA handled={}", r.is_some()));
        return Some(match r {
            Some(r) => r,
            None => DefWindowProcW(hwnd, m, wp, lp),
        });
    }
    match m {
        WM_A11Y_FOCUS => {
            SetForegroundWindow(hwnd);
            SetFocus(hwnd);
            sync();
            Some(0)
        }
        WM_A11Y_ACT => {
            let i = wp;
            let ok = st(|s| s.results.get(i).is_some() && s.rename.is_none() && s.menu.is_none() && s.purge.is_none());
            if ok {
                st(|s| s.sel = i);
                open(hwnd, false);
            }
            Some(0)
        }
        WM_A11Y_SEL => {
            let i = wp;
            if st(|s| s.results.get(i).is_some() && s.purge.is_none() && s.menu.is_none()) {
                let cur = st(|s| s.sel);
                move_sel(i as isize - cur as isize);
                start_anim(hwnd);
                sync();
                InvalidateRect(hwnd, null(), 0);
            }
            Some(0)
        }
        WM_A11Y_MENU => {
            let i = wp;
            if st(|s| s.menu.as_ref().is_some_and(|m| i < m.len)) {
                run_menu(hwnd, i);
            }
            Some(0)
        }
        WM_A11Y_PURGE => {
            purge_press(hwnd, wp);
            Some(0)
        }
        WM_A11Y_SET_TEXT => {
            let text = *Box::from_raw(lp as *mut String);
            if st(|s| s.menu.is_none() && s.purge.is_none()) {
                st(|s| {
                    let max = if s.run { 2048 } else { 200 };
                    s.text = text.encode_utf16().take(max).collect();
                    s.pending_input = None;
                    s.reset_edit(false);
                });
                text_changed(hwnd);
            }
            Some(0)
        }
        _ => None,
    }
}
