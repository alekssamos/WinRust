//! UIA provider for the installer window through AccessKit (Step 1: root + primary button).
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;
use super::a11y::{box_for, focusables, log as a11y_log, name, valid_focus};

pub(crate) const WM_A11Y_ACT: u32 = WM_APP + 20;
pub(crate) const WM_A11Y_FOCUS: u32 = WM_APP + 21;
const ROOT: NodeId = NodeId(1);

fn node_id(id: usize) -> NodeId { NodeId(id as u64 + 2) }
fn item_id(n: NodeId) -> Option<usize> { (n.0 >= 2).then(|| (n.0 - 2) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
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
        unsafe { PostMessageW(self.hwnd as HWND, msg, id, 0); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(build_tree()) }
}

pub(crate) unsafe fn init(hwnd: HWND) {
    a11y_log("uia init begin");
    WINDOW.set(hwnd as isize);
    let focused = GetFocus() == hwnd;
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd), focused, Actions { hwnd: hwnd as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
    a11y_log("uia init done");
}

pub(crate) unsafe fn handle_get_object(wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let has = ADAPTER.with(|a| a.try_borrow().map(|b| b.is_some()).unwrap_or(false));
    a11y_log(&format!("uia handle adapter={has} lp={lp:#x}"));
    let mut act = Activation;
    let res = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => { a11y_log("  borrow fail"); return None } };
        let Some(ad) = b.as_mut() else { a11y_log("  no adapter"); return None };
        ad.handle_wm_getobject(accesskit_windows::WPARAM(wp), accesskit_windows::LPARAM(lp), &mut act)
    });
    res.map(|r| { let l: accesskit_windows::LRESULT = r.into(); l.0 })
}

pub(crate) unsafe fn sync() {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_if_active(build_tree)
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn focus_changed(focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
}

fn rect_node(b: Box4) -> Rect {
    let s = scale() as f64;
    Rect::new(b[0] as f64 * s, b[1] as f64 * s, b[2] as f64 * s, b[3] as f64 * s)
}

fn build_tree() -> TreeUpdate {
    let hwnd = WINDOW.get() as HWND;
    let w = unsafe {
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        rc.right as f32 / scale()
    };
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    // Step 1 spike: one element, the primary button.
    if focusables().contains(&ID_MAIN) {
        if let Some(b) = box_for(ID_MAIN, w) {
            let mut n = Node::new(Role::Button);
            n.set_label(&name(ID_MAIN));
            n.set_bounds(rect_node(b));
            n.add_action(Action::Click);
            n.add_action(Action::Focus);
            nodes.push((node_id(ID_MAIN), n));
            children.push(node_id(ID_MAIN));
        }
    }
    let mut root = Node::new(Role::Window);
    root.set_label("WinRust [a11y-v2]");
    let r = unsafe {
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        Rect::new(0.0, 0.0, rc.right as f64, rc.bottom as f64)
    };
    root.set_bounds(r);
    root.set_children(children);
    nodes.push((ROOT, root));
    let focus = if valid_focus() == Some(ID_MAIN) { node_id(ID_MAIN) } else { ROOT };
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}
