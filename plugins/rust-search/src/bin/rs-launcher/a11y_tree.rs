//! rs-launcher accessibility tree: input, results, menu and purge panel nodes.
use crate::*;
use crate::a11y::{LIST, LIVE, MENU, PURGE, ROOT, INPUT, INPUT_RUN, menu_id, purge_id, row_id};
use accesskit::{Action, Live, Node, Rect, Role, TextPosition, TextSelection, TreeId, TreeInfo, TreeUpdate};

fn char_index(text: &str, utf16: usize) -> usize {
    let mut units = 0;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16 { return i; }
        units += c.len_utf16();
    }
    text.chars().count()
}

fn char_lengths(text: &str) -> Vec<u8> {
    text.chars().map(|c| c.len_utf8() as u8).collect()
}

fn menu_label(item: usize, pinned: bool, search_pinned: bool) -> String {
    if item == 4 && pinned {
        return winrust_common::t!("Убрать из Пуска", "Remove from Start", ja: "スタートから削除", pt: "Remover do Iniciar", zh: "从开始菜单移除", es: "Quitar de Inicio", de: "Aus Start entfernen", fr: "Retirer de Démarrer", tr: "Başlat'tan kaldır", tw: "從開始功能表移除", uk: "Прибрати з Пуску").into();
    }
    if item == 5 && search_pinned {
        return winrust_common::t!("Открепить в поиске", "Unpin from search", ja: "検索のピン留めを外す", pt: "Desafixar da busca", zh: "取消搜索置顶", es: "Dejar de fijar en la búsqueda", de: "In der Suche lösen", fr: "Désépingler de la recherche", tr: "Aramadaki sabitlemeyi kaldır", tw: "取消搜尋置頂", ko: "검색 고정 해제", uk: "Відкріпити з пошуку").into();
    }
    menu_labels()[item].to_string()
}

pub(crate) unsafe fn build_tree(hwnd: HWND) -> TreeUpdate {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    st(|s| tree_of(s, rc.right, rc.bottom))
}

fn tree_of(s: &St, w: i32, hgt: i32) -> TreeUpdate {
    let p = |v: i32| (v as f32 * s.scale).round() as i32;
    let top = p(history_h(s));
    let text = String::from_utf16_lossy(&s.text);
    let (input_label, placeholder): (&str, String) = if s.run {
        (winrust_common::t!("Команда", "Command", tw: "命令"), winrust_common::t!("Программа, папка, документ или сайт", "Type a program, folder, document or website", tw: "輸入程式、資料夾、文件或網站").to_string())
    } else if s.rename.is_some() {
        (winrust_common::t!("Новое имя", "New name", tw: "新名稱"), String::new())
    } else {
        (winrust_common::t!("Поиск", "Search", tw: "搜尋"), winrust_common::t!("Файлы, приложения, команды", "Files, apps, commands", tw: "檔案、應用程式、命令").to_string())
    };
    let input_rect = Rect::new(p(PAD) as f64, top as f64, (w - p(PAD)).max(0) as f64, (top + p(INPUT_H)) as f64);
    let mut input = Node::new(Role::TextInput);
    input.set_label(input_label);
    input.set_value(text.clone());
    if !placeholder.is_empty() { input.set_placeholder(placeholder); }
    input.set_bounds(input_rect);
    input.add_action(Action::Focus);
    input.add_action(Action::Click);
    input.add_action(Action::SetValue);
    input.set_children([INPUT_RUN]);
    let (range, cursor) = (s.range(), s.cursor());
    input.set_text_selection(TextSelection {
        anchor: TextPosition { node: INPUT_RUN, character_index: char_index(&text, range.start) },
        focus: TextPosition { node: INPUT_RUN, character_index: char_index(&text, cursor) },
    });
    let mut run = Node::new(Role::TextRun);
    run.set_value(text.clone());
    run.set_character_lengths(char_lengths(&text));
    run.set_bounds(input_rect);

    let mut nodes = vec![(INPUT, input), (INPUT_RUN, run)];
    let mut children = vec![INPUT, LIVE];
    let rows_top = top + p(INPUT_H + PAD);
    let row_h = (ROW_H as f32 * s.scale).round() as i32;
    let mut selected_text = String::new();
    let mut list_children = Vec::new();
    if s.purge.is_none() {
        let end = (s.top + MAX_ROWS).min(s.results.len());
        for i in s.top..end {
            let path = &s.results[i];
            let (title, mut sub) = if s.run { run_labels(path, s.run_src.get(i).copied()) } else { labels(path) };
            if !s.run && winrust_common::search::is_pinned(&s.pins, path) {
                sub = format!("{}  \u{00B7}  {sub}", winrust_common::t!("Закреплено", "Pinned", tw: "已置頂"));
            }
            if i == s.sel {
                let typed_generic = s.run && matches!(s.run_src.get(i).copied(), Some(run::Src::Typed)) && run::describe(path).is_none();
                selected_text = if typed_generic {
                    String::new()
                } else if sub.is_empty() {
                    title.clone()
                } else {
                    format!("{title}, {sub}")
                };
            }
            let mut row = Node::new(Role::ListItem);
            row.set_label(title);
            if !sub.is_empty() { row.set_description(sub); }
            let y0 = rows_top + (i - s.top) as i32 * row_h;
            row.set_bounds(Rect::new(p(PAD) as f64, (y0 + p(2)) as f64, (w - p(PAD)).max(0) as f64, (y0 + row_h - p(2)) as f64));
            row.set_selected(i == s.sel);
            row.set_position_in_set(i + 1);
            row.set_size_of_set(s.results.len());
            row.add_action(Action::Click);
            row.add_action(Action::Focus);
            nodes.push((row_id(i), row));
            list_children.push(row_id(i));
        }
    }
    if !list_children.is_empty() {
        let n = list_children.len() as i32;
        let mut list = Node::new(Role::List);
        list.set_label(winrust_common::t!("Результаты", "Results", tw: "結果"));
        list.set_bounds(Rect::new(p(PAD) as f64, rows_top as f64, (w - p(PAD)).max(0) as f64, (rows_top + n * row_h) as f64));
        list.set_children(list_children);
        nodes.push((LIST, list));
        children.push(LIST);
    }

    if let Some(m) = &s.menu {
        let (l, t0, r, b) = menu_rect(s, m);
        let (pad, ih) = (p(MENU_PAD), p(MENU_ITEM_H));
        let pinned = !s.run && start_pinned(&m.path);
        let search_pinned = !s.run && winrust_common::search::is_pinned(&s.pins, &m.path);
        let mut items = Vec::new();
        for (i, &item) in m.items.iter().enumerate().take(m.len) {
            let y0 = t0 + pad + i as i32 * ih;
            let mut node = Node::new(Role::MenuItem);
            node.set_label(menu_label(item, pinned, search_pinned));
            node.set_bounds(Rect::new((l + pad) as f64, y0 as f64, (r - pad) as f64, (y0 + ih) as f64));
            node.add_action(Action::Click);
            nodes.push((menu_id(i), node));
            items.push(menu_id(i));
        }
        let mut menu = Node::new(Role::Menu);
        menu.set_label(winrust_common::t!("Действия", "Actions", tw: "動作"));
        menu.set_bounds(Rect::new(l as f64, t0 as f64, r as f64, b as f64));
        menu.set_children(items);
        nodes.push((MENU, menu));
        children.push(MENU);
    }

    let mut live_text = String::new();
    if let Some(pv) = purge_view(s) {
        let mut title = pv.title.0.clone();
        if !pv.path.is_empty() { title.push('\n'); title.push_str(&pv.path); }
        for (line, ..) in &pv.lines { title.push('\n'); title.push_str(line); }
        if !pv.note.is_empty() { title.push('\n'); title.push_str(&pv.note); }
        live_text = title.clone();
        let mut buttons = Vec::new();
        for (i, (rect, label, _, _)) in pv.buttons.iter().enumerate() {
            let mut b = Node::new(Role::Button);
            b.set_label(*label);
            b.set_bounds(Rect::new(rect.0 as f64, rect.1 as f64, rect.2 as f64, rect.3 as f64));
            b.add_action(Action::Click);
            nodes.push((purge_id(i), b));
            buttons.push(purge_id(i));
        }
        let mut group = Node::new(Role::Group);
        group.set_label(pv.title.0.clone());
        group.set_bounds(Rect::new(p(PAD) as f64, rows_top as f64, (w - p(PAD)).max(0) as f64, hgt as f64));
        group.set_children(buttons);
        nodes.push((PURGE, group));
        children.push(PURGE);
    } else if s.stale {
        // results of the previous query are still shown while the new ones are being found
    } else if !selected_text.is_empty() {
        live_text = selected_text;
    } else if !s.text.is_empty() {
        live_text = winrust_common::t!("Нет результатов", "No results", tw: "無結果").into();
    }
    let mut live = Node::new(Role::Status);
    live.set_live(Live::Polite);
    live.set_label(live_text);
    live.set_bounds(Rect::new(p(PAD) as f64, (rows_top + p(ROW_H)).max(hgt - p(FOOT_H)) as f64, (w - p(PAD)).max(0) as f64, hgt as f64));
    nodes.push((LIVE, live));

    let mut root = Node::new(Role::Window);
    root.set_label(if s.run { winrust_common::t!("Выполнить — WinRust", "Run — WinRust", tw: "執行 — WinRust").to_string() } else { launcher_title().to_string() });
    root.set_bounds(Rect::new(0.0, 0.0, w as f64, hgt as f64));
    root.set_children(children);
    nodes.push((ROOT, root));
    let focus = if s.ta > 0.0 { INPUT } else { ROOT };
    TreeUpdate { nodes, tree: Some(TreeInfo::new(ROOT)), tree_id: TreeId::ROOT, focus }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16_positions_and_byte_lengths_match_the_accesskit_text_run() {
        let text = "aя😀";
        // UTF-16 units: a [0..1], я [1..2], 😀 [2..4]
        assert_eq!(char_index(text, 0), 0);
        assert_eq!(char_index(text, 1), 1);
        assert_eq!(char_index(text, 2), 2);
        assert_eq!(char_index(text, 4), 3);
        assert_eq!(char_index(text, 99), 3);
        let lens = char_lengths(text);
        assert_eq!(lens, [1, 2, 4]);
        assert_eq!(lens.iter().map(|&n| n as usize).sum::<usize>(), text.len());
    }
}
