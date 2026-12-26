//! Page content of the Task Manager accessibility tree: tables, performance, insights and settings.
use crate::*;
use crate::a11y::*;
use crate::draw::{ROW_H, SettingId, perf_items_for, setting_on, setting_text};
use accesskit::{Action, Node, NodeId, Rect, Role};
use crate::a11y_tree::{rect, zero};

const TABLE_TOOLBAR: NodeId = NodeId(31);
const TABLE_LIST: NodeId = NodeId(32);
const PERF_LIST: NodeId = NodeId(33);
const PERF_DETAIL: NodeId = NodeId(34);
const INSIGHTS: NodeId = NodeId(35);
const SETTINGS: NodeId = NodeId(36);

pub(crate) fn row_summary(page: Page, cols: &[usize], row: &Row) -> String {
    let titles = columns(page);
    let mut parts = Vec::new();
    for &ci in cols {
        let Some(val) = row.cells.get(ci).map(String::as_str).filter(|s| !s.is_empty()) else { continue };
        let title = titles.get(ci).map_or("", |c| c.title);
        if title.is_empty() { parts.push(val.to_string()); } else { parts.push(format!("{title}: {val}")); }
    }
    parts.join(", ")
}

fn push_label(nodes: &mut Vec<(NodeId, Node)>, id: NodeId, text: String, bounds: Rect) -> NodeId {
    let mut n = Node::new(Role::Label);
    n.set_value(text);
    n.set_bounds(bounds);
    nodes.push((id, n));
    id
}

fn table(page: Page, ui: &Ui, scale: f64, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    let mut out = Vec::new();
    let Some(l) = lay else { return out };
    let titles = columns(page);
    if !ui.rows.is_empty() {
        let mut headers = Vec::new();
        for (at, &ci) in l.cols.iter().enumerate() {
            let Some(&x0) = l.col_x.get(at) else { continue };
            let Some(&x1) = l.col_x.get(at + 1) else { continue };
            let Some(col) = titles.get(ci) else { continue };
            let r = R::new(x0, l.header.t, x1, l.header.b);
            let mut n = Node::new(Role::ColumnHeader);
            n.set_label(col.title);
            n.set_bounds(rect(r));
            n.add_action(Action::Click);
            nodes.push((header_id(at), n));
            headers.push(header_id(at));
        }
        let mut tb = Node::new(Role::Toolbar);
        tb.set_label(t!("Столбцы", "Columns", ja: "列", pt: "Colunas", zh: "列", es: "Columnas", de: "Spalten", fr: "Colonnes", tr: "Sütunlar", tw: "欄位", uk: "Стовпці"));
        tb.set_bounds(rect(l.header));
        tb.set_children(headers);
        nodes.push((TABLE_TOOLBAR, tb));
        out.push(TABLE_TOOLBAR);
    }
    let rh = (ROW_H * scale).round().max(1.0) as i32;
    let first = (ui.scroll.max(0.0) / rh as f64).floor() as usize;
    let visible = ((l.rows_area.h().max(rh) as f64 / rh as f64).ceil() as usize + 2).max(1);
    let end = (first + visible).min(ui.rows.len());
    let total = ui.rows.iter().filter(|r| !r.header).count();
    let mut pos = 0usize;
    let mut kids = Vec::new();
    for (i, row) in ui.rows.iter().enumerate().take(end).skip(first) {
        let y = l.rows_area.t + i as i32 * rh - ui.scroll.round() as i32;
        let bounds = Rect::new(l.rows_area.l as f64, y as f64, l.rows_area.r as f64, (y + rh) as f64);
        if row.header {
            let mut h = Node::new(Role::Header);
            h.set_label(row.cells.first().cloned().unwrap_or_default());
            h.set_bounds(bounds);
            let id = row_id(&row.key);
            nodes.push((id, h));
            kids.push(id);
            continue;
        }
        pos += 1;
        let mut n = Node::new(Role::ListItem);
        n.set_label(row_summary(page, &l.cols, row));
        if !row.tip.is_empty() { n.set_description(row.tip.clone()); }
        n.set_bounds(bounds);
        n.set_selected(ui.sel.as_deref() == Some(row.key.as_str()));
        n.set_position_in_set(pos);
        n.set_size_of_set(total);
        if row.depth > 0 { n.set_level(row.depth as usize + 1); }
        if row.expandable {
            n.set_expanded(row.expanded);
            n.add_action(if row.expanded { Action::Collapse } else { Action::Expand });
        }
        n.add_action(Action::Click);
        n.add_action(Action::Focus);
        let id = row_id(&row.key);
        nodes.push((id, n));
        kids.push(id);
    }
    if !kids.is_empty() {
        let mut list = Node::new(Role::List);
        list.set_label(page_title(page));
        list.set_bounds(rect(l.rows_area));
        list.set_children(kids);
        nodes.push((TABLE_LIST, list));
        out.push(TABLE_LIST);
    }
    out
}

fn performance(ui: &Ui, d: &Data, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    let mut out = Vec::new();
    let items = perf_items_for(d, Some(ui.perf_sel));
    let Some(l) = lay else { return out };
    if !d.cfg.summary && !l.perf_items.is_empty() {
        let mut kids = Vec::new();
        for (i, it) in items.iter().enumerate() {
            let Some(r) = l.perf_items.get(i) else { break };
            let mut text = it.title.clone();
            if !it.line1.is_empty() { text += ", "; text += &it.line1; }
            if !it.line2.is_empty() { text += ", "; text += &it.line2; }
            let mut n = Node::new(Role::ListItem);
            n.set_label(text);
            n.set_bounds(rect(*r));
            n.set_selected(it.kind == ui.perf_sel);
            n.add_action(Action::Click);
            n.add_action(Action::Focus);
            nodes.push((perf_id(i), n));
            kids.push(perf_id(i));
        }
        let mut list = Node::new(Role::List);
        list.set_label(page_title(Page::Performance));
        list.set_bounds(rect(l.perf_list));
        list.set_children(kids);
        nodes.push((PERF_LIST, list));
        out.push(PERF_LIST);
    }
    let item = items.iter().find(|i| i.kind == ui.perf_sel).or_else(|| items.first());
    if let Some(it) = item {
        let mut lines = Vec::new();
        if !it.device.is_empty() { lines.push(it.device.clone()); }
        for (k, v) in &it.stats { lines.push(format!("{k}: {v}")); }
        for (k, v) in &it.facts { lines.push(format!("{k}: {v}")); }
        let bounds = rect(l.perf_main);
        let mut kids = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let nid = NodeId(700 + i as u64);
            kids.push(push_label(nodes, nid, line.clone(), bounds));
        }
        let mut g = Node::new(Role::Group);
        g.set_label(it.big_title.clone());
        g.set_bounds(bounds);
        g.set_children(kids);
        nodes.push((PERF_DETAIL, g));
        out.push(PERF_DETAIL);
    }
    out
}

fn insights(d: &Data, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    let hints = d.hints();
    if hints.is_empty() { return Vec::new(); }
    let bounds = lay.map_or_else(zero, |l| rect(l.body));
    let mut p = Node::new(Role::Paragraph);
    p.set_label(hints.join("\n\n"));
    p.set_bounds(bounds);
    nodes.push((INSIGHTS, p));
    vec![INSIGHTS]
}

fn settings(ui: &Ui, d: &Data, lay: Option<&Lay>, scale: f64, nodes: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    let Some(l) = lay else { return Vec::new() };
    if l.setting_cards.is_empty() { return Vec::new(); }
    let mut cards = Vec::new();
    for (i, (r, id)) in l.setting_cards.iter().enumerate() {
        let (title, desc) = setting_text(*id);
        let mut kids = Vec::new();
        match id {
            SettingId::Theme => {
                let labels = [
                    t!("Светлая", "Light", ja: "ライト", pt: "Claro", zh: "浅色", es: "Claro", de: "Hell", fr: "Clair", tr: "Açık", tw: "淺色", uk: "Світла"),
                    t!("Тёмная", "Dark", ja: "ダーク", pt: "Escuro", zh: "深色", es: "Oscuro", de: "Dunkel", fr: "Sombre", tr: "Koyu", tw: "深色", uk: "Темна"),
                    t!("Системная", "System", ja: "システム", pt: "Sistema", zh: "系统", es: "Sistema", fr: "Système", tr: "Sistem", tw: "系統", uk: "Системна"),
                ];
                let ctl_w = (200.0 * scale).round() as i32;
                let ctl_l = r.r - ctl_w;
                let sw = ctl_w / 3;
                for (opt, label) in labels.iter().enumerate() {
                    let sr = R::new(ctl_l + opt as i32 * sw, r.t + (14.0 * scale).round() as i32, ctl_l + (opt as i32 + 1) * sw, r.b - (14.0 * scale).round() as i32);
                    let mut n = Node::new(Role::RadioButton);
                    n.set_label(*label);
                    n.set_bounds(rect(sr));
                    n.set_toggled((d.cfg.theme as usize == opt).into());
                    n.add_action(Action::Click);
                    let nid = option_id(i, opt);
                    nodes.push((nid, n));
                    kids.push(nid);
                }
            }
            _ => {
                let ctl_r = r.r - (16.0 * scale).round() as i32;
                let t_l = ctl_r - (44.0 * scale).round() as i32;
                let mid = (r.t + r.b) / 2;
                let dy = (10.0 * scale).round() as i32;
                let mut n = Node::new(Role::Switch);
                n.set_label(title);
                n.set_description(desc.clone());
                n.set_bounds(rect(R::new(t_l, mid - dy, ctl_r, mid + dy)));
                n.set_toggled(setting_on(*id, d).into());
                let enabled = !(*id == SettingId::Etw && !d.is_admin);
                if enabled { n.add_action(Action::Click); } else { n.set_disabled(); }
                let nid = setting_id(i);
                nodes.push((nid, n));
                kids.push(nid);
            }
        }
        let mut g = Node::new(Role::Group);
        g.set_label(title);
        g.set_description(desc);
        g.set_bounds(rect(*r));
        g.set_children(kids);
        let gid = NodeId(8100 + i as u64);
        nodes.push((gid, g));
        cards.push(gid);
    }
    let mut root = Node::new(Role::Group);
    root.set_label(page_title(ui.page));
    root.set_bounds(rect(l.body));
    root.set_children(cards);
    nodes.push((SETTINGS, root));
    vec![SETTINGS]
}

pub(crate) fn content(app: &App, ui: &Ui, d: &Data, lay: Option<&Lay>, nodes: &mut Vec<(NodeId, Node)>) -> Vec<NodeId> {
    match ui.page {
        Page::Performance => performance(ui, d, lay, nodes),
        Page::Insights => insights(d, lay, nodes),
        Page::Settings => settings(ui, d, lay, app.scale, nodes),
        _ if ui.has_table() => table(ui.page, ui, app.scale, lay, nodes),
        _ => Vec::new(),
    }
}
