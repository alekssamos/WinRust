//! Pure shortcut-table matchers for the low-level keyboard hook.

use super::*;

/// The modifiers Windows holds around the F22 it injects for a three-finger tap set to "Search": exactly Win+Ctrl+Shift.
pub(super) fn touchpad_search_tap(mods: u32) -> bool {
    mods == sc::MOD_WIN | sc::MOD_CONTROL | sc::MOD_SHIFT
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ShellHook { Files, Desktop, Settings, Terminal }

pub(super) fn match_shell_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> Option<ShellHook> {
    [
        (Action::ShellOpenFiles, ShellHook::Files),
        (Action::ShellShowDesktop, ShellHook::Desktop),
        (Action::ShellOpenSettings, ShellHook::Settings),
        (Action::ShellOpenTerminal, ShellHook::Terminal),
    ]
    .into_iter()
    .find_map(|(act, hook)| table[act as usize].matches(cur, vk).then_some(hook))
}

/// Default Win+E belongs to WinRust only while its file manager replaces Explorer. Otherwise leave the key
/// to Windows or to another file manager's integration (e.g. Arke, #1070); a user's own remap is still ours.
pub(super) fn owns_shell_hook(act: ShellHook, files_default: bool, has_file_manager: bool) -> bool {
    act != ShellHook::Files || !files_default || has_file_manager
}

pub(super) fn match_window_mgmt_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool) -> Option<(u32, usize, isize)> {
    use i18n::shortcuts::Action;
    for (act, msg, wp, lp) in [
        (Action::BarSnapLeft, WIN_ARROW, 0, 0),
        (Action::BarSnapRight, WIN_ARROW, 1, 0),
        (Action::BarSnapUp, WIN_ARROW, 2, 0),
        (Action::BarSnapDown, WIN_ARROW, 3, 0),
        (Action::BarMoveLeftMonitor, WIN_ARROW, 0, 1),
        (Action::BarMoveRightMonitor, WIN_ARROW, 1, 1),
        (Action::BarMinimizeAll, WIN_MIN, 0, 0),
        (Action::BarRestoreAll, WIN_MIN, 1, 0),
        (Action::BarMinimizeOthers, WIN_MIN, 2, 0),
    ] {
        let configured = table[act as usize];
        // The bar replaces the taskbar, so Win+M and friends belong to it even while Explorer runs: Explorer's own
        // hidden taskbar no longer keeps a reliable restore list for Win+Shift+M.
        let own = matches!(act, Action::BarMinimizeAll | Action::BarRestoreAll | Action::BarMinimizeOthers);
        if (own || !explorer_up || configured != act.default()) && configured.matches(cur, vk) {
            return Some((msg, wp, lp));
        }
    }
    None
}

/// Win+B / Win+Shift+B: 0 = tray navigation, 1 = taskbar buttons. Explorer keeps its defaults while it runs.
pub(super) fn match_a11y_nav_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool) -> Option<usize> {
    use i18n::shortcuts::Action;
    for (act, mode) in [(Action::BarButtons, 1usize), (Action::BarTray, 0usize)] {
        let configured = table[act as usize];
        if (!explorer_up || configured != act.default()) && configured.matches(cur, vk) {
            return Some(mode);
        }
    }
    None
}

pub(super) fn matches_win_q_fallback(table: &i18n::shortcuts::Table, cur: u32, vk: u32) -> bool {
    use i18n::shortcuts::{self as sc, Action};
    vk == 0x51
        && cur == sc::MOD_WIN
        && table[Action::SearchWinS as usize] == Action::SearchWinS.default()
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, 0x51))
}

pub(super) fn matches_emoji_hook(table: &i18n::shortcuts::Table, cur: u32, vk: u32, explorer_up: bool, disabled: bool) -> bool {
    if disabled {
        return false;
    }
    use i18n::shortcuts::{self as sc, Action};
    let configured = table[Action::BarEmoji as usize];
    let is_default = configured == Action::BarEmoji.default();
    if (!explorer_up || !is_default) && configured.matches(cur, vk) {
        return true;
    }
    !explorer_up
        && is_default
        && cur == sc::MOD_WIN
        && vk == VK_OEM_1 as u32
        && !sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(sc::MOD_WIN, VK_OEM_1 as u32))
}

/// Desktop classes that hold the focus when only the desktop itself is active.
pub(super) fn desktop_class(class: &str) -> bool {
    matches!(class, "Progman" | "WorkerW" | "SHELLDLL_DefView")
}

/// Plain Tab / Shift+Tab on the desktop start the shell Tab ring (Start, taskbar, tray, Show desktop, desktop).
pub(super) fn desktop_tab_mode(mods: u32, vk: u32, desktop: bool) -> Option<usize> {
    (desktop && vk == VK_TAB as u32 && (mods == 0 || mods == sc::MOD_SHIFT)).then_some(if mods & sc::MOD_SHIFT != 0 { 3 } else { 2 })
}

pub(super) unsafe fn desktop_foreground() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() {
        return false;
    }
    let mut buf = [0u16; 64];
    let n = GetClassNameW(fg, buf.as_mut_ptr(), 64).max(0) as usize;
    if !desktop_class(&String::from_utf16_lossy(&buf[..n])) {
        return false;
    }
    let mut pid = 0u32;
    let tid = GetWindowThreadProcessId(fg, &mut pid);
    let mut gti: GUITHREADINFO = core::mem::zeroed();
    gti.cbSize = core::mem::size_of::<GUITHREADINFO>() as u32;
    !(tid != 0 && GetGUIThreadInfo(tid, &mut gti) != 0 && gti.flags & GUI_POPUPMENUMODE != 0)
}

/// Tab on the desktop when Explorer's own taskbar is hidden: let the bar's ring take the key, also for injected events.
pub(super) unsafe fn desktop_tab_hook(k: &KBDLLHOOKSTRUCT, down0: bool) -> bool {
    if !down0 || k.vkCode != VK_TAB as u32 {
        return false;
    }
    let cur = super::hook::held_mods(k);
    let Some(mode) = desktop_tab_mode(cur, k.vkCode, desktop_foreground()) else { return false; };
    PostMessageW(BAR.load(Relaxed) as HWND, crate::a11y::WM_NAV, mode, 0);
    true
}

/// Whether this event is a new press of a Win+key shortcut, not the auto-repeat of the key in `held`.
pub(super) fn first_press(held: &AtomicU32, vk: u32, down: bool) -> bool {
    down && held.swap(vk, Relaxed) != vk
}

/// The key in `WIN_HELD` after this event. Pressing Win clears it too: a release on the UAC or lock screen never gets here.
pub(super) fn held_after(held: u32, vk: u32, down: bool) -> u32 {
    let win = matches!(vk as u16, VK_LWIN | VK_RWIN);
    let over = if down { win } else { held == vk };
    if over { 0 } else { held }
}

#[test]
fn desktop_tab_ring_only_starts_on_the_desktop_without_other_modifiers() {
    assert_eq!(desktop_tab_mode(0, VK_TAB as u32, true), Some(2));
    assert_eq!(desktop_tab_mode(sc::MOD_SHIFT, VK_TAB as u32, true), Some(3));
    assert_eq!(desktop_tab_mode(0, VK_TAB as u32, false), None);
    assert_eq!(desktop_tab_mode(sc::MOD_WIN, VK_TAB as u32, true), None);
    assert_eq!(desktop_tab_mode(sc::MOD_CONTROL, VK_TAB as u32, true), None);
    assert_eq!(desktop_tab_mode(sc::MOD_ALT, VK_TAB as u32, true), None);
    assert!(desktop_class("Progman") && desktop_class("WorkerW") && desktop_class("SHELLDLL_DefView"));
    assert!(!desktop_class("Chrome_WidgetWin_1"));
}

#[test]
fn a_held_win_shortcut_acts_once_per_press() {
    const WIN: u32 = VK_LWIN as u32;
    let presses = |keys: &[(u32, bool)]| {
        let held = AtomicU32::new(0);
        keys.iter().filter(|&&(vk, down)| {
            held.store(held_after(held.load(Relaxed), vk, down), Relaxed);
            vk != WIN && first_press(&held, vk, down)
        }).count()
    };
    let (win, one, one_up, two) = ((WIN, true), (0x31, true), (0x31, false), (0x32, true));
    assert_eq!(presses(&[win, one, one, one, one_up]), 1, "auto-repeat");
    assert_eq!(presses(&[win, one, one_up, one, one_up]), 2, "pressed twice while Win stays down");
    assert_eq!(presses(&[win, one, two, two]), 2, "another key");
    // UAC or the lock screen took the releases: the next Win press starts over
    assert_eq!(presses(&[win, one, win, one]), 2, "a lost release");
}
