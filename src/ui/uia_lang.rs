//! AccessKit UIA provider for the installer's language list popup.
use super::*;
use accesskit::{Action, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::RefCell;

pub(crate) const WM_A11Y_LANG_ACT: u32 = WM_APP + 22;
pub(crate) const WM_A11Y_LANG_SEL: u32 = WM_APP + 23;
const ROOT: NodeId = NodeId(1);

fn node_id(i: usize) -> NodeId { NodeId(i as u64 + 2) }
fn item_id(n: NodeId) -> Option<usize> { (n.0 >= 2).then(|| (n.0 - 2) as usize) }

thread_local! {
    static ADAPTER: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

struct Actions { hwnd: isize }
impl ActionHandler for Actions {
    fn do_action(&mut self, request: ActionRequest) {
        let Some(i) = item_id(request.target_node) else { return };
        let msg = match request.action {
            Action::Click => WM_A11Y_LANG_ACT,
            Action::Focus => WM_A11Y_LANG_SEL,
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
    let adapter = Adapter::new(accesskit_windows::HWND(hwnd), true, Actions { hwnd: hwnd as isize });
    ADAPTER.with(|a| *a.borrow_mut() = Some(adapter));
}

pub(crate) unsafe fn clear() {
    ADAPTER.with(|a| *a.borrow_mut() = None);
    WINDOW.set(0);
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

pub(crate) unsafe fn focus_changed(focused: bool) {
    let events = ADAPTER.with(|a| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    });
    if let Some(e) = events { e.raise(); }
}

fn build_tree() -> TreeUpdate {
    let hwnd = WINDOW.get() as HWND;
    let sel = LANG_SEL.with(|c| c.get());
    let (w, h) = unsafe {
        let mut rc: RECT = zeroed();
        GetClientRect(hwnd, &mut rc);
        (rc.right as f64, rc.bottom as f64)
    };
    let s = unsafe { lang_scale() } as f64;
    let pad = 4.0 * s;
    let ih = LANG_ITEM_H as f64 * s;
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    for (i, l) in LANGS.iter().enumerate() {
        let mut n = Node::new(Role::ListBoxOption);
        n.set_label(l.name());
        n.set_bounds(Rect::new(pad, pad + ih * i as f64, w - pad, pad + ih * (i as f64 + 1.0)));
        n.set_selected(i == sel);
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        let nid = node_id(i);
        nodes.push((nid, n));
        children.push(nid);
    }
    let mut root = Node::new(Role::ListBox);
    root.set_label(t!("Язык", "Language", ja: "言語", pt: "Idioma", zh: "语言", es: "Idioma", de: "Sprache", fr: "Langue", tr: "Dil", tw: "語言", uk: "Мова"));
    root.set_bounds(Rect::new(0.0, 0.0, w, h));
    root.set_children(children);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: node_id(sel.min(LANGS.len() - 1)) }
}
