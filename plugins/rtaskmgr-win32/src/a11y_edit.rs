//! AccessKit providers for the two native EDIT controls (search and Run-new-task input).
#![allow(unsafe_op_in_unsafe_fn)]
use accesskit::{Action, ActionData, ActionHandler, ActionRequest, ActivationHandler, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use accesskit_windows::Adapter;
use std::cell::{Cell, RefCell};
use winapi::shared::minwindef::{LPARAM, LRESULT, WPARAM};
use winapi::shared::windef::{HWND, RECT};
use winapi::um::winuser::*;

const ROOT: NodeId = NodeId(1);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum EditKind { Search, Run }

thread_local! {
    static SEARCH: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static RUN: RefCell<Option<Adapter>> = const { RefCell::new(None) };
    static SEARCH_HWND: Cell<isize> = const { Cell::new(0) };
    static RUN_HWND: Cell<isize> = const { Cell::new(0) };
}

fn hwnd_of(kind: EditKind) -> HWND {
    let h = match kind { EditKind::Search => SEARCH_HWND.with(|c| c.get()), EditKind::Run => RUN_HWND.with(|c| c.get()) };
    h as HWND
}

fn edit_text(hwnd: HWND) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd);
        if n <= 0 { return String::new(); }
        let mut buf = vec![0u16; n as usize + 1];
        let m = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..m.max(0) as usize])
    }
}

fn build(hwnd: HWND, kind: EditKind) -> TreeUpdate {
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc); }
    let (label, desc) = match kind {
        EditKind::Search => (
            t!("Поиск", "Search", ja: "検索", pt: "Pesquisar", zh: "搜索", es: "Buscar", de: "Suchen", fr: "Rechercher", tr: "Ara", tw: "搜尋", uk: "Пошук").to_string(),
            t!("Имя, издатель или PID", "Name, publisher or PID", ja: "名前、発行元、または PID", pt: "Nome, editor ou PID", zh: "名称、发布者或 PID", es: "Nombre, editor o PID", de: "Name, Herausgeber oder PID", fr: "Nom, éditeur ou PID", tr: "Ad veya yayıncı ya da PID", tw: "名稱、發行者或 PID", uk: "Ім'я, видавець або PID").to_string(),
        ),
        EditKind::Run => (
            t!("Открыть:", "Open:", ja: "開く:", pt: "Abrir:", zh: "打开:", es: "Abrir:", tw: "開啟：", uk: "Відкрити:", fr: "Ouvrir :", de: "Öffnen:", tr: "Aç:").to_string(),
            String::new(),
        ),
    };
    let mut node = Node::new(Role::TextInput);
    node.set_label(label);
    node.set_value(edit_text(hwnd));
    if !desc.is_empty() { node.set_description(desc); }
    node.set_bounds(Rect::new(0.0, 0.0, rc.right.max(1) as f64, rc.bottom.max(1) as f64));
    node.add_action(Action::Focus);
    node.add_action(Action::Click);
    node.add_action(Action::SetValue);
    TreeUpdate { nodes: vec![(ROOT, node)], tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: ROOT }
}

struct Handler { parent: isize, kind: EditKind }
impl ActionHandler for Handler {
    fn do_action(&mut self, request: ActionRequest) {
        let parent = self.parent as HWND;
        match request.action {
            Action::SetValue => {
                let Some(ActionData::Value(value)) = request.data else { return };
                let msg = if self.kind == EditKind::Search { crate::a11y::WM_A11Y_SET_SEARCH } else { crate::a11y::WM_A11Y_SET_RUN };
                let raw = Box::into_raw(Box::new(String::from(value)));
                if unsafe { PostMessageW(parent, msg, 0, raw as isize) } == 0 {
                    unsafe { drop(Box::from_raw(raw)); }
                }
            }
            Action::Focus | Action::Click => {
                let id = if self.kind == EditKind::Search { crate::a11y::SEARCH.0 } else { crate::a11y::RUN_INPUT.0 };
                unsafe { PostMessageW(parent, crate::a11y::WM_A11Y_FOCUS, id as usize, 0); }
            }
            _ => {}
        }
    }
}

struct Activation { hwnd: isize, kind: EditKind }
impl ActivationHandler for Activation {
    fn request_initial_tree(&mut self) -> Option<TreeUpdate> { Some(build(self.hwnd as HWND, self.kind)) }
}

pub(crate) unsafe fn init(parent: HWND, search: HWND, run: HWND) {
    SEARCH_HWND.with(|c| c.set(search as isize));
    RUN_HWND.with(|c| c.set(run as isize));
    let a = Adapter::new(accesskit_windows::HWND(search as _), false, Handler { parent: parent as isize, kind: EditKind::Search });
    SEARCH.with(|c| *c.borrow_mut() = Some(a));
    let a = Adapter::new(accesskit_windows::HWND(run as _), false, Handler { parent: parent as isize, kind: EditKind::Run });
    RUN.with(|c| *c.borrow_mut() = Some(a));
}

unsafe fn get_object(kind: EditKind, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let (hwnd, mut act) = (hwnd_of(kind), Activation { hwnd: hwnd_of(kind) as isize, kind });
    let run = |a: &RefCell<Option<Adapter>>| {
        let mut b = a.try_borrow_mut().ok()?;
        let ad = b.as_mut()?;
        let r = ad.handle_wm_getobject(accesskit_windows::WPARAM(wp), accesskit_windows::LPARAM(lp), &mut act)?;
        let l: accesskit_windows::LRESULT = r.into();
        Some(l.0)
    };
    let r = match kind { EditKind::Search => SEARCH.with(run), EditKind::Run => RUN.with(run) };
    let _ = hwnd;
    r
}

pub(crate) unsafe fn sync(kind: EditKind) {
    let hwnd = hwnd_of(kind);
    let run = |a: &RefCell<Option<Adapter>>| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_if_active(|| build(hwnd, kind))
    };
    let events = match kind { EditKind::Search => SEARCH.with(run), EditKind::Run => RUN.with(run) };
    if let Some(e) = events { e.raise(); }
}

unsafe fn on_focus(kind: EditKind, focused: bool) {
    if focused { sync(kind); }
    let run = |a: &RefCell<Option<Adapter>>| {
        let mut b = match a.try_borrow_mut() { Ok(b) => b, Err(_) => return None };
        b.as_mut()?.update_window_focus_state(focused)
    };
    let events = match kind { EditKind::Search => SEARCH.with(run), EditKind::Run => RUN.with(run) };
    if let Some(e) = events { e.raise(); }
}

pub(crate) unsafe fn message(kind: EditKind, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let hwnd = hwnd_of(kind);
    match msg {
        WM_GETOBJECT => {
            crate::a11y::log(&format!("edit {:?} WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x}", kind, hwnd as usize));
            let r = get_object(kind, wp, lp);
            crate::a11y::log(&format!("  UIA handled={}", r.is_some()));
            Some(match r { Some(r) => r, None => DefWindowProcW(hwnd, msg, wp, lp) })
        }
        WM_SETFOCUS => { sync(kind); None }
        WM_KILLFOCUS => { on_focus(kind, false); None }
        _ => None,
    }
}
