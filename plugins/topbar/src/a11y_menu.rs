//! Accessibility for the bar's right-click / context menus (topbar_fly window with Kind::Menu).
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;

pub(crate) const WM_A11Y_MENU_ACT: u32 = WM_APP + 206;
pub(crate) const WM_A11Y_MENU_FOCUS: u32 = WM_APP + 207;
const ROOT: NodeId = NodeId(1);

fn node_id(i: usize) -> NodeId { NodeId(i as u64 + 2) }
fn item_index(n: NodeId) -> Option<usize> { (n.0 >= 2).then(|| (n.0 - 2) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let Some(i) = item_index(request.target_node) else { return };
        let msg = match request.action {
            Action::Click => WM_A11Y_MENU_ACT,
            Action::Focus => WM_A11Y_MENU_FOCUS,
            _ => return,
        };
        unsafe { PostMessageW(self.hwnd as HWND, msg, i, 0); }
    }
}

struct Activation;
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(build_tree()) }
}

pub(crate) unsafe fn init(hwnd: HWND) {
    WINDOW.set(hwnd as isize);
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd), false, Actions { hwnd: hwnd as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
}

pub(crate) unsafe fn reset() {
    ADAPTER.with(|a| *a.borrow_mut() = None);
    WINDOW.set(0);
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

pub(crate) unsafe fn sync() {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_if_active(build_tree)
    });
    if let Some(e) = events { e.raise(); }
}

unsafe fn on_focus(focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
    if focused { sync(); }
}

fn menu_label() -> String {
    t!("Меню", "Menu", ja: "メニュー", pt: "Menu", zh: "菜单", es: "Menú", de: "Menü", fr: "Menu", tr: "Menü", tw: "選單", ko: "메뉴", uk: "Меню").to_string()
}

fn build_tree() -> TreeUpdate {
    let hwnd = WINDOW.get() as HWND;
    let mut rc: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc); }
    let (title, sub, entries) = crate::fly::menu_snapshot();
    let any_on = entries.iter().any(|e| !e.head && e.on);
    let total = entries.iter().filter(|e| !e.head).count();
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    let mut pos = 0usize;
    for (i, e) in entries.iter().enumerate() {
        let b = Rect::new(e.bounds.0 as f64, e.bounds.1 as f64, e.bounds.2 as f64, e.bounds.3 as f64);
        if e.head {
            let mut n = Node::new(Role::Label);
            n.set_label(e.label.clone());
            n.set_bounds(b);
            nodes.push((node_id(i), n));
            children.push(node_id(i));
            continue;
        }
        pos += 1;
        let mut n = Node::new(Role::MenuItem);
        let label = if e.sub.is_empty() { e.label.clone() } else { format!("{}, {}", e.label, e.sub) };
        n.set_label(label);
        if !e.hint.is_empty() { n.set_keyboard_shortcut(e.hint.clone()); }
        n.set_bounds(b);
        if any_on { n.set_toggled(e.on.into()); }
        n.set_position_in_set(pos);
        n.set_size_of_set(total);
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        nodes.push((node_id(i), n));
        children.push(node_id(i));
    }
    let mut root = Node::new(Role::Menu);
    root.set_label(if title.is_empty() { menu_label() } else { title });
    if !sub.is_empty() { root.set_description(sub); }
    root.set_bounds(Rect::new(0.0, 0.0, rc.right.max(1) as f64, rc.bottom.max(1) as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    let focus = crate::fly::menu_selected().map(node_id).unwrap_or(ROOT);
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}

pub(crate) unsafe fn message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_GETOBJECT => {
            crate::a11y::log(&format!("menu WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", hwnd as usize));
            let r = handle_get_object(wp, lp);
            crate::a11y::log(&format!("  UIA handled={}", r.is_some()));
            Some(match r { Some(r) => r, None => DefWindowProcW(hwnd, msg, wp, lp) })
        }
        WM_A11Y_MENU_ACT => { crate::fly::menu_pick(wp); Some(0) }
        WM_A11Y_MENU_FOCUS => { crate::fly::menu_select(wp); Some(0) }
        WM_SETFOCUS => { on_focus(true); None }
        WM_KILLFOCUS => { on_focus(false); None }
        _ => None,
    }
}
