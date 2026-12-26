//! Topbar accessibility tree: bar item scanning, ordering and UIA node building.
use super::*;
use accesskit::{Action, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};

pub(crate) const ROOT: NodeId = NodeId(1);
pub(crate) fn node_id(id: i32) -> NodeId { NodeId((id as i64 + 100_000) as u64) }
pub(crate) fn item_id(n: NodeId) -> Option<i32> { (n.0 >= 2).then(|| (n.0 as i64 - 100_000) as i32) }

pub(crate) unsafe fn scan(hwnd: HWND) -> Vec<(i32, RECT)> {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let (len, horizontal) = if vert() { (rc.bottom, false) } else { (rc.right, true) };
    let l = if horizontal { layout(rc.right) } else { layout(rc.bottom) };
    let mut out: Vec<(i32, RECT)> = Vec::new();
    let mut i = 0;
    while i < len {
        let id = hit_layout(&l, i);
        let start = i;
        i += 1;
        while i < len && hit_layout(&l, i) == id {
            i += 1;
        }
        if id != NONE {
            let r = if horizontal {
                RECT { left: start, top: 0, right: i, bottom: rc.bottom }
            } else {
                RECT { left: 0, top: start, right: rc.right, bottom: i }
            };
            out.push((id, r));
        }
    }
    out
}

fn in_tray(id: i32) -> bool {
    id == TAPP || (id > TAPP && id < TAPP + 100) || matches!(id, LANG | WIFI_I | VOL_I | BAT_I | DEV_I | CLOCK | SHOWDESK | BELL)
}

fn in_buttons(id: i32) -> bool {
    id >= 0 || matches!(id, SEARCH | TASKVIEW | TRASH | TOOLS | GEAR)
}

pub(crate) fn items_for(mode: u8, segs: &[(i32, RECT)]) -> Vec<i32> {
    match mode {
        0 => segs.iter().filter_map(|(id, _)| in_tray(*id).then_some(*id)).collect(),
        1 => segs.iter().filter_map(|(id, _)| in_buttons(*id).then_some(*id)).collect(),
        _ => {
            // desktop Tab ring: Start first, then the taskbar buttons, then the tray and Show desktop
            let mut v: Vec<i32> = segs.iter().filter_map(|(id, _)| in_buttons(*id).then_some(*id)).collect();
            if let Some(p) = v.iter().position(|&x| x == 0) {
                let s = v.remove(p);
                v.insert(0, s);
            }
            v.extend(segs.iter().filter_map(|(id, _)| in_tray(*id).then_some(*id)));
            v
        }
    }
}

pub(crate) fn label(id: i32) -> String {
    let s = unsafe { super::popups::tip_text(id) };
    if s.trim().is_empty() {
        t!("Элемент панели", "Bar item", ja: "バーの項目", pt: "Item da barra", zh: "任务栏项目", cs: "Položka panelu", es: "Elemento de la barra", de: "Leistenelement", fr: "Élément de la barre", tr: "Çubuk öğesi", tw: "工作列項目", ko: "작업 표시줄 항목", uk: "Елемент панелі").into()
    } else {
        s.lines().next().unwrap_or("").trim().to_string()
    }
}

pub(crate) unsafe fn build_tree(hwnd: HWND) -> TreeUpdate {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let segs = scan(hwnd);
    let focus = crate::a11y::focused_id();
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    for (id, r) in &segs {
        let mut n = Node::new(Role::Button);
        n.set_label(label(*id));
        n.set_bounds(Rect::new(r.left as f64, r.top as f64, r.right as f64, r.bottom as f64));
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        let nid = node_id(*id);
        nodes.push((nid, n));
        children.push(nid);
    }
    let mut root = Node::new(Role::Window);
    root.set_label(t!("Панель задач WinRust", "WinRust taskbar", ja: "WinRust タスクバー", pt: "Barra de tarefas WinRust", zh: "WinRust 任务栏", cs: "Hlavní panel WinRust", es: "Barra de tareas de WinRust", de: "WinRust-Taskleiste", fr: "Barre des tâches WinRust", tr: "WinRust görev çubuğu", tw: "WinRust 工作列", ko: "WinRust 작업 표시줄", uk: "Панель завдань WinRust"));
    root.set_bounds(Rect::new(0.0, 0.0, rc.right as f64, rc.bottom as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    let focus_id = focus.filter(|id| segs.iter().any(|(i, _)| i == id)).map(node_id).unwrap_or(ROOT);
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: focus_id }
}
