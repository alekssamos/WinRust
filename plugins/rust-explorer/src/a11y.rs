//! Accessibility for the rust-explorer desktop icon list (UIA/MSAA through AccessKit).
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::{Cell, RefCell};
use std::io::Write as _;

const ROOT: NodeId = NodeId(1);
fn node_id(i: usize) -> NodeId { NodeId(i as u64 + 2) }
fn item_index(n: NodeId) -> Option<usize> { (n.0 >= 2).then(|| (n.0 - 2) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static LIST: Cell<isize> = const { Cell::new(0) };
    static ORIG: Cell<isize> = const { Cell::new(0) };
    static PENDING: Cell<bool> = const { Cell::new(false) };
}

fn log(msg: &str) {
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("WinRust");
    let _ = fs::create_dir_all(&base);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(base.join("a11y.log")) {
        let _ = writeln!(f, "rust-explorer pid={} {msg}", std::process::id());
    }
}

fn desktop_label() -> String {
    t!("Рабочий стол", "Desktop", ja: "デスクトップ", pt: "Área de Trabalho", zh: "桌面", es: "Escritorio", de: "Desktop", fr: "Bureau", tr: "Masaüstü", tw: "桌面", ko: "바탕 화면", uk: "Робочий стіл").to_string()
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let Some(i) = item_index(request.target_node) else { return };
        let act = match request.action {
            Action::Click => 2usize,
            Action::Focus => 1usize,
            _ => return,
        };
        unsafe { PostMessageW(self.hwnd as HWND, wm::WM_A11Y_DESK_ACT, i, act as isize); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> {
        let h = LIST.with(|c| c.get()) as HWND;
        (!h.is_null()).then(|| unsafe { build_tree(h) })
    }
}

pub(crate) unsafe fn init_desktop(list: HWND) {
    if list.is_null() {
        return;
    }
    LIST.set(list as isize);
    log(&format!("desktop list init hwnd={:#x}", list as usize));
    let adapter = Adapter::new(accesskit_windows::HWND(list), false, Actions { hwnd: list as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
    let old = GetWindowLongPtrW(list, GWLP_WNDPROC);
    ORIG.set(old);
    SetWindowLongPtrW(list, GWLP_WNDPROC, desktop_proc as *const () as isize);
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

unsafe fn build_tree(h: HWND) -> TreeUpdate {
    let mut rc: RECT = std::mem::zeroed();
    GetClientRect(h, &mut rc);
    let focused = SendMessageW(h, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize) as isize;
    let rows: Vec<(usize, String)> = ST.with_borrow(|st| {
        st.rows.iter().enumerate().filter(|(_, r)| !r.hdr).map(|(i, r)| (i, shown_name(&r.name, true))).collect()
    });
    let total = rows.len();
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    for (pos, (i, name)) in rows.into_iter().enumerate() {
        let selected = (SendMessageW(h, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED) != 0;
        let mut ir: RECT = std::mem::zeroed();
        ir.left = LVIR_BOUNDS as i32;
        let has = SendMessageW(h, LVM_GETITEMRECT, i, &mut ir as *mut _ as isize) != 0;
        let bounds = if has { Rect::new(ir.left as f64, ir.top as f64, ir.right as f64, ir.bottom as f64) } else { Rect::new(0.0, 0.0, 0.0, 0.0) };
        let mut n = Node::new(Role::ListItem);
        n.set_label(name);
        n.set_bounds(bounds);
        n.set_selected(selected);
        n.set_position_in_set(pos + 1);
        n.set_size_of_set(total);
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        nodes.push((node_id(i), n));
        children.push(node_id(i));
    }
    let mut root = Node::new(Role::ListBox);
    root.set_label(desktop_label());
    root.set_bounds(Rect::new(0.0, 0.0, rc.right.max(1) as f64, rc.bottom.max(1) as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    let focus = if focused >= 0 { node_id(focused as usize) } else { ROOT };
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}

unsafe fn sync_now(h: HWND) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_if_active(|| build_tree(h))
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn sync_desktop() {
    let h = LIST.with(|c| c.get()) as HWND;
    if h.is_null() || PENDING.replace(true) {
        return;
    }
    if PostMessageW(h, wm::WM_A11Y_DESK_SYNC, 0, 0) == 0 {
        PENDING.set(false);
    }
}

unsafe fn on_focus(h: HWND, focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
    if focused { sync_now(h); }
}

unsafe fn select_item(h: HWND, i: usize) {
    let mut it: LVITEMW = std::mem::zeroed();
    it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
    it.state = LVIS_SELECTED | LVIS_FOCUSED;
    SendMessageW(h, LVM_SETITEMSTATE, i, &it as *const _ as isize);
    SendMessageW(h, LVM_ENSUREVISIBLE, i, 0);
}

unsafe fn act_desktop(h: HWND, i: usize, act: usize) {
    log(&format!("desktop action item={i} act={act}"));
    select_item(h, i);
    let root = GetAncestor(h, GA_ROOT);
    if act == 1 {
        winrust_common::fg::force(root);
        SetFocus(h);
        sync_now(h);
        return;
    }
    let hit = ST.with_borrow(|st| st.rows.get(i).filter(|r| !r.hdr).map(|r| (exact::row_path(&st.dir, &r.name), r.dir)));
    if let Some((p, is_dir)) = hit {
        activate(root, p, is_dir);
    }
    sync_desktop();
}

unsafe fn message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_GETOBJECT => {
            log(&format!("desktop WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", h as usize));
            let r = handle_get_object(wp, lp);
            log(&format!("  UIA handled={}", r.is_some()));
            Some(match r { Some(r) => r, None => DefWindowProcW(h, msg, wp, lp) })
        }
        wm::WM_A11Y_DESK_ACT => { act_desktop(h, wp, lp as usize); Some(0) }
        wm::WM_A11Y_DESK_SYNC => { PENDING.set(false); sync_now(h); Some(0) }
        _ => None,
    }
}

pub(crate) unsafe extern "system" fn desktop_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(r) = message(h, msg, wp, lp) {
        return r;
    }
    let old = ORIG.with(|c| c.get());
    let r = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(old), h, msg, wp, lp);
    match msg {
        WM_SETFOCUS => on_focus(h, true),
        WM_KILLFOCUS => on_focus(h, false),
        _ => {}
    }
    r
}
