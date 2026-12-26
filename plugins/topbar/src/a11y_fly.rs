//! Accessibility for the tray overflow (hidden icons) flyout.
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;

pub(crate) const WM_A11Y_FLY_ACT: u32 = WM_APP + 204;
pub(crate) const WM_A11Y_FLY_SEL: u32 = WM_APP + 205;
const ROOT: NodeId = NodeId(1);

fn node_id(i: usize) -> NodeId { NodeId(i as u64 + 2) }
fn item_id(n: NodeId) -> Option<usize> { (n.0 >= 2).then(|| (n.0 - 2) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
    static FOCUS: Cell<i32> = const { Cell::new(-1) };
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let Some(i) = item_id(request.target_node) else { return };
        let msg = match request.action {
            Action::Click => WM_A11Y_FLY_ACT,
            Action::Focus => WM_A11Y_FLY_SEL,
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
        b.as_mut()?.update_if_active(build_tree)
    });
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn get_object(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    crate::a11y::log(&format!("fly WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", hwnd as usize));
    let r = handle_get_object(wp, lp);
    match r { Some(r) => r, None => DefWindowProcW(hwnd, msg, wp, lp) }
}

fn label_for(ix: usize) -> String {
    TAPPS.with_borrow(|icons| {
        icons.get(ix).map(|ti| {
            let s = ti.tip.lines().next().unwrap_or("").trim();
            if !s.is_empty() { s.to_string() } else if !ti.key.is_empty() { ti.key.clone() } else {
                t!("Значок трея", "Tray icon", ja: "タスクトレイのアイコン", pt: "Ícone da bandeja", zh: "托盘图标", cs: "Ikona oznamovací oblasti", es: "Icono de la bandeja", de: "Taskleistensymbol", fr: "Icône de zone de notification", tr: "Bildirim alanı simgesi", tw: "系統匣圖示", ko: "트레이 아이콘", uk: "Значок лотка").into()
            }
        }).unwrap_or_default()
    })
}

fn build_tree() -> TreeUpdate {
    let hwnd = WINDOW.get() as HWND;
    let mut rc: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc); }
    let hidden = over_idx();
    let cols = fly_cols(hidden.len());
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    for (n, &ix) in hidden.iter().enumerate() {
        let r = tray::overflow_icon_bounds(n, cols);
        let mut node = Node::new(Role::Button);
        node.set_label(label_for(ix));
        node.set_bounds(Rect::new(r.left as f64, r.top as f64, r.right as f64, r.bottom as f64));
        node.add_action(Action::Click);
        node.add_action(Action::Focus);
        let nid = node_id(n);
        nodes.push((nid, node));
        children.push(nid);
    }
    let mut root = Node::new(Role::Window);
    root.set_label(t!("Скрытые значки", "Hidden icons", ja: "隠れているアイコン", pt: "Ícones ocultos", zh: "隐藏的图标", cs: "Skryté ikony", es: "Iconos ocultos", de: "Ausgeblendete Symbole", fr: "Icônes cachées", tr: "Gizli simgeler", tw: "隱藏的圖示", ko: "숨겨진 아이콘", uk: "Приховані значки"));
    root.set_bounds(Rect::new(0.0, 0.0, rc.right as f64, rc.bottom as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    let mut f = FOCUS.get();
    if hidden.is_empty() { f = -1; } else if f < 0 || f as usize >= hidden.len() { f = 0; FOCUS.set(0); }
    let focus = if f >= 0 { node_id(f as usize) } else { ROOT };
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}

pub(crate) unsafe fn prepare(hwnd: HWND) {
    let _ = hwnd;
    FOCUS.set(0);
    popups::set_fly_hot(0);
}

pub(crate) unsafe fn on_focus(focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
    if focused {
        let len = over_idx().len();
        if len > 0 {
            let mut f = FOCUS.get();
            if f < 0 || f as usize >= len { f = 0; FOCUS.set(0); }
            popups::set_fly_hot(f);
            sync();
            InvalidateRect(WINDOW.get() as HWND, null(), 0);
        }
    }
}

unsafe fn activate(hwnd: HWND, n: i32) {
    let hidden = over_idx();
    if n < 0 || n as usize >= hidden.len() { return; }
    let click = TAPPS.with_borrow(|icons| {
        let t = &icons[hidden[n as usize]];
        (t.hwnd, t.uid, t.cb, t.ver)
    });
    crate::a11y::log(&format!("fly activate n={n}"));
    tray_click(click, true);
    sync();
    InvalidateRect(hwnd, null(), 0);
}

pub(crate) unsafe fn on_message(hwnd: HWND, msg: u32, wp: WPARAM) -> bool {
    if msg == WM_A11Y_FLY_ACT {
        activate(hwnd, wp as i32);
        true
    } else if msg == WM_A11Y_FLY_SEL {
        let len = over_idx().len();
        let n = (wp as i32).clamp(0, len.saturating_sub(1) as i32);
        FOCUS.set(n);
        popups::set_fly_hot(n);
        sync();
        InvalidateRect(hwnd, null(), 0);
        true
    } else {
        false
    }
}

pub(crate) unsafe fn on_keydown(hwnd: HWND, wp: WPARAM) -> bool {
    let hidden = over_idx();
    let len = hidden.len();
    if len == 0 { return false; }
    let vk = wp as u16;
    let f = FOCUS.get().clamp(0, len as i32 - 1);
    if vk == VK_APPS || (vk == VK_F10 && GetKeyState(VK_SHIFT as i32) < 0) {
        if let Some(&ix) = hidden.get(f as usize) {
            let click = TAPPS.with_borrow(|icons| {
                let t = &icons[ix];
                (t.hwnd, t.uid, t.cb, t.ver)
            });
            tray_click(click, false);
            return true;
        }
    }
    match vk {
        VK_RETURN | VK_SPACE => {
            activate(hwnd, f);
            return true;
        }
        VK_TAB => return true, // arrows walk the hidden icons; Tab does not
        VK_RIGHT | VK_DOWN | VK_LEFT | VK_UP | VK_HOME | VK_END => {}
        _ => return false,
    }
    let next = match vk {
        VK_LEFT | VK_UP => (f - 1).rem_euclid(len as i32),
        VK_RIGHT | VK_DOWN => (f + 1) % len as i32,
        VK_HOME => 0,
        _ => len as i32 - 1,
    };
    FOCUS.set(next);
    popups::set_fly_hot(next);
    crate::a11y::log(&format!("fly focus n={next} name={:?}", label_for(hidden[next as usize])));
    sync();
    InvalidateRect(hwnd, null(), 0);
    true
}
