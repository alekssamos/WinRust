//! Accessibility for rtaskmgr-win32: UIA/MSAA tree, focus events and UIA actions.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::*;
use accesskit::{Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, NodeId, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::{Cell, RefCell};
use std::io::Write as _;
use crate::draw::{PerfKind, perf_items_for};
use std::rc::Rc;
use winapi::shared::minwindef::{LPARAM, LRESULT, WPARAM};
use winapi::shared::windef::HWND;
use winapi::um::winuser::*;

pub(crate) const WM_A11Y_ACT: u32 = WM_APP + 0x60;
pub(crate) const WM_A11Y_FOCUS: u32 = WM_APP + 0x61;
pub(crate) const WM_A11Y_EXPAND: u32 = WM_APP + 0x62;
pub(crate) const WM_A11Y_SET_SEARCH: u32 = WM_APP + 0x63;
pub(crate) const WM_A11Y_SET_RUN: u32 = WM_APP + 0x64;

pub(crate) const ROOT: NodeId = NodeId(1);
pub(crate) const LIVE: NodeId = NodeId(2);
pub(crate) const NAV_PANE: NodeId = NodeId(10);
pub(crate) const NAV_TOGGLE: NodeId = NodeId(11);
pub(crate) const HEADER: NodeId = NodeId(12);
pub(crate) const CONTENT: NodeId = NodeId(13);
pub(crate) const SEARCH: NodeId = NodeId(14);
pub(crate) const RUN_DIALOG: NodeId = NodeId(15);
pub(crate) const RUN_INPUT: NodeId = NodeId(16);
pub(crate) const RUN_OK: NodeId = NodeId(17);
pub(crate) const RUN_CANCEL: NodeId = NodeId(18);
pub(crate) const RUN_BROWSE: NodeId = NodeId(19);

pub(crate) fn nav_id(i: usize) -> NodeId { NodeId(100 + i as u64) }
pub(crate) fn nav_index(n: NodeId) -> Option<usize> { (100..100 + NAV_ITEMS as u64).contains(&n.0).then(|| (n.0 - 100) as usize) }
pub(crate) fn button_id(i: usize) -> NodeId { NodeId(200 + i as u64) }
pub(crate) fn button_index(n: NodeId) -> Option<usize> { (200..300).contains(&n.0).then(|| (n.0 - 200) as usize) }
pub(crate) fn header_id(i: usize) -> NodeId { NodeId(300 + i as u64) }
pub(crate) fn header_index(n: NodeId) -> Option<usize> { (300..400).contains(&n.0).then(|| (n.0 - 300) as usize) }
pub(crate) fn perf_id(i: usize) -> NodeId { NodeId(400 + i as u64) }
pub(crate) fn perf_index(n: NodeId) -> Option<usize> { (400..500).contains(&n.0).then(|| (n.0 - 400) as usize) }
pub(crate) fn setting_id(card: usize) -> NodeId { NodeId(500 + card as u64 * 10) }
pub(crate) fn option_id(card: usize, opt: usize) -> NodeId { NodeId(501 + card as u64 * 10 + opt as u64) }
pub(crate) fn row_id(key: &str) -> NodeId {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.as_bytes() {
        h ^= u64::from(*b);
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    NodeId(1_000_000 + (h & 0x000f_ffff_ffff_ffff))
}
pub(crate) const NAV_ITEMS: usize = 11;

struct State {
    page: Option<Page>,
    sel: Option<String>,
    perf: Option<PerfKind>,
    toast: Option<String>,
    run: bool,
    live: String,
}

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
    static STATE: RefCell<State> = const { RefCell::new(State { page: None, sel: None, perf: None, toast: None, run: false, live: String::new() }) };
}

pub(crate) fn log(msg: &str) {
    let base = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from).unwrap_or_else(std::env::temp_dir).join("WinRust");
    let _ = std::fs::create_dir_all(&base);
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(base.join("a11y.log")) {
        let _ = writeln!(f, "rtaskmgr pid={} {msg}", std::process::id());
    }
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let target = request.target_node;
        let hwnd = self.hwnd as HWND;
        if request.action == Action::SetValue {
            if let Some(ActionData::Value(value)) = request.data {
                let msg = if target == SEARCH { WM_A11Y_SET_SEARCH } else if target == RUN_INPUT { WM_A11Y_SET_RUN } else { return };
                let raw = Box::into_raw(Box::new(String::from(value)));
                if unsafe { PostMessageW(hwnd, msg, 0, raw as isize) } == 0 {
                    unsafe { drop(Box::from_raw(raw)); }
                }
            }
            return;
        }
        let (msg, lp) = match request.action {
            Action::Click => (WM_A11Y_ACT, 0),
            Action::Focus => (WM_A11Y_FOCUS, 0),
            Action::Expand => (WM_A11Y_EXPAND, 1),
            Action::Collapse => (WM_A11Y_EXPAND, 0),
            _ => return,
        };
        unsafe { PostMessageW(hwnd, msg, target.0 as usize, lp); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        APP.with(|a| a.borrow().as_ref().map(|app| crate::a11y_tree::build_tree(app)))
    }
}

pub(crate) unsafe fn init(hwnd: HWND, app: &Rc<App>) {
    WINDOW.set(hwnd as isize);
    APP.with(|a| *a.borrow_mut() = Some(app.clone()));
    let ui = app.ui.borrow();
    STATE.with(|s| {
        let mut s = s.borrow_mut();
        s.page = Some(ui.page);
        s.sel = ui.sel.clone();
        s.perf = Some(ui.perf_sel);
        s.run = ui.run;
    });
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd as _), false, Actions { hwnd: hwnd as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
}

pub(crate) fn live_text() -> String { STATE.with(|s| s.borrow().live.clone()) }

pub(crate) unsafe fn on_activate(active: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(active)
    });
    if let Some(e) = events { e.raise(); }
}

fn prepare(app: &App) {
    let (page, sel, perf, toast, run, cols) = {
        let ui = app.ui.borrow();
        let cols = ui.lay.as_ref().map(|l| l.cols.clone()).unwrap_or_else(|| (0..columns(ui.page).len()).collect());
        (ui.page, ui.sel.clone(), ui.perf_sel, ui.toast.as_ref().map(|(t, _)| t.clone()), ui.run, cols)
    };
    let mut st = STATE.with(|s| std::mem::replace(&mut *s.borrow_mut(), State { page: None, sel: None, perf: None, toast: None, run: false, live: String::new() }));
    if st.page != Some(page) {
        st.page = Some(page);
        st.live = page_title(page).to_string();
    }
    if st.sel != sel {
        st.sel = sel;
        if let Some(key) = st.sel.as_ref() {
            let ui = app.ui.borrow();
            if let Some(row) = ui.rows.iter().find(|r| !r.header && &r.key == key) {
                st.live = crate::a11y_pages::row_summary(page, &cols, row);
            }
        }
    }
    if page == Page::Performance && st.perf != Some(perf) {
        st.perf = Some(perf);
        if let Some(it) = perf_items_for(&app.data.borrow(), Some(perf)).into_iter().next() {
            let mut t = it.big_title.clone();
            if !it.line1.is_empty() { t += ", "; t += &it.line1; }
            if !it.line2.is_empty() { t += ", "; t += &it.line2; }
            st.live = t;
        }
    }
    if let Some(t) = toast {
        if st.toast.as_deref() != Some(t.as_str()) {
            st.toast = Some(t.clone());
            st.live = t;
        }
    }
    if st.run != run {
        st.run = run;
        if run {
            st.live = t!("Запустить новую задачу", "Run new task", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务", es: "Ejecutar nueva tarea", de: "Neuen Task ausführen", fr: "Exécuter une nouvelle tâche", tr: "Yeni görev çalıştır", tw: "執行新工作", uk: "Запустити нове завдання").into();
        }
    }
    STATE.with(|s| *s.borrow_mut() = st);
}

pub(crate) unsafe fn sync() {
    let Some(app) = APP.with(|a| a.borrow().clone()) else { return };
    prepare(&app);
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_if_active(|| crate::a11y_tree::build_tree(&app))
    });
    if let Some(e) = events { e.raise(); }
}

unsafe fn handle_get_object(wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let mut act = Activation;
    let res = ADAPTER.with(|a| {
        let mut b = a.try_borrow_mut().ok()?;
        let ad = b.as_mut()?;
        ad.handle_wm_getobject(accesskit_windows::WPARAM(wp), accesskit_windows::LPARAM(lp), &mut act)
    });
    res.map(|r| { let l: accesskit_windows::LRESULT = r.into(); l.0 })
}

pub(crate) unsafe fn message(app: &Rc<App>, hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if msg == WM_GETOBJECT {
        log(&format!("WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", hwnd as usize));
        let r = handle_get_object(wp, lp);
        log(&format!("  UIA handled={}", r.is_some()));
        return Some(match r { Some(r) => r, None => DefWindowProcW(hwnd, msg, wp, lp) });
    }
    if msg == WM_ACTIVATE {
        let active = (wp & 0xffff) != 0;
        on_activate(active);
        return None;
    }
    if matches!(msg, WM_A11Y_ACT | WM_A11Y_FOCUS | WM_A11Y_EXPAND | WM_A11Y_SET_SEARCH | WM_A11Y_SET_RUN) {
        return Some(crate::a11y_act::message(app, hwnd, msg, wp, lp));
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_ids_are_stable_and_distinct() {
        assert_eq!(row_id("chrome.exe:123"), row_id("chrome.exe:123"));
        assert_ne!(row_id("chrome.exe:123"), row_id("chrome.exe:124"));
        assert!(row_id("x").0 >= 1_000_000);
    }

    #[test]
    fn nav_ids_decode_round_trip() {
        assert_eq!(NAV_ITEMS, NAV.len());
        for i in 0..NAV_ITEMS {
            assert_eq!(nav_index(nav_id(i)), Some(i));
        }
        assert_eq!(nav_index(NAV_TOGGLE), None);
    }
}

