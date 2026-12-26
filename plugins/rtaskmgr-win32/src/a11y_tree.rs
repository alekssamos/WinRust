//! Task Manager accessibility tree: navigation, header, page content, live status and the Run dialog.
use crate::*;
use crate::a11y::*;
use accesskit::{Action, Live, Node, NodeId, Rect, Role, TreeId, TreeInfo, TreeUpdate};
use winapi::shared::windef::{HWND, RECT};
use winapi::um::winuser::GetClientRect;

pub(crate) fn rect(r: R) -> Rect {
    Rect::new(r.l as f64, r.t as f64, r.r as f64, r.b as f64)
}

pub(crate) fn zero() -> Rect { Rect::new(0.0, 0.0, 0.0, 0.0) }

fn app_title() -> String {
    t!("Диспетчер задач", "Task Manager", ja: "タスク マネージャー", pt: "Gerenciador de Tarefas", zh: "任务管理器", es: "Administrador de tareas", de: "Task-Manager", fr: "Gestionnaire des tâches", tr: "Görev Yöneticisi", tw: "工作管理員", uk: "Диспетчер завдань").into()
}

fn search_cue() -> String {
    t!("Имя, издатель или PID", "Name, publisher or PID", ja: "名前、発行元、または PID", pt: "Nome, editor ou PID", zh: "名称、发布者或 PID", es: "Nombre, editor o PID", de: "Name, Herausgeber oder PID", fr: "Nom, éditeur ou PID", tr: "Ad veya yayıncı ya da PID", tw: "名稱、發行者或 PID", uk: "Ім'я, видавець або PID").into()
}

fn build_nav(app: &App, ui: &Ui, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> NodeId {
    let mut kids = Vec::new();
    let mut toggle = Node::new(Role::Button);
    toggle.set_label(if ui.nav_open {
        t!("Свернуть навигацию", "Collapse navigation", ja: "ナビゲーションを折りたたむ", pt: "Recolher navegação", zh: "折叠导航", es: "Contraer navegación", de: "Navigation einklappen", fr: "Réduire la navigation", tr: "Gezintiyi daralt", tw: "摺疊導覽", uk: "Згорнути навігацію")
    } else {
        t!("Развернуть навигацию", "Expand navigation", ja: "ナビゲーションを展開", pt: "Expandir navegação", zh: "展开导航", es: "Expandir navegación", de: "Navigation ausklappen", fr: "Développer la navigation", tr: "Gezintiyi genişlet", tw: "展開導覽", uk: "Розгорнути навігацію")
    });
    toggle.set_bounds(lay.map_or_else(zero, |l| rect(l.nav_toggle)));
    toggle.add_action(Action::Click);
    nodes.push((NAV_TOGGLE, toggle));
    kids.push(NAV_TOGGLE);
    for (i, &(page, _, label)) in NAV.iter().enumerate() {
        let mut n = Node::new(Role::Tab);
        n.set_label(label);
        n.set_bounds(lay.and_then(|l| l.nav_items.get(i)).map_or_else(zero, |r| rect(*r)));
        n.set_selected(ui.page == page);
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        nodes.push((nav_id(i), n));
        kids.push(nav_id(i));
    }
    let mut nav = Node::new(Role::TabList);
    nav.set_label(t!("Страницы", "Pages", ja: "ページ", pt: "Páginas", zh: "页面", es: "Páginas", de: "Seiten", fr: "Pages", tr: "Sayfalar", tw: "頁面", uk: "Сторінки"));
    nav.set_bounds(lay.map_or_else(zero, |l| rect(l.nav)));
    nav.set_children(kids);
    let _ = app;
    nodes.push((NAV_PANE, nav));
    NAV_PANE
}

fn build_header(app: &App, ui: &Ui, d: &Data, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> NodeId {
    let mut kids = Vec::new();
    const TITLE_ID: NodeId = NodeId(20);
    const SEARCH_TOOLBAR: NodeId = NodeId(21);
    let mut title = Node::new(Role::Heading);
    title.set_label(page_title(ui.page));
    title.set_level(1);
    title.set_bounds(lay.map_or_else(zero, |l| rect(l.title)));
    nodes.push((TITLE_ID, title));
    kids.push(TITLE_ID);
    if ui.page_has_search() && !ui.run {
        let mut s = Node::new(Role::TextInput);
        s.set_label(t!("Поиск", "Search", ja: "検索", pt: "Pesquisar", zh: "搜索", es: "Buscar", de: "Suchen", fr: "Rechercher", tr: "Ara", tw: "搜尋", uk: "Пошук"));
        s.set_value(ui.search.clone());
        s.set_description(search_cue());
        s.set_bounds(lay.map_or_else(zero, |l| rect(l.search)));
        s.add_action(Action::Focus);
        s.add_action(Action::Click);
        s.add_action(Action::SetValue);
        nodes.push((SEARCH, s));
        kids.push(SEARCH);
    }
    if let Some(l) = lay {
        if !l.buttons.is_empty() {
            let mut btns = Vec::new();
            for (i, (r, btn, label, _)) in l.buttons.iter().enumerate() {
                let text = if label.is_empty() {
                    t!("Ещё", "More", ja: "その他", pt: "Mais", zh: "更多", es: "Más", de: "Mehr", fr: "Plus", tr: "Daha fazla", tw: "更多", uk: "Більше").to_string()
                } else {
                    (*label).to_string()
                };
                let mut n = Node::new(Role::Button);
                n.set_label(text);
                n.set_bounds(rect(*r));
                if app.btn_enabled(ui, d, *btn) {
                    n.add_action(Action::Click);
                } else {
                    n.set_disabled();
                }
                nodes.push((button_id(i), n));
                btns.push(button_id(i));
            }
            let mut tb = Node::new(Role::Toolbar);
            tb.set_label(t!("Действия", "Actions", ja: "操作", pt: "Ações", zh: "操作", es: "Acciones", de: "Aktionen", fr: "Actions", tr: "Eylemler", tw: "動作", uk: "Дії"));
            tb.set_bounds(rect(l.band));
            tb.set_children(btns);
            nodes.push((SEARCH_TOOLBAR, tb));
            kids.push(SEARCH_TOOLBAR);
        }
    }
    let mut h = Node::new(Role::Header);
    h.set_label(page_title(ui.page));
    h.set_bounds(lay.map_or_else(zero, |l| rect(l.band)));
    h.set_children(kids);
    nodes.push((HEADER, h));
    HEADER
}

fn build_run(app: &App, ui: &Ui, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> NodeId {
    let panel = lay.map_or_else(zero, |l| rect(l.run_panel));
    let mut kids = Vec::new();
    const LABEL_ID: NodeId = NodeId(22);
    let mut label = Node::new(Role::Label);
    label.set_value(t!("Открыть:", "Open:", ja: "開く:", pt: "Abrir:", zh: "打开:", es: "Abrir:", tw: "開啟：", uk: "Відкрити:", fr: "Ouvrir :", de: "Öffnen:", tr: "Aç:"));
    label.set_bounds(lay.map_or_else(zero, |l| rect(l.run_label)));
    nodes.push((LABEL_ID, label));
    kids.push(LABEL_ID);
    let mut input = Node::new(Role::TextInput);
    input.set_label(t!("Открыть:", "Open:", ja: "開く:", pt: "Abrir:", zh: "打开:", es: "Abrir:", tw: "開啟：", uk: "Відкрити:", fr: "Ouvrir :", de: "Öffnen:", tr: "Aç:"));
    input.set_value(app.run_input.text());
    input.set_bounds(lay.map_or_else(zero, |l| rect(l.run_input)));
    input.add_action(Action::Focus);
    input.add_action(Action::Click);
    input.add_action(Action::SetValue);
    nodes.push((RUN_INPUT, input));
    kids.push(RUN_INPUT);
    let items = [
        (RUN_OK, lay.map_or_else(zero, |l| rect(l.run_ok)), t!("ОК", "OK", ja: "OK", pt: "OK", zh: "确定", es: "Aceptar", tw: "確定", uk: "ОК"), true),
        (RUN_CANCEL, lay.map_or_else(zero, |l| rect(l.run_cancel)), t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", uk: "Скасувати"), false),
        (RUN_BROWSE, lay.map_or_else(zero, |l| rect(l.run_browse)), t!("Обзор…", "Browse…", ja: "参照…", pt: "Procurar…", zh: "浏览…", es: "Examinar…", tw: "瀏覽…", uk: "Огляд…", fr: "Parcourir…", de: "Durchsuchen…", tr: "Gözat…"), false),
    ];
    for (id, bounds, text, primary) in items {
        let mut b = Node::new(if primary { Role::DefaultButton } else { Role::Button });
        b.set_label(text);
        b.set_bounds(bounds);
        b.add_action(Action::Click);
        nodes.push((id, b));
        kids.push(id);
    }
    let mut dlg = Node::new(Role::Dialog);
    dlg.set_label(t!("Запустить новую задачу", "Run new task", ja: "新しいタスクの実行", pt: "Executar nova tarefa", zh: "运行新任务", es: "Ejecutar nueva tarea", de: "Neuen Task ausführen", fr: "Exécuter une nouvelle tâche", tr: "Yeni görev çalıştır", tw: "執行新工作", uk: "Запустити нове завдання"));
    dlg.set_bounds(panel);
    dlg.set_children(kids);
    let _ = ui;
    nodes.push((RUN_DIALOG, dlg));
    RUN_DIALOG
}

pub(crate) fn build_tree(app: &App) -> TreeUpdate {
    let hwnd: HWND = app.win.handle.hwnd().unwrap_or(std::ptr::null_mut());
    let mut rc: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetClientRect(hwnd, &mut rc); }
    let (w, h) = (rc.right.max(1), rc.bottom.max(1));
    let ui = app.ui.borrow();
    let d = app.data.borrow();
    let lay = ui.lay.as_ref();
    let mut nodes = Vec::new();
    let mut children = Vec::new();
    children.push(build_nav(app, &ui, lay, &mut nodes));
    children.push(build_header(app, &ui, &d, lay, &mut nodes));
    let content_kids = crate::a11y_pages::content(app, &ui, &d, lay, &mut nodes);
    let mut content = Node::new(Role::Region);
    content.set_label(page_title(ui.page));
    content.set_bounds(lay.map_or_else(|| Rect::new(0.0, 0.0, w as f64, h as f64), |l| rect(l.body)));
    content.set_children(content_kids);
    nodes.push((CONTENT, content));
    children.push(CONTENT);
    if ui.run {
        children.push(build_run(app, &ui, lay, &mut nodes));
    }
    let mut live = Node::new(Role::Status);
    live.set_live(Live::Polite);
    live.set_label(live_text());
    live.set_bounds(Rect::new(0.0, (h - 24).max(0) as f64, w as f64, h as f64));
    nodes.push((LIVE, live));
    children.push(LIVE);
    let mut root = Node::new(Role::Window);
    root.set_label(app_title());
    root.set_bounds(Rect::new(0.0, 0.0, w as f64, h as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus: ROOT }
}
