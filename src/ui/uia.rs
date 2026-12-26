//! UIA/MSAA provider for the installer window through AccessKit.
use super::a11y::{box_for, focusables, log as a11y_log, name, settings_text, valid_focus};
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, Toggled, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;

pub(crate) const WM_A11Y_ACT: u32 = WM_APP + 20;
pub(crate) const WM_A11Y_FOCUS: u32 = WM_APP + 21;
const ROOT: NodeId = NodeId(1);
const LABEL_BASE: u64 = 1_000_000;
const DIALOG_NODE: NodeId = NodeId(900_001);

fn node_id(id: usize) -> NodeId { NodeId(id as u64 + 2) }
fn item_id(n: NodeId) -> Option<usize> {
    (n.0 >= 2 && n.0 < LABEL_BASE).then(|| (n.0 - 2) as usize)
}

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
    WINDOW.set(hwnd as isize);
    let focused = GetFocus() == hwnd;
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd), focused, Actions { hwnd: hwnd as isize });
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

pub(crate) unsafe fn on_message(hwnd: HWND, msg: u32, wp: WPARAM) -> bool {
    if msg == WM_A11Y_ACT {
        a11y_log(&format!("WM_A11Y_ACT id={wp}"));
        click(hwnd, wp);
        sync();
        InvalidateRect(hwnd, null(), 0);
        true
    } else if msg == WM_A11Y_FOCUS {
        a11y_log(&format!("WM_A11Y_FOCUS id={wp}"));
        super::a11y::FOCUS.set(Some(wp));
        SetForegroundWindow(hwnd);
        sync();
        InvalidateRect(hwnd, null(), 0);
        true
    } else {
        false
    }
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

fn state_text(i: usize) -> String {
    let l = desk::State::read().look(i);
    if let Some((w, _)) = l.word {
        return w.into();
    }
    if INSTALLED[i].load(Relaxed) {
        if PLUGINS[i].group != CLEANUP {
            t!("Установлен", "Installed", ja: "インストール済み", pt: "Instalado", zh: "已安装", es: "Instalado", de: "Installiert", fr: "Installé", tr: "Yüklü", tw: "已安裝", uk: "Установлено").into()
        } else {
            t!("Применён", "Applied", ja: "適用済み", pt: "Aplicado", zh: "已应用", es: "Aplicado", de: "Angewendet", fr: "Appliqué", tr: "Uygulandı", tw: "已套用", uk: "Застосовано").into()
        }
    } else {
        String::new()
    }
}

fn item_node(id: usize, w: f32, nodes: &mut Vec<(NodeId, Node)>) -> Option<NodeId> {
    let b = box_for(id, w)?;
    let role = if (ID_CHECK..ID_CHECK + PLUGINS.len()).contains(&id) || id == ID_SWITCH {
        Role::CheckBox
    } else if id == ID_UPDATE {
        Role::Link
    } else {
        Role::Button
    };
    let mut n = Node::new(role);
    n.set_label(&name(id));
    n.set_bounds(rect_node(b));
    n.add_action(Action::Focus);
    let mut disabled = false;
    if role == Role::CheckBox {
        let (on, desc) = if id == ID_SWITCH {
            let on = SETTINGS.get().is_some_and(|i| if PLUGINS[i].name == "rust-search" { keep_windows_search() } else { !od_hidden() });
            let desc = SETTINGS.get().map(|i| settings_text(i).2).unwrap_or_default();
            (on, desc)
        } else {
            let i = id - ID_CHECK;
            let on = if UPD_ONLY.get() { PICK[i].load(Relaxed) } else { SELECTED[i].load(Relaxed) };
            disabled = locked(i);
            (on, state_text(i))
        };
        n.set_toggled(if on { Toggled::True } else { Toggled::False });
        if !desc.is_empty() { n.set_description(&desc); }
    }
    if id == ID_MAIN && desk::primary().1 == 3 { disabled = true; }
    if disabled {
        n.set_disabled();
    } else {
        n.add_action(Action::Click);
    }
    let nid = node_id(id);
    nodes.push((nid, n));
    Some(nid)
}

fn label_node(id: u64, text: &str, w: f32, b: Box4, nodes: &mut Vec<(NodeId, Node)>) -> NodeId {
    let mut n = Node::new(Role::Label);
    n.set_label(text);
    n.set_value(text);
    n.set_bounds(rect_node(b));
    let nid = NodeId(LABEL_BASE + id);
    nodes.push((nid, n));
    let _ = w;
    nid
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
    let mut label_seq = 0u64;
    let mut add_label = |text: &str, b: Box4, nodes: &mut Vec<(NodeId, Node)>| {
        label_seq += 1;
        label_node(label_seq, text, w, b, nodes)
    };

    let dialog = DIALOG.with_borrow(|d| d.as_ref().map(|d| (d.title.clone(), d.text.clone())));
    if let Some((title, text)) = dialog {
        let (d, _, _) = dialog_boxes(w);
        let mut dlg = Node::new(Role::Dialog);
        dlg.set_label(&title);
        dlg.set_bounds(rect_node(d));
        let mut kids = Vec::new();
        let txt_b = [d[0] + 24.0, d[1] + 58.0, d[2] - 24.0, d[3] - 70.0];
        kids.push(add_label(&text, txt_b, &mut nodes));
        for id in focusables() {
            if let Some(nid) = item_node(id, w, &mut nodes) { kids.push(nid); }
        }
        dlg.set_children(kids);
        nodes.push((DIALOG_NODE, dlg));
        children.push(DIALOG_NODE);
    } else {
        // status line and page labels
        let msg = MSG.lock().unwrap().clone();
        if !msg.0.is_empty() {
            children.push(add_label(&msg.0, [20.0, 400.0, w - 20.0, 594.0], &mut nodes));
        }
        if PAGE.get() == 2 {
            let title = if REMOVING_ALL.get() {
                t!("Удаление WinRust", "Removing WinRust", ja: "WinRust を削除中", pt: "Removendo a WinRust", zh: "正在移除 WinRust", es: "Quitando WinRust", de: "WinRust wird entfernt", fr: "Suppression de WinRust", tr: "WinRust kaldırılıyor", tw: "正在移除 WinRust", uk: "Видалення WinRust")
            } else {
                t!("Установка WinRust", "Installing WinRust", ja: "WinRust をインストール中", pt: "Instalando a WinRust", zh: "正在安装 WinRust", es: "Instalando WinRust", de: "WinRust wird installiert", fr: "Installation de WinRust", tr: "WinRust yükleniyor", tw: "正在安裝 WinRust", uk: "Встановлення WinRust")
            };
            children.push(add_label(title, [0.0, 456.0, w, 594.0], &mut nodes));
        }
        if let Some(i) = SETTINGS.get() {
            let (title, label, sub) = settings_text(i);
            let (d, _, _) = settings_boxes(w);
            children.push(add_label(&title, [d[0] + 24.0, d[1] + 22.0, d[2] - 24.0, d[1] + 50.0], &mut nodes));
            children.push(add_label(&label, [d[0] + 40.0, d[1] + 84.0, d[2] - 40.0, d[1] + 104.0], &mut nodes));
            children.push(add_label(&sub, [d[0] + 40.0, d[1] + 104.0, d[2] - 40.0, d[1] + 124.0], &mut nodes));
        }
        for id in focusables() {
            if let Some(nid) = item_node(id, w, &mut nodes) { children.push(nid); }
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
    let focus = match valid_focus() {
        Some(id) if focusables().contains(&id) => node_id(id),
        _ => if DIALOG.with_borrow(|d| d.is_some()) { DIALOG_NODE } else { ROOT },
    };
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}
