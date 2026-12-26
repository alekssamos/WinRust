//! UIA action dispatch for rtaskmgr-win32.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::*;
use accesskit::NodeId;
use crate::draw::{PerfKind, SettingId, perf_kinds};
use winapi::shared::windef::HWND;
use winapi::um::winuser::*;

#[derive(Clone, Copy)]
enum Kind { Click, Focus, Expand(bool) }

fn focus_main(hwnd: HWND) {
    unsafe { SetFocus(hwnd) };
}

fn node(app: &App, hwnd: HWND, id: NodeId, kind: Kind) {
    use crate::a11y::*;
    if id == SEARCH {
        if let Some(h) = app.search.handle.hwnd() {
            unsafe { SetFocus(h) };
        }
        return;
    }
    if id == RUN_INPUT {
        if let Some(h) = app.run_input.handle.hwnd() {
            unsafe { SetFocus(h) };
        }
        return;
    }
    if id == RUN_OK {
        app.run_command();
        focus_main(hwnd);
        return;
    }
    if id == RUN_CANCEL {
        app.close_run_dialog();
        focus_main(hwnd);
        return;
    }
    if id == RUN_BROWSE {
        app.browse_file();
        if let Some(h) = app.run_input.handle.hwnd() {
            unsafe { SetFocus(h) };
        }
        return;
    }
    if let Some(i) = nav_index(id) {
        if let Some(&(page, _, _)) = NAV.get(i) {
            app.go_page(page);
            focus_main(hwnd);
        }
        return;
    }
    if id == NAV_TOGGLE {
        let mut ui = app.ui.borrow_mut();
        ui.nav_open = !ui.nav_open;
        drop(ui);
        focus_main(hwnd);
        return;
    }
    if let Some(i) = button_index(id) {
        let btn = app.ui.borrow().lay.as_ref().and_then(|l| l.buttons.get(i).map(|b| b.1));
        if let Some(b) = btn {
            app.on_button(hwnd, b);
            focus_main(hwnd);
        }
        return;
    }
    if let Some(i) = header_index(id) {
        app.sort_header(i);
        focus_main(hwnd);
        return;
    }
    if let Some(i) = perf_index(id) {
        let kind = perf_kinds(&app.data.borrow()).get(i).copied();
        if let Some(k) = kind {
            {
                let mut ui = app.ui.borrow_mut();
                ui.perf_sel = k;
                ui.scroll = 0.0;
                ui.drag = None;
            }
            app.data.borrow_mut().want_gpu_temp = matches!(k, PerfKind::Gpu(_));
            focus_main(hwnd);
        }
        return;
    }
    if (500..600).contains(&id.0) {
        let off = (id.0 - 500) as usize;
        let (card, rem) = (off / 10, off % 10);
        let setting = app.ui.borrow().lay.as_ref().and_then(|l| l.setting_cards.get(card).map(|c| c.1));
        let Some(setting) = setting else { return };
        if matches!(kind, Kind::Click) {
            if setting == SettingId::Theme && rem >= 1 {
                app.do_act(Act::SetTheme((rem - 1) as u8));
            } else if rem == 0 {
                let act = match setting {
                    SettingId::Tray => Act::ToggleTray,
                    SettingId::Autostart => Act::ToggleAutostart,
                    SettingId::Etw => Act::ToggleEtw,
                    SettingId::GpuTemp => Act::ToggleGpuTemp,
                    SettingId::AskEnd => Act::ToggleAskEnd,
                    SettingId::Theme => return,
                };
                app.do_act(act);
            }
        }
        focus_main(hwnd);
        return;
    }
    if id.0 >= 1_000_000 {
        let hit = {
            let ui = app.ui.borrow();
            ui.rows.iter().enumerate()
                .find(|(_, r)| !r.header && row_id(&r.key) == id)
                .map(|(i, r)| (i, r.key.clone(), r.expandable, r.expanded))
        };
        let Some((i, key, expandable, expanded)) = hit else { return };
        match kind {
            Kind::Click | Kind::Focus => {
                app.select_row(i);
                focus_main(hwnd);
            }
            Kind::Expand(want) => {
                if expandable && expanded != want {
                    app.toggle_expand(&key);
                }
            }
        }
        return;
    }
    focus_main(hwnd);
}

pub(crate) unsafe fn message(app: &App, hwnd: HWND, msg: u32, wp: usize, lp: isize) -> isize {
    use crate::a11y::*;
    if msg == WM_A11Y_SET_SEARCH || msg == WM_A11Y_SET_RUN {
        let text = *Box::from_raw(lp as *mut String);
        if msg == WM_A11Y_SET_SEARCH {
            if let Some(h) = app.search.handle.hwnd() {
                app.search.set_text(&text);
                app.on_search_changed();
                SetFocus(h);
                crate::a11y_edit::sync(crate::a11y_edit::EditKind::Search);
            }
        } else {
            app.run_input.set_text(&text);
            if let Some(h) = app.run_input.handle.hwnd() {
                SetFocus(h);
                crate::a11y_edit::sync(crate::a11y_edit::EditKind::Run);
            }
        }
        crate::a11y::sync();
        app.invalidate();
        return 0;
    }
    let id = NodeId(wp as u64);
    let kind = match msg {
        WM_A11Y_ACT => Kind::Click,
        WM_A11Y_FOCUS => Kind::Focus,
        _ => Kind::Expand(lp != 0),
    };
    log(&format!("action msg={msg:#x} id={} kind={}", id.0, match kind { Kind::Click => "click", Kind::Focus => "focus", Kind::Expand(v) => if v { "expand" } else { "collapse" } }));
    node(app, hwnd, id, kind);
    crate::a11y::sync();
    app.invalidate();
    0
}
