//! Installer accessibility: Step 0 diagnostics, keyboard focus ring, and the accessible item model.
use super::*;
use std::fs::OpenOptions;
use std::io::Write as _;

thread_local! {
    pub(crate) static FOCUS: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Append a line to %LOCALAPPDATA%\WinRust\a11y.log (falls back to the temp dir).
pub(crate) fn log(msg: &str) {
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(env::temp_dir).join("WinRust");
    let _ = fs::create_dir_all(&base);
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(base.join("a11y.log")) {
        let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let _ = writeln!(f, "{ms} pid={} {msg}", std::process::id());
    }
}


/// Title, main label and subtitle of the open settings panel.
pub(crate) fn settings_text(i: usize) -> (String, String, String) {
    let title = tf!("Настройки: {}", "{} settings", ja: "{} の設定", pt: "Configurações de {}", zh: "{} 设置", es: "Configuración de {}", de: "{}-Einstellungen", fr: "Paramètres de {}", tr: "{} ayarları", tw: "{} 設定", uk: "Налаштування: {}", PLUGINS[i].title.get());
    if PLUGINS[i].name == "rust-search" {
        let label = t!("Оставить поиск Windows включённым", "Keep Windows Search on", ja: "Windows 検索を有効のままにする", pt: "Manter a pesquisa do Windows ativa", zh: "保持 Windows 搜索启用", es: "Mantener activa la búsqueda de Windows", de: "Windows-Suche eingeschaltet lassen", fr: "Garder la recherche Windows active", tr: "Windows aramasını açık tut", tw: "保持 Windows 搜尋啟用", ko: "Windows 검색을 켜 둔 채로 사용", uk: "Залишити пошук Windows увімкненим").into();
        let sub = t!("Работает рядом с поиском WinRust, а не заменяется им", "It works next to WinRust's search instead of being replaced", ja: "置き換えずに、WinRust の検索と並べて使えます", pt: "Funciona ao lado da pesquisa da WinRust em vez de ser substituída", zh: "与 WinRust 搜索并存，而不是被取代", es: "Funciona junto a la búsqueda de WinRust en vez de ser reemplazada", de: "Sie läuft neben der WinRust-Suche, statt ersetzt zu werden", fr: "Elle fonctionne à côté de celle de WinRust au lieu d’être remplacée", tr: "WinRust aramasının yerine geçmesi yerine onunla birlikte çalışır", tw: "與 WinRust 搜尋並存，而不是被取代", ko: "WinRust 검색으로 바뀌지 않고 함께 작동합니다", uk: "Працює поруч із пошуком WinRust, а не замінюється ним").into();
        (title, label, sub)
    } else {
        let label = t!("Скрыть значок OneDrive", "Hide the OneDrive icon", ja: "OneDrive アイコンを隠す", pt: "Ocultar o ícone do OneDrive", zh: "隐藏 OneDrive 图标", es: "Ocultar el ícono de OneDrive", de: "OneDrive-Symbol ausblenden", fr: "Masquer l’icône OneDrive", tr: "OneDrive simgesini gizle", tw: "隱藏 OneDrive 圖示", uk: "Приховати значок OneDrive").into();
        let sub = t!("Синхронизация продолжает работать", "Sync keeps working", ja: "同期は引き続き動作します", pt: "A sincronização continua funcionando", zh: "同步功能仍可正常使用", es: "La sincronización sigue funcionando", de: "Die Synchronisierung läuft weiter", fr: "La synchronisation continue de fonctionner", tr: "Eşitleme çalışmaya devam eder", tw: "同步處理功能仍可正常運作", uk: "Синхронізація продовжує працювати").into();
        (title, label, sub)
    }
}

pub(crate) fn focusables() -> Vec<usize> {
    let mut v = Vec::new();
    if SETTINGS.get().is_some() {
        v.extend([ID_SWITCH, ID_CANCEL]);
        return v;
    }
    if DIALOG.with_borrow(|d| d.is_some()) {
        v.extend([ID_CANCEL, ID_OK]);
        return v;
    }
    if BUSY.load(Relaxed) {
        return v;
    }
    match PAGE.get() {
        0 => {
            for i in rows() {
                if !UPD_ONLY.get() || STALE[i].load(Relaxed) {
                    v.push(ID_CHECK + i);
                }
                if PLUGINS[i].settings && !UPD_ONLY.get() {
                    v.push(ID_GEAR + i);
                }
            }
            if !UPD_ONLY.get() {
                if rows().any(|i| INSTALLED[i].load(Relaxed)) {
                    v.push(ID_ROLLBACK);
                    if winrust_common::shortcuts::tool_exe().is_some() {
                        v.push(ID_SHORTCUTS);
                    }
                } else {
                    v.push(ID_TRY);
                }
            }
            if let Some((id, _)) = desk::secondary() {
                v.push(id);
            }
        }
        3 => {
            if show_default_link() {
                v.push(ID_DEFAULT_APPS);
            }
            v.push(ID_BACK);
        }
        _ => {}
    }
    if update::NEWER.lock().unwrap().is_some() {
        v.push(ID_UPDATE);
    }
    v.push(ID_LANG);
    if desk::primary().1 != 3 {
        v.push(ID_MAIN);
    }
    v
}

pub(crate) fn box_for(id: usize, w: f32) -> Option<Box4> {
    if SETTINGS.get().is_some() {
        return match id {
            ID_SWITCH => Some(switch_box(w)),
            ID_CANCEL => Some(settings_boxes(w).2),
            _ => None,
        };
    }
    if DIALOG.with_borrow(|d| d.is_some()) {
        let (_, cancel, ok) = dialog_boxes(w);
        return match id {
            ID_CANCEL => Some(cancel),
            ID_OK => Some(ok),
            _ => None,
        };
    }
    match id {
        ID_LANG => Some(lang_box()),
        ID_MAIN => Some(primary_box()),
        ID_BACK | ID_UPD_PAGE => Some(back_box()),
        ID_ROLLBACK => Some(rollback_box()),
        ID_SHORTCUTS => Some(shortcuts_box()),
        ID_TRY | ID_DEFAULT_APPS => Some(wide_link_box()),
        ID_UPDATE => Some(update_box()),
        i if i >= ID_GEAR && i < ID_GEAR + PLUGINS.len() => {
            let p = &PLUGINS[i - ID_GEAR];
            p.settings.then(|| desk::gear_box(p.name))
        }
        i if i >= ID_CHECK => rows().find(|&j| ID_CHECK + j == i).map(|j| desk::part_box(PLUGINS[j].name)),
        _ => None,
    }
}

/// Drop a focus that no longer exists; returns the current focus.
pub(crate) fn valid_focus() -> Option<usize> {
    let f = FOCUS.get();
    if let Some(id) = f {
        if !focusables().contains(&id) {
            FOCUS.set(None);
            return None;
        }
    }
    f
}

pub(crate) unsafe fn move_focus(back: bool) -> bool {
    let list = focusables();
    if list.is_empty() {
        FOCUS.set(None);
        return false;
    }
    let at = valid_focus().and_then(|id| list.iter().position(|&x| x == id));
    let next = match (at, back) {
        (None, false) => 0,
        (None, true) => list.len() - 1,
        (Some(0), true) => list.len() - 1,
        (Some(i), true) => i - 1,
        (Some(i), false) => (i + 1) % list.len(),
    };
    let id = list[next];
    FOCUS.set(Some(id));
    log(&format!("FOCUS id={id} name={:?}", super::a11y::name(id)));
    true
}

/// Name of an item for logs and screen readers.
pub(crate) fn name(id: usize) -> String {
    match id {
        ID_MAIN => desk::primary().0,
        ID_BACK | ID_UPD_PAGE => desk::secondary().map(|(_, s)| s.to_string()).unwrap_or_default(),
        ID_CANCEL if SETTINGS.get().is_some() => t!("Готово", "Done", ja: "完了", pt: "Concluído", zh: "完成", es: "Listo", de: "Fertig", fr: "Terminé", tr: "Tamamlandı", tw: "完成", uk: "Готово").into(),
        ID_CANCEL => t!("Отмена", "Cancel", ja: "キャンセル", pt: "Cancelar", zh: "取消", es: "Cancelar", de: "Abbrechen", fr: "Annuler", tr: "İptal", tw: "取消", uk: "Скасувати").into(),
        ID_OK => DIALOG.with_borrow(|d| d.as_ref().map(|d| d.ok.clone())).unwrap_or_default(),
        ID_LANG => format!("{} {}", t!("Язык", "Language", ja: "言語", pt: "Idioma", zh: "语言", es: "Idioma", de: "Sprache", fr: "Langue", tr: "Dil", tw: "語言", uk: "Мова"), i18n::lang().name()),
        ID_ROLLBACK => t!("Удалить WinRust", "Remove WinRust", ja: "WinRust を削除", pt: "Remover a WinRust", zh: "移除 WinRust", es: "Quitar WinRust", de: "WinRust entfernen", fr: "Désinstaller WinRust", tr: "WinRust'u kaldır", tw: "移除 WinRust", uk: "Видалити WinRust").into(),
        ID_SHORTCUTS => t!("Горячие клавиши…", "Shortcuts…", ja: "ショートカット…", pt: "Atalhos…", zh: "快捷键设置…", es: "Accesos directos.", tw: "快速鍵…", uk: "Гарячі клавіші…").into(),
        ID_TRY => t!("Попробовать 15 минут без установки", "Try for 15 minutes without installing", ja: "インストールせずに 15 分間試す", pt: "Testar por 15 minutos sem instalar", zh: "免安装试用 15 分钟", es: "Probar 15 minutos sin instalar", de: "15 Minuten ohne Installation testen", fr: "Essayer pendant 15 minutes sans installer", tr: "Yüklemeden 15 dakika dene", tw: "免安裝試用 15 分鐘", uk: "Спробувати 15 хвилин без встановлення").into(),
        ID_DEFAULT_APPS => t!("Сделать Блокнот WinRust программой по умолчанию…", "Make WinRust Notepad the default app…", ja: "WinRust メモ帳を既定のアプリにする…", pt: "Definir o Bloco de Notas WinRust como padrão…", zh: "将 WinRust 记事本设为默认应用…", es: "Hacer de WinRust Bloc de notas la app predeterminada…", de: "WinRust Editor als Standard-App festlegen…", fr: "Faire de WinRust Bloc-notes l’app par défaut…", tr: "WinRust Not Defteri'ni varsayılan uygulama yap…", tw: "將 WinRust 記事本設為預設應用程式…", uk: "Зробити Блокнот WinRust програмою за замовчуванням…").into(),
        ID_SWITCH => {
            let search = SETTINGS.get().is_some_and(|i| PLUGINS[i].name == "rust-search");
            if search {
                t!("Оставить поиск Windows включённым", "Keep Windows Search on", ja: "Windows 検索を有効のままにする", pt: "Manter a pesquisa do Windows ativa", zh: "保持 Windows 搜索启用", es: "Mantener activa la búsqueda de Windows", de: "Windows-Suche eingeschaltet lassen", fr: "Garder la recherche Windows active", tr: "Windows aramasını açık tut", tw: "保持 Windows 搜尋啟用", ko: "Windows 검색을 켜 둔 채로 사용", uk: "Залишити пошук Windows увімкненим").into()
            } else {
                t!("Скрыть значок OneDrive", "Hide the OneDrive icon", ja: "OneDrive アイコンを隠す", pt: "Ocultar o ícone do OneDrive", zh: "隐藏 OneDrive 图标", es: "Ocultar el ícono de OneDrive", de: "OneDrive-Symbol ausblenden", fr: "Masquer l’icône OneDrive", tr: "OneDrive simgesini gizle", tw: "隱藏 OneDrive 圖示", uk: "Приховати значок OneDrive").into()
            }
        }
        ID_UPDATE => t!("Новая версия", "New version", ja: "新しいバージョン", pt: "Nova versão", zh: "新版本", es: "Nueva versión", de: "Neue Version", fr: "Nouvelle version", tr: "Yeni sürüm", tw: "新版本", uk: "Нова версія").into(),
        i if i >= ID_GEAR && i < ID_GEAR + PLUGINS.len() => tf!("Настройки: {}", "{} settings", ja: "{} の設定", pt: "Configurações de {}", zh: "{} 设置", es: "Configuración de {}", de: "{}-Einstellungen", fr: "Paramètres de {}", tr: "{} ayarları", tw: "{} 設定", uk: "Налаштування: {}", PLUGINS[i - ID_GEAR].title.get()),
        i if i >= ID_CHECK => {
            let p = PLUGINS.get(i - ID_CHECK);
            p.map(|p| p.title.get().to_string()).unwrap_or_default()
        }
        _ => String::new(),
    }
}

pub(crate) unsafe fn get_object(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    log(&format!("WM_GETOBJECT wParam={wp:#x} lParam={lp:#x} hwnd={:#x} thread={}", hwnd as usize, windows_sys::Win32::System::Threading::GetCurrentThreadId()));
    let r = super::uia::handle_get_object(wp, lp);
    log(&format!("  UIA handled={}", r.is_some()));
    match r {
        Some(r) => r,
        None => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

pub(crate) unsafe fn on_keydown(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> bool {
    let vk = wp as u16;
    log(&format!("WM_KEYDOWN vk={vk:#x} wParam={wp:#x} lParam={lp:#x} thread={}", windows_sys::Win32::System::Threading::GetCurrentThreadId()));
    if key(hwnd, vk) {
        super::uia::sync();
        true
    } else {
        false
    }
}

pub(crate) unsafe fn on_focus(msg: u32) {
    log(&format!("WM_FOCUS msg={msg:#x} thread={}", windows_sys::Win32::System::Threading::GetCurrentThreadId()));
    super::uia::focus_changed(msg == WM_SETFOCUS);
}

pub(crate) unsafe fn key(hwnd: HWND, vk: u16) -> bool {
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    if SETTINGS.get().is_some() && vk == VK_ESCAPE {
        SETTINGS.set(None);
        FOCUS.set(None);
        return true;
    }
    if DIALOG.with_borrow(|d| d.is_some()) {
        match vk {
            VK_ESCAPE => {
                close_dialog(hwnd, false);
                FOCUS.set(None);
                return true;
            }
            VK_RETURN if FOCUS.get().is_none() && DIALOG.with_borrow(|d| d.as_ref().is_some_and(|d| !d.danger)) => {
                close_dialog(hwnd, true);
                return true;
            }
            _ => {}
        }
    }
    match vk {
        VK_TAB => {
            move_focus(shift);
            true
        }
        VK_LEFT | VK_UP => {
            move_focus(true);
            true
        }
        VK_RIGHT | VK_DOWN => {
            move_focus(false);
            true
        }
        VK_RETURN | VK_SPACE => {
            if let Some(id) = valid_focus() {
                if vk == VK_RETURN && DIALOG.with_borrow(|d| d.as_ref().is_some_and(|d| d.danger)) && id == ID_OK {
                    return true; // a dangerous action needs a click
                }
                click(hwnd, id);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

pub(crate) unsafe fn draw_ring(ui: &Ui, w: f32) {
    let Some(id) = valid_focus() else { return };
    let Some(b) = box_for(id, w) else { return };
    let c = argb(rgb(255, 214, 64), 255);
    let (p, t) = (4.0, 2.5);
    ui.shape([b[0] - p, b[1] - p, b[2] + p, b[1] - p + t], 0.0, c);
    ui.shape([b[0] - p, b[3] + p - t, b[2] + p, b[3] + p], 0.0, c);
    ui.shape([b[0] - p, b[1] - p, b[0] - p + t, b[3] + p], 0.0, c);
    ui.shape([b[2] + p - t, b[1] - p, b[2] + p, b[3] + p], 0.0, c);
}
