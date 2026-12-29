//! Kalıcı kullanıcı ayarları (`%LOCALAPPDATA%\AnvilWrite\settings.json`), özel kısayollar, hızlı parçalar ve Windows varsayılan program kaydı.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use anvilwrite_core::PageSize;
use serde::{Deserialize, Serialize};

use crate::theme::ThemeMode;

/// Hızlı Parçalar / Metin Parçacığı (`Ekle → Hızlı Parçalar` ve otomatik tetikleyici genişletme).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSnippet {
    pub trigger: String,
    pub title: String,
    pub content: String,
}

pub fn default_snippets() -> Vec<TextSnippet> {
    vec![
        TextSnippet {
            trigger: "/imza".to_string(),
            title: "İmza Bloğu".to_string(),
            content: "Saygılarımla,\nAd Soyad\nUnvan | Kurum".to_string(),
        },
        TextSnippet {
            trigger: "/adres".to_string(),
            title: "Kurumsal Adres".to_string(),
            content: "Merkez Ofis: Teknoloji Bulvarı No: 12, İstanbul".to_string(),
        },
        TextSnippet {
            trigger: "/gizli".to_string(),
            title: "Gizlilik Notu".to_string(),
            content: "GİZLİ — Bu belge yalnızca yetkili alıcıların kullanımı içindir.".to_string(),
        },
        TextSnippet {
            trigger: "/tarih".to_string(),
            title: "Güncel Tarih".to_string(),
            content: "{TARIH}".to_string(),
        },
    ]
}

/// Özelleştirilebilir klavye kısayol eylemleri: `(eylem_id, görünen_ad, varsayılan_kısayol)`.
pub const CUSTOMIZABLE_SHORTCUTS: &[(&str, &str, &str)] = &[
    ("save", "Belgeyi Kaydet", "Ctrl+S"),
    ("print", "Yazdır", "Ctrl+P"),
    ("find", "Bul ve Değiştir", "Ctrl+F"),
    ("focus_mode", "Odak Modu", "F11"),
    ("bold", "Kalın", "Ctrl+B"),
    ("italic", "İtalik", "Ctrl+I"),
    ("underline", "Altı Çizili", "Ctrl+U"),
    ("word_count", "Belge İstatistikleri", "Ctrl+Shift+G"),
];

/// Desteklenen belge uzantıları (Varsayılan Program kaydı).
pub const DEFAULT_APP_EXTENSIONS: &[&str] = &[
    ".docx", ".docm", ".dotx", ".dotm", ".doc", ".odt", ".rtf", ".udf", ".md", ".txt",
];

/// Belge ilişkilendirmesi için tek bir HKCU kayıt defteri girdisi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RegistryEntry {
    pub key: String,
    pub value_name: String,
    pub value_data: String,
}

/// Kullanıcı bazlı (UAC gerektirmeyen) belgeli Windows HKCU varsayılan uygulama kayıt girdilerini üretir.
pub fn default_app_registry_entries(exe_path: &Path) -> Vec<RegistryEntry> {
    let raw_exe = exe_path.display().to_string();
    let exe_str = raw_exe
        .strip_prefix(r"\\?\UNC\")
        .map(|u| format!(r"\\{}", u))
        .unwrap_or_else(|| raw_exe.strip_prefix(r"\\?\").unwrap_or(&raw_exe).to_string());
    let command = format!("\"{}\" \"%1\"", exe_str);
    let icon = format!("\"{}\",0", exe_str);

    let mut entries = vec![
        RegistryEntry {
            key: r"HKCU\Software\Classes\AnvilWrite.Document".to_string(),
            value_name: String::new(),
            value_data: "AnvilWrite Belgesi".to_string(),
        },
        RegistryEntry {
            key: r"HKCU\Software\Classes\AnvilWrite.Document\DefaultIcon".to_string(),
            value_name: String::new(),
            value_data: icon,
        },
        RegistryEntry {
            key: r"HKCU\Software\Classes\AnvilWrite.Document\shell\open\command".to_string(),
            value_name: String::new(),
            value_data: command,
        },
        RegistryEntry {
            key: r"HKCU\Software\AnvilWrite\Capabilities".to_string(),
            value_name: "ApplicationName".to_string(),
            value_data: "AnvilWrite".to_string(),
        },
        RegistryEntry {
            key: r"HKCU\Software\AnvilWrite\Capabilities".to_string(),
            value_name: "ApplicationDescription".to_string(),
            value_data: "AnvilWrite — Yüksek Performanslı Yerel Kelime İşlemci".to_string(),
        },
    ];

    for &ext in DEFAULT_APP_EXTENSIONS {
        entries.push(RegistryEntry {
            key: format!(r"HKCU\Software\Classes\{}\OpenWithProgids", ext),
            value_name: "AnvilWrite.Document".to_string(),
            value_data: String::new(),
        });
        entries.push(RegistryEntry {
            key: r"HKCU\Software\AnvilWrite\Capabilities\FileAssociations".to_string(),
            value_name: ext.to_string(),
            value_data: "AnvilWrite.Document".to_string(),
        });
    }

    // RegisteredApplications en son yazılır ki kısmi hata halinde yarım uygulama kaydı oluşmasın!
    entries.push(RegistryEntry {
        key: r"HKCU\Software\RegisteredApplications".to_string(),
        value_name: "AnvilWrite".to_string(),
        value_data: r"Software\AnvilWrite\Capabilities".to_string(),
    });

    entries
}

/// AnvilWrite'ı kullanıcı bazlı (HKCU) kayıtlı uygulama olarak ekler ve Windows Varsayılan Uygulamalar ayarını açar.
pub fn register_as_default_app() -> Result<String, String> {
    #[cfg(windows)]
    {
        use std::ffi::{c_void, OsStr};
        use std::os::windows::ffi::OsStrExt;

        const HKEY_CURRENT_USER: isize = -2147483647; // 0x80000001
        const KEY_WRITE: u32 = 0x0002_0006;
        const REG_SZ: u32 = 1;
        const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
        const SHCNF_IDLIST: u32 = 0x0000;

        #[link(name = "advapi32")]
        extern "system" {
            fn RegCreateKeyExW(
                hkey: isize,
                lp_sub_key: *const u16,
                reserved: u32,
                lp_class: *const u16,
                dw_options: u32,
                sam_desired: u32,
                lp_security_attributes: *const c_void,
                phk_result: *mut isize,
                lpdw_disposition: *mut u32,
            ) -> i32;
            fn RegSetValueExW(
                hkey: isize,
                lp_value_name: *const u16,
                reserved: u32,
                dw_type: u32,
                lp_data: *const u8,
                cb_data: u32,
            ) -> i32;
            fn RegCloseKey(hkey: isize) -> i32;
        }

        #[link(name = "shell32")]
        extern "system" {
            fn SHChangeNotify(
                w_event_id: i32,
                u_flags: u32,
                dw_item1: *const c_void,
                dw_item2: *const c_void,
            );
        }

        let to_wide = |s: &str| -> Vec<u16> {
            OsStr::new(s)
                .encode_wide()
                .chain(std::iter::once(0))
                .collect()
        };

        let exe = std::env::current_exe()
            .map_err(|e| format!("Uygulama yolu alınamadı: {}", e))?;
        let entries = default_app_registry_entries(&exe);
        for entry in &entries {
            let subkey = entry.key.strip_prefix(r"HKCU\").unwrap_or(&entry.key);
            let subkey_w = to_wide(subkey);
            let mut hkey: isize = 0;
            let mut disp: u32 = 0;
            let rc = unsafe {
                RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    subkey_w.as_ptr(),
                    0,
                    std::ptr::null(),
                    0,
                    KEY_WRITE,
                    std::ptr::null(),
                    &mut hkey,
                    &mut disp,
                )
            };
            if rc != 0 {
                return Err(format!("Kayıt anahtarı açılamadı ({}, hata: {})", entry.key, rc));
            }
            let val_name_w = to_wide(&entry.value_name);
            let val_data_w = to_wide(&entry.value_data);
            let val_name_ptr = if entry.value_name.is_empty() {
                std::ptr::null()
            } else {
                val_name_w.as_ptr()
            };
            let byte_len = (val_data_w.len() * std::mem::size_of::<u16>()) as u32;
            let set_rc = unsafe {
                RegSetValueExW(
                    hkey,
                    val_name_ptr,
                    0,
                    REG_SZ,
                    val_data_w.as_ptr() as *const u8,
                    byte_len,
                )
            };
            unsafe {
                RegCloseKey(hkey);
            }
            if set_rc != 0 {
                return Err(format!(
                    "Kayıt değeri yazılamadı ({}, hata: {})",
                    entry.key, set_rc
                ));
            }
        }
        unsafe {
            SHChangeNotify(
                SHCNE_ASSOCCHANGED,
                SHCNF_IDLIST,
                std::ptr::null(),
                std::ptr::null(),
            );
        }
        crate::app::open_path_or_uri_win32(OsStr::new("ms-settings:defaultapps"));
        Ok("AnvilWrite HKCU kaydı tamamlandı; Windows Varsayılan Uygulamalar penceresi açıldı.".to_string())
    }
    #[cfg(not(windows))]
    {
        Err("Varsayılan program kaydı yalnızca Windows üzerinde desteklenir.".to_string())
    }
}

/// `"Ctrl+Shift+S"` veya `"F11"` biçimindeki kısayol dizesini `(ctrl, shift, alt, Key)` olarak ayrıştırır.
pub fn parse_shortcut_binding(spec: &str) -> Option<(bool, bool, bool, egui::Key)> {
    let trimmed = spec.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut shift = false;
    let mut alt = false;
    let mut key_opt: Option<egui::Key> = None;

    for raw in trimmed.split('+') {
        let tok = raw.trim().to_ascii_uppercase();
        if tok.is_empty() {
            continue;
        }
        match tok.as_str() {
            "CTRL" | "CONTROL" | "CMD" => ctrl = true,
            "SHIFT" => shift = true,
            "ALT" => alt = true,
            other => {
                let k = match other {
                    "A" => Some(egui::Key::A),
                    "B" => Some(egui::Key::B),
                    "C" => Some(egui::Key::C),
                    "D" => Some(egui::Key::D),
                    "E" => Some(egui::Key::E),
                    "F" => Some(egui::Key::F),
                    "G" => Some(egui::Key::G),
                    "H" => Some(egui::Key::H),
                    "I" => Some(egui::Key::I),
                    "J" => Some(egui::Key::J),
                    "K" => Some(egui::Key::K),
                    "L" => Some(egui::Key::L),
                    "M" => Some(egui::Key::M),
                    "N" => Some(egui::Key::N),
                    "O" => Some(egui::Key::O),
                    "P" => Some(egui::Key::P),
                    "Q" => Some(egui::Key::Q),
                    "R" => Some(egui::Key::R),
                    "S" => Some(egui::Key::S),
                    "T" => Some(egui::Key::T),
                    "U" => Some(egui::Key::U),
                    "V" => Some(egui::Key::V),
                    "W" => Some(egui::Key::W),
                    "X" => Some(egui::Key::X),
                    "Y" => Some(egui::Key::Y),
                    "Z" => Some(egui::Key::Z),
                    "0" => Some(egui::Key::Num0),
                    "1" => Some(egui::Key::Num1),
                    "2" => Some(egui::Key::Num2),
                    "3" => Some(egui::Key::Num3),
                    "4" => Some(egui::Key::Num4),
                    "5" => Some(egui::Key::Num5),
                    "6" => Some(egui::Key::Num6),
                    "7" => Some(egui::Key::Num7),
                    "8" => Some(egui::Key::Num8),
                    "9" => Some(egui::Key::Num9),
                    "F1" => Some(egui::Key::F1),
                    "F2" => Some(egui::Key::F2),
                    "F3" => Some(egui::Key::F3),
                    "F4" => Some(egui::Key::F4),
                    "F5" => Some(egui::Key::F5),
                    "F6" => Some(egui::Key::F6),
                    "F7" => Some(egui::Key::F7),
                    "F8" => Some(egui::Key::F8),
                    "F9" => Some(egui::Key::F9),
                    "F10" => Some(egui::Key::F10),
                    "F11" => Some(egui::Key::F11),
                    "F12" => Some(egui::Key::F12),
                    "SPACE" => Some(egui::Key::Space),
                    "ENTER" => Some(egui::Key::Enter),
                    "TAB" => Some(egui::Key::Tab),
                    "," | "COMMA" => Some(egui::Key::Comma),
                    "." | "PERIOD" => Some(egui::Key::Period),
                    _ => None,
                }?;
                key_opt = Some(k);
            }
        }
    }
    key_opt.map(|k| (ctrl, shift, alt, k))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AppSettings {
    pub theme: ThemeMode,
    pub default_font: String,
    pub default_font_size: f32,
    pub author_name: String,
    pub default_page_size: PageSize,
    pub show_ruler: bool,
    pub show_navigation_pane: bool,
    pub show_formatting_marks: bool,
    pub show_status_bar: bool,
    pub dark_page_in_dark_mode: bool,
    pub confirm_unsaved_on_close: bool,
    pub auto_check_updates: bool,
    pub auto_recover_minutes: u32,
    pub auto_format_as_you_type: bool,
    pub live_spellcheck: bool,
    pub paste_split_lines_as_paragraphs: bool,
    pub recent_files: Vec<String>,
    #[serde(default)]
    pub custom_shortcuts: BTreeMap<String, String>,
    #[serde(default = "default_snippets")]
    pub snippets: Vec<TextSnippet>,
}

impl Default for AppSettings {
    fn default() -> Self {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "Kullanıcı".to_string());
        Self {
            theme: ThemeMode::Dark,
            default_font: "Calibri".to_string(),
            default_font_size: 11.0,
            author_name: user,
            default_page_size: PageSize::A4,
            show_ruler: true,
            show_navigation_pane: true,
            show_formatting_marks: false,
            show_status_bar: true,
            dark_page_in_dark_mode: false,
            confirm_unsaved_on_close: true,
            auto_check_updates: true,
            auto_recover_minutes: 5,
            auto_format_as_you_type: true,
            live_spellcheck: true,
            paste_split_lines_as_paragraphs: true,
            recent_files: Vec::new(),
            custom_shortcuts: BTreeMap::new(),
            snippets: default_snippets(),
        }
    }
}

impl AppSettings {
    /// Bir eylem için etkin kısayol dizesini döndürür (özel atama varsa onu, yoksa varsayılanı).
    pub fn effective_shortcut(&self, action: &str, default_spec: &str) -> String {
        self.custom_shortcuts
            .get(action)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or(default_spec)
            .to_string()
    }
    pub fn user_dict_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AnvilWrite").join("user_dict.txt")
    }

    pub fn load_user_dictionary() -> Vec<String> {
        fs::read_to_string(Self::user_dict_path())
            .map(|s| {
                s.lines()
                    .map(|l| l.trim().to_string())
                    .filter(|l| !l.is_empty())
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn save_user_dictionary(words: &[String]) {
        if cfg!(test) {
            return;
        }
        let path = Self::user_dict_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = anvilwrite_io::atomic_fs::write_atomic(&path, words.join("\n").as_bytes());
    }
    pub fn config_path() -> PathBuf {
        let base = std::env::var("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|_| std::env::temp_dir());
        base.join("AnvilWrite").join("settings.json")
    }

    pub fn parse_json_str(raw: &str) -> Option<Self> {
        const MAX_SETTINGS_BYTES: usize = 4 * 1024 * 1024;
        if raw.len() > MAX_SETTINGS_BYTES {
            return None;
        }
        let clean = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
        let mut parsed = serde_json::from_str::<Self>(clean).ok()?;
        parsed.default_font_size = parsed.default_font_size.clamp(8.0, 36.0);
        parsed.auto_recover_minutes = parsed.auto_recover_minutes.clamp(1, 60);
        Some(parsed)
    }

    pub fn load() -> Self {
        const MAX_SETTINGS_BYTES: u64 = 4 * 1024 * 1024;
        let path = Self::config_path();
        if let Ok(meta) = fs::metadata(&path) {
            if meta.len() > MAX_SETTINGS_BYTES {
                return Self::default();
            }
        }
        if let Ok(raw) = fs::read_to_string(&path) {
            if let Some(parsed) = Self::parse_json_str(&raw) {
                return parsed;
            }
        }
        Self::default()
    }

    pub fn save(&self) {
        if cfg!(test) {
            return;
        }
        let path = Self::config_path();
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = anvilwrite_io::atomic_fs::write_atomic(&path, json.as_bytes());
        }
    }

    pub fn push_recent_file(&mut self, path_str: &str) {
        self.recent_files.retain(|p| !p.eq_ignore_ascii_case(path_str));
        self.recent_files.insert(0, path_str.to_string());
        self.recent_files.truncate(10);
    }
}
