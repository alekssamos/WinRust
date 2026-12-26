//! Keyboard navigation and screen-reader focus for the bar's menu flyout.
use super::*;

thread_local! {
    static SEL: Cell<Option<usize>> = const { Cell::new(None) };
}

fn selectable(i: usize) -> bool {
    MITEMS.with_borrow(|m| m.get(i).is_some_and(|it| !it.head))
}

fn selectable_indices() -> Vec<usize> {
    MITEMS.with_borrow(|m| m.iter().enumerate().filter(|(_, it)| !it.head).map(|(i, _)| i).collect())
}

pub(crate) fn reset() {
    SEL.set(None);
}

pub(crate) fn selected() -> Option<usize> {
    SEL.get().filter(|&i| selectable(i))
}

pub(crate) fn select(i: usize) {
    if !selectable(i) || SEL.get() == Some(i) {
        return;
    }
    SEL.set(Some(i));
    unsafe { crate::a11y_menu::sync(); }
    unsafe { invalidate() };
}

pub(crate) fn focus_first() {
    if let Some(i) = selectable_indices().first().copied() {
        select(i);
    }
}

pub(crate) fn pick(i: usize) {
    if selectable(i) {
        super::pick_menu(i);
    }
}

pub(super) fn hover_item(i: usize) {
    if selectable(i) && SEL.get() != Some(i) {
        SEL.set(Some(i));
        unsafe { crate::a11y_menu::sync(); }
    }
}

pub(super) fn hot(a: Act) -> bool {
    matches!(a, Act::Menu(i) if SEL.get() == Some(i as usize))
}

pub(super) fn on_key(vk: u16) -> bool {
    let items = selectable_indices();
    if items.is_empty() {
        return false;
    }
    let cur = SEL.get().and_then(|c| items.iter().position(|&x| x == c));
    let move_to = |pos: usize| {
        let i = items[pos];
        SEL.set(Some(i));
        unsafe { crate::a11y_menu::sync(); }
        unsafe { invalidate() };
    };
    match vk {
        VK_DOWN | VK_RIGHT => {
            move_to(cur.map_or(0, |p| (p + 1) % items.len()));
            true
        }
        VK_UP | VK_LEFT => {
            move_to(cur.map_or(items.len() - 1, |p| (p + items.len() - 1) % items.len()));
            true
        }
        VK_HOME => {
            move_to(0);
            true
        }
        VK_END => {
            move_to(items.len() - 1);
            true
        }
        VK_RETURN | VK_SPACE => {
            let i = cur.map_or(items[0], |p| items[p]);
            super::pick_menu(i);
            true
        }
        VK_TAB => true,
        _ => false,
    }
}
pub(crate) struct MenuEntry {
    pub label: String,
    pub sub: String,
    pub hint: String,
    pub on: bool,
    pub head: bool,
    pub bounds: (i32, i32, i32, i32),
}

pub(crate) fn snapshot() -> (String, String, Vec<MenuEntry>) {
    let (title, sub) = MHEAD.with_borrow(|h| h.as_ref().map(|(_, _, t, s)| (t.clone(), s.clone())).unwrap_or_default());
    let w = mw();
    let rows = menu_rows().0;
    let entries = MITEMS.with_borrow(|m| {
        m.iter().enumerate().map(|(i, it)| {
            let (t, b) = rows.get(i).copied().unwrap_or((6, 6));
            let rc = super::menus::r(6, t, w - 6, b.max(t));
            MenuEntry {
                label: it.label.clone(),
                sub: it.sub.clone(),
                hint: it.hint.to_string(),
                on: it.on,
                head: it.head,
                bounds: (rc.left, rc.top, rc.right, rc.bottom),
            }
        }).collect()
    });
    (title, sub, entries)
}
